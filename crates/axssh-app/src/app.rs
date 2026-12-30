//! Experimental native workspace using the current AxSSH visual settings.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use axssh_config::config::{
    AppSettings, ConfigStore, SessionProfile, SessionProtocol, ThemeMode, ThemePalette,
};
use eframe::egui::{self, Color32};
use tokio::runtime::Handle;
use tokio::sync::{Semaphore, watch};
use uuid::Uuid;

use super::terminal_render::TerminalRenderer;
use saved_sessions::SavedSessions;
use session::{Launch, RefreshPolicy, Session, ssh};
use sidebar::{Action, Kind, Sidebar};
use ssh_prompt::ConnectionPrompt;
use terminal::{TerminalView, render_settings};
use terminal_fonts::configure_fonts;

mod controls;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
mod desktop_titlebar;
mod detached;
#[cfg(all(debug_assertions, unix))]
mod dev_screenshot;
mod forwarding;
mod i18n;
#[cfg(target_os = "macos")]
mod macos_window;
mod menu;
mod panes;
mod recovery_prompt;
mod remote_command;
mod saved_sessions;
mod session;
mod settings;
mod sftp;
mod shortcuts;
mod sidebar;
mod ssh_prompt;
mod system_detection;
mod tab_bar;
mod terminal;
mod terminal_fonts;
mod workspace;

const TERMINAL_FONT: &str = "AxSSH terminal";
const TERMINAL_BOLD_FONT: &str = "AxSSH terminal bold";
const TERMINAL_EMOJI_FONT: &str = "AxSSH terminal emoji";

fn application_icon() -> Result<Arc<egui::IconData>> {
    eframe::icon_data::from_png_bytes(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/ion/terminal_icon_all_formats/terminal_icon_256.png"
    )))
    .map(Arc::new)
    .context("decoding the bundled AxSSH application icon")
}

pub fn run(log_directory: PathBuf, version: &'static str, revision: &'static str) -> Result<()> {
    super::terminal_render::prepare_semantic_highlighting();
    super::terminal_targets::prepare();
    let config = ConfigStore::new(ConfigStore::default_path()?);
    let store = config.load()?;
    let checkpoint_config = workspace::checkpoint_config(&config);
    let startup = workspace::load_startup_checkpoint(&config, &checkpoint_config);
    let recent_workspaces = store.recent_workspace_paths().to_vec();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    crate::system_icons::discover_local_platform();
    let mut sidebar = Sidebar::new(&store);
    sidebar.restore_state(workspace::load_sidebar_state(&checkpoint_config));
    sidebar.load_icons();
    let settings = store.settings;
    let locale = settings
        .ui_language
        .resolved_locale(sys_locale::get_locale().as_deref());
    let locale = Arc::new(i18n::Localizer::new(locale)?);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .thread_name("axssh-egui-worker")
        .build()?;
    let handle = runtime.handle().clone();
    let session_tasks = watch::Sender::new(());
    let workspace_tasks = session_tasks.clone();
    let icon = application_icon()?;
    let viewport = workspace::restore_size(
        tab_bar::window_options(),
        startup.as_ref().and_then(workspace::main_placement),
    );
    let (checkpoint, writer) = workspace::Checkpoint::new(&handle, checkpoint_config);
    let gui = eframe::run_native(
        "AxSSH",
        eframe::NativeOptions {
            viewport: viewport.with_icon(Arc::clone(&icon)),
            ..Default::default()
        },
        Box::new(move |creation| {
            let context = &creation.egui_ctx;
            #[cfg(target_os = "macos")]
            macos_window::configure_tab_bar(creation)?;
            configure_style(context, &settings);
            terminal::emoji::Cache::install(context, handle.clone());
            sidebar.upload_icons(context);
            locale.install(context);
            let mut workspace = Workspace {
                menu: menu::Menu::new(context, &settings.shortcuts, &locale),
                about: settings::About::new(
                    context,
                    &icon,
                    log_directory,
                    version,
                    revision,
                    handle.clone(),
                ),
                viewport_input: shortcuts::ViewportInput::default(),
                #[cfg(all(debug_assertions, unix))]
                dev_screenshot: dev_screenshot::Endpoint::from_env(context, &handle),
                locale,
                sftp_filters: watch::Sender::new(
                    settings.sftp_transfer_filters.effective_patterns().into(),
                ),
                terminal_refresh: watch::Sender::new(RefreshPolicy::new(
                    &settings.appearance,
                    true,
                )),
                settings,
                sidebar,
                saved_sessions: SavedSessions::new(config.clone()),
                system_detection: system_detection::Inbox::default(),
                config,
                runtime: handle,
                session_tasks: workspace_tasks,
                credential_access: Arc::new(Semaphore::new(1)),
                views: Vec::new(),
                detached: Vec::new(),
                active: None,
                tab_bar: tab_bar::TabBar::default(),
                reveal_active_tab: false,
                next_id: 1,
                checkpoint,
                workspace_files: workspace::Files::new(recent_workspaces),
            };
            if let Some(snapshot) = startup {
                workspace.restore_workspace(context, snapshot);
            } else {
                workspace.open_local(context);
            }
            Ok(Box::new(workspace))
        }),
    );
    let (stopped, saved) = runtime.block_on(async {
        tokio::join!(
            tokio::time::timeout(Duration::from_secs(25), session_tasks.closed()),
            tokio::time::timeout(Duration::from_secs(25), writer),
        )
    });
    runtime.shutdown_timeout(Duration::from_secs(1));
    gui.map_err(|error| anyhow!("egui workspace failed: {error}"))?;
    saved.context("workspace checkpoint writer timed out")???;
    stopped.context("workspace session cleanup timed out")?;
    Ok(())
}

struct Workspace {
    settings: AppSettings,
    sftp_filters: watch::Sender<Arc<[String]>>,
    terminal_refresh: watch::Sender<RefreshPolicy>,
    about: settings::About,
    locale: Arc<i18n::Localizer>,
    config: ConfigStore,
    sidebar: Sidebar,
    saved_sessions: SavedSessions,
    system_detection: system_detection::Inbox,
    menu: menu::Menu,
    viewport_input: shortcuts::ViewportInput,
    #[cfg(all(debug_assertions, unix))]
    dev_screenshot: Option<dev_screenshot::Endpoint>,
    runtime: Handle,
    // Each terminal or SFTP worker holds a receiver until it finishes cleanup.
    session_tasks: watch::Sender<()>,
    credential_access: Arc<Semaphore>,
    views: Vec<Tab>,
    detached: Vec<detached::Window>,
    active: Option<u64>,
    tab_bar: tab_bar::TabBar,
    reveal_active_tab: bool,
    next_id: u64,
    checkpoint: workspace::Checkpoint,
    workspace_files: workspace::Files,
}

struct Tab {
    id: u64,
    profile_id: Option<Uuid>,
    view: TabView,
    repaint: Option<detached::Repaint>,
}

enum TabView {
    Terminal(panes::TerminalPanes),
    Sftp(Box<sftp::SftpView>),
    Settings(Box<settings::SettingsView>),
    ProfileEditor(Box<saved_sessions::ProfileTab>),
    Forwarding(Box<forwarding::Manager>),
}

impl Tab {
    fn matches_sftp(&self, target: &session::RemotePath) -> bool {
        self.profile_id == Some(target.profile_id)
            && matches!(&self.view, TabView::Sftp(view)
                if view.endpoint == target.endpoint && !matches!(view.connection_state(), sidebar::State::Ended))
    }

    fn take_remote_path(&mut self) -> Option<session::RemotePath> {
        match &mut self.view {
            TabView::Terminal(panes) => panes.take_remote_path(),
            _ => None,
        }
    }

    fn tab_entry<'a>(
        &'a self,
        sidebar: &'a Sidebar,
        locale: &'a i18n::Localizer,
    ) -> tab_bar::Entry<'a> {
        let (title, close_label, sftp, state, window_title) = match &self.view {
            TabView::Terminal(view) => (
                if self.profile_id.is_none() {
                    self.local_shell_title(locale)
                } else {
                    view.root().title().into()
                },
                view.root().close_message(),
                false,
                Some(view.root().connection_state()),
                view.root().window_title(),
            ),
            TabView::Sftp(view) => (
                view.title().into(),
                "tab-disconnect-sftp",
                true,
                Some(view.connection_state()),
                None,
            ),
            TabView::Forwarding(_) => (
                locale.text("forward-manager"),
                "tab-close",
                false,
                None,
                None,
            ),
            TabView::ProfileEditor(view) => (view.title(locale), "tab-close", false, None, None),
            TabView::Settings(_) => (
                locale.text("settings"),
                "settings-close-tab",
                false,
                None,
                None,
            ),
        };
        tab_bar::Entry {
            id: self.id,
            title,
            window_title,
            close_label: locale.text(close_label),
            icon: sidebar.tab_icon(self.profile_id),
            system_release: self.profile_id.and_then(|id| {
                sidebar
                    .profile(id)?
                    .cached_system()
                    .map(|system| system.release())
            }),
            state,
            latency: self.latency(),
            x11_statuses: self.x11_statuses(),
            sftp,
            detachable: self.can_detach(),
        }
    }

    fn x11_statuses(&self) -> Vec<session::X11Status> {
        match &self.view {
            TabView::Terminal(panes) => panes.x11_statuses(),
            _ => Vec::new(),
        }
    }

    fn latency(&self) -> Option<crate::connection_latency::ConnectionLatencySnapshot> {
        match &self.view {
            TabView::Terminal(view) => view.root().latency(),
            TabView::Sftp(view) => view.latency(),
            TabView::Settings(_) | TabView::Forwarding(_) | TabView::ProfileEditor(_) => None,
        }
    }

    fn local_shell_title<'a>(&self, locale: &'a i18n::Localizer) -> std::borrow::Cow<'a, str> {
        locale.with("tab-local-shell", [("number", self.id.to_string().into())])
    }

    fn can_detach(&self) -> bool {
        match &self.view {
            TabView::Terminal(view) => !view.dialog_open(),
            TabView::Sftp(view) => !view.dialog_open(),
            TabView::Settings(_) | TabView::Forwarding(_) | TabView::ProfileEditor(_) => false,
        }
    }

    fn split_source(&self) -> Option<(Option<Uuid>, detached::Repaint)> {
        match &self.view {
            TabView::Terminal(panes) if !panes.dialog_open() => Some((
                panes.focused_view().profile_id(),
                self.repaint.as_ref()?.clone(),
            )),
            _ => None,
        }
    }

    fn disconnect(&mut self) {
        match &mut self.view {
            TabView::Terminal(view) => view.disconnect(),
            TabView::Sftp(view) => view.disconnect(),
            TabView::Settings(_) | TabView::Forwarding(_) | TabView::ProfileEditor(_) => {}
        }
    }

    fn preserve_transfers(&self) {
        if let TabView::Sftp(view) = &self.view {
            view.preserve_transfers();
        }
    }

    fn blur(&mut self) {
        match &mut self.view {
            TabView::Terminal(view) => view.blur(),
            TabView::Sftp(view) => view.blur(),
            TabView::Settings(_) | TabView::Forwarding(_) | TabView::ProfileEditor(_) => {}
        }
    }

    fn request_focus(&mut self) {
        match &mut self.view {
            TabView::Terminal(view) => view.request_focus(),
            TabView::Settings(view) => view.request_focus(),
            TabView::ProfileEditor(view) => view.request_focus(),
            TabView::Sftp(_) | TabView::Forwarding(_) => {}
        }
    }

    fn sidebar_link(&self, number: usize, active: Option<u64>) -> Option<sidebar::Link<'_>> {
        let profile_id = self.profile_id?;
        let (kind, state, title) = match &self.view {
            TabView::Terminal(view) => (
                Kind::Terminal,
                view.root().connection_state(),
                view.root().title(),
            ),
            TabView::Sftp(view) => (Kind::Sftp, view.connection_state(), view.title()),
            TabView::Settings(_) | TabView::Forwarding(_) | TabView::ProfileEditor(_) => {
                return None;
            }
        };
        Some(sidebar::Link {
            id: self.id,
            profile_id,
            number,
            title,
            kind,
            state,
            active: active == Some(self.id),
        })
    }
}

impl Workspace {
    fn palette(&self, ctx: &egui::Context) -> ThemePalette {
        let theme = &self.settings.appearance.theme;
        match ctx.theme() {
            egui::Theme::Light => theme.light_palette(),
            egui::Theme::Dark => theme.dark_palette(),
        }
    }

    fn open_local(&mut self, ctx: &egui::Context) {
        self.open_terminal(
            ctx,
            Launch::Local,
            format!("Local Shell {}", self.next_id),
            None,
            None,
        );
    }

    fn prepare_ssh(
        &self,
        ctx: &egui::Context,
        profile: SessionProfile,
    ) -> Option<(ssh::Job, ssh::ConnectionUi)> {
        let probe = self.system_detection.probe(&profile, ctx);
        let (mut job, ui) = ssh::prepare(profile, self.credential_access.clone())?;
        job.system_probe = probe;
        Some((job, ui))
    }

    fn prepare_terminal(
        &self,
        ctx: &egui::Context,
        profile: SessionProfile,
    ) -> Option<(Launch, Option<ConnectionPrompt>)> {
        let id = profile.id;
        match profile.protocol() {
            SessionProtocol::Ssh => {
                let (job, ui) = self.prepare_ssh(ctx, profile)?;
                Some((Launch::Ssh(Box::new(job)), Some(ConnectionPrompt::new(ui))))
            }
            SessionProtocol::Telnet => Some((Launch::Telnet(id, profile.telnet()?.clone()), None)),
            SessionProtocol::Serial => Some((Launch::Serial(id, profile.serial()?.clone()), None)),
        }
    }

    fn open_profile(&mut self, ctx: &egui::Context, profile: SessionProfile) {
        let title = profile.name.clone();
        let profile_id = profile.id;
        if let Some((launch, prompt)) = self.prepare_terminal(ctx, profile) {
            self.open_terminal(ctx, launch, title, prompt, Some(profile_id));
        }
    }

    fn open_sftp(&mut self, ctx: &egui::Context, profile: SessionProfile) {
        self.start_sftp(ctx, profile, Default::default(), None, None);
    }

    fn start_sftp(
        &mut self,
        ctx: &egui::Context,
        profile: SessionProfile,
        paths: sftp::WorkspacePaths,
        link_path: Option<crate::terminal_targets::FileTarget>,
        checkpoint_id: Option<Uuid>,
    ) {
        if !self.can_open_tab() {
            return;
        }
        let Some(config) = profile.ssh() else {
            return;
        };
        let Some(endpoint) = ssh::Endpoint::from_profile(&profile) else {
            return;
        };
        let transfers = &self.settings.sftp_transfers;
        let checkpoint_id = checkpoint_id.unwrap_or_else(Uuid::new_v4);
        let options = sftp::Options {
            paths: sftp::WorkspacePaths {
                local: if paths.local.is_empty() {
                    config.sftp_local_path.clone()
                } else {
                    paths.local
                },
                remote: paths.remote,
            },
            policy: transfers.policy(config.sftp_transfer_policy),
            filters: self.sftp_filters.subscribe(),
            link_path,
            edit_limit: transfers.remote_edit_max_file_bytes(),
            recovery_root: workspace::checkpoint_config(&self.config)
                .sftp_recovery_path(checkpoint_id),
            checkpoint_id,
            config: self.config.clone(),
        };
        let title = format!("{} · SFTP", profile.name);
        let profile_id = profile.id;
        let Some((job, connection_ui)) = self.prepare_ssh(ctx, profile) else {
            return;
        };
        axssh_transport::sftp::configure_global_upload_limit(usize::from(
            self.settings.sftp_transfers.global_uploads,
        ));
        let repaint = detached::Repaint::new(ctx, self.next_id);
        let wake = repaint.clone();
        let initial_paths = options.paths.clone();
        let session = sftp::Session::start(
            &self.runtime,
            self.session_tasks.subscribe(),
            job,
            options,
            move || wake.request(),
        );
        let view = sftp::SftpView::new(
            self.next_id,
            title,
            ConnectionPrompt::new(connection_ui),
            endpoint,
            session,
            initial_paths,
            repaint.clone(),
        );
        self.add_tab(
            TabView::Sftp(Box::new(view)),
            Some(profile_id),
            Some(repaint),
        );
    }

    fn open_terminal_path(&mut self, ctx: &egui::Context, target: session::RemotePath) {
        if self.saved_sessions.dialog_open() || self.workspace_files.active() {
            return;
        }
        let Some(profile) = self.sidebar.profile(target.profile_id) else {
            return;
        };
        if !target.endpoint.matches(profile) {
            return;
        }
        if let Some(tab) = self.views.iter_mut().find(|tab| tab.matches_sftp(&target)) {
            if let TabView::Sftp(view) = &mut tab.view {
                view.locate(target.file);
            }
            let id = tab.id;
            self.select(id);
            detached::focus(ctx, egui::ViewportId::ROOT);
        } else if !self.locate_in_detached_sftp(ctx, &target) {
            self.start_sftp(
                ctx,
                profile.clone(),
                Default::default(),
                Some(target.file),
                None,
            );
            detached::focus(ctx, egui::ViewportId::ROOT);
        }
    }

    fn open_terminal(
        &mut self,
        ctx: &egui::Context,
        launch: Launch,
        title: String,
        prompt: Option<ConnectionPrompt>,
        profile_id: Option<Uuid>,
    ) {
        if !self.can_open_tab() {
            return;
        }
        let repaint = detached::Repaint::new(ctx, self.next_id);
        let view = self.start_terminal(ctx, launch, title, prompt, repaint.clone(), String::new());
        self.add_tab(
            TabView::Terminal(panes::TerminalPanes::new(view)),
            profile_id,
            Some(repaint),
        );
    }

    fn start_terminal(
        &self,
        ctx: &egui::Context,
        launch: Launch,
        title: String,
        prompt: Option<ConnectionPrompt>,
        repaint: detached::Repaint,
        history: String,
    ) -> TerminalView {
        let profile_id = launch.profile_id();
        let appearance = &self.settings.appearance;
        let render = render_settings(appearance, &self.palette(ctx), ctx.theme());
        let mut options = session::TerminalOptions::new(
            &self.settings,
            TerminalRenderer::new(render).query_palette(),
            self.terminal_refresh.subscribe(),
        );
        options.reconnect_config = Some(self.config.clone());
        let session = Session::start(
            &self.runtime,
            self.session_tasks.subscribe(),
            options,
            launch,
            history,
            move |wake| match wake {
                session::Wake::Tab => repaint.request(),
                session::Wake::Workspace => repaint.request_workspace(),
            },
        );
        TerminalView::new(self.next_id, profile_id, title, session, prompt)
    }

    fn can_split(&self, tab: &Tab) -> bool {
        self.can_open_tab()
            && tab.split_source().is_some_and(|(profile, _)| {
                profile.is_none_or(|id| {
                    self.sidebar
                        .profile(id)
                        .is_some_and(|profile| profile.protocol() != SessionProtocol::Serial)
                })
            })
    }

    fn terminal_for_split(
        &mut self,
        ctx: &egui::Context,
        profile: Option<Uuid>,
        repaint: detached::Repaint,
    ) -> Option<TerminalView> {
        if !self.can_open_tab() {
            return None;
        }
        let (launch, title, prompt) = if let Some(id) = profile {
            let profile = self.sidebar.profile(id)?.clone();
            let title = profile.name.clone();
            let (launch, prompt) = self.prepare_terminal(ctx, profile)?;
            (launch, title, prompt)
        } else {
            (
                Launch::Local,
                self.locale.text("sidebar-local-shell").into_owned(),
                None,
            )
        };
        let view = self.start_terminal(ctx, launch, title, prompt, repaint, String::new());
        self.next_id += 1;
        Some(view)
    }

    fn split_active(&mut self, ctx: &egui::Context, direction: panes::Direction) {
        if self.saved_sessions.dialog_open() || self.settings_dialog_open() {
            return;
        }
        if let Some((profile, repaint)) = self.active_tab_mut().and_then(|tab| tab.split_source())
            && let Some(view) = self.terminal_for_split(ctx, profile, repaint)
            && let Some(Tab {
                view: TabView::Terminal(panes),
                ..
            }) = self.active_tab_mut()
        {
            panes.split(view, direction);
        }
    }

    fn active_tab(&self) -> Option<&Tab> {
        let id = self.active?;
        self.views.iter().find(|tab| tab.id == id)
    }

    fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        let id = self.active?;
        self.views.iter_mut().find(|tab| tab.id == id)
    }

    fn add_tab(
        &mut self,
        view: TabView,
        profile_id: Option<Uuid>,
        repaint: Option<detached::Repaint>,
    ) {
        if let Some(current) = self.active_tab_mut() {
            current.blur();
        }
        let id = self.next_id;
        self.views.push(Tab {
            id,
            profile_id,
            view,
            repaint,
        });
        self.next_id += 1;
        self.active = Some(id);
        self.reveal_active_tab = true;
    }

    fn can_open_tab(&self) -> bool {
        !self.workspace_files.replacing()
    }

    fn select(&mut self, id: u64) {
        if self.active != Some(id) {
            if !self.views.iter().any(|view| view.id == id) {
                return;
            }
            if let Some(current) = self.active_tab_mut() {
                current.blur();
            }
            self.active = Some(id);
        }
        if let Some(current) = self.active_tab_mut() {
            current.request_focus();
            self.reveal_active_tab = true;
        }
    }

    fn close(&mut self, id: u64) {
        if self.saved_sessions.editor_busy(id) {
            return;
        }
        let Some(index) = self.views.iter().position(|tab| tab.id == id) else {
            return;
        };
        if let TabView::Settings(view) = &mut self.views[index].view
            && view.request_close(settings::CloseTarget::Tab)
        {
            self.select(id);
            return;
        }
        self.remove_tab(index).disconnect();
    }

    fn remove_tab(&mut self, index: usize) -> Tab {
        let tab = self.views.remove(index);
        if self.active == Some(tab.id) {
            self.active = self
                .views
                .get(index.min(self.views.len().saturating_sub(1)))
                .map(|tab| tab.id);
            if let Some(current) = self.active_tab_mut() {
                current.request_focus();
                self.reveal_active_tab = true;
            }
        }
        tab
    }

    fn close_exited_terminals(&mut self) {
        let mut index = 0;
        while let Some(tab) = self.views.get_mut(index) {
            if let TabView::Terminal(panes) = &mut tab.view
                && panes.close_exited_panes(self.active == Some(tab.id))
            {
                self.remove_tab(index).disconnect();
            } else {
                index += 1;
            }
        }
    }

    fn tabs(&mut self, ui: &mut egui::Ui, palette: &ThemePalette) {
        let can_open = self.can_open_tab();
        let can_detach = self.can_detach_tabs(ui.ctx());
        let split = self
            .views
            .iter()
            .find(|tab| Some(tab.id) == self.active)
            .filter(|tab| matches!(tab.view, TabView::Terminal(_)))
            .map(|tab| self.can_split(tab) && !self.saved_sessions.dialog_open());
        let tabs = self
            .views
            .iter()
            .map(|tab| tab.tab_entry(&self.sidebar, &self.locale))
            .collect::<Vec<_>>();
        let action = self.tab_bar.show(
            ui,
            &tabs,
            &self.sidebar,
            tab_bar::Options {
                palette,
                active: self.active,
                width: self.settings.workspace.tab_width,
                reveal_active: std::mem::take(&mut self.reveal_active_tab),
                can_open,
                can_detach,
                split,
            },
        );
        if let Some(action) = action {
            use tab_bar::Action;
            let ctx = ui.ctx();
            match action {
                Action::Select(id) => self.select(id),
                Action::Close(id) => self.close(id),
                Action::Move(id, target) => {
                    if let Some(source) = self.views.iter().position(|tab| tab.id == id) {
                        let tab = self.views.remove(source);
                        self.views.insert(target.min(self.views.len()), tab);
                        self.select(id);
                    }
                }
                Action::Detach(id, position) => self.detach(ctx, id, position),
                Action::Split(direction) => self.split_active(ctx, direction),
                Action::LocalShell => self.open_local(ctx),
                Action::Connect(id) => {
                    if let Some(profile) = self.sidebar.profile(id).cloned() {
                        self.open_profile(ctx, profile);
                    }
                }
            }
            ctx.request_repaint();
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, palette: &ThemePalette) {
        let can_open = self.can_open_tab();
        let links = self
            .views
            .iter()
            .enumerate()
            .filter_map(|(index, tab)| tab.sidebar_link(index + 1, self.active))
            .collect::<Vec<_>>();
        let action = self.sidebar.show(ui, &links, palette, can_open);
        if action.is_some() {
            ui.ctx().request_repaint();
        }
        match action {
            Some(Action::LocalShell) => self.open_local(ui.ctx()),
            Some(Action::Connect(id, kind)) => {
                if let Some(profile) = self.sidebar.profile(id).cloned() {
                    match kind {
                        Kind::Terminal => self.open_profile(ui.ctx(), profile),
                        Kind::Sftp => self.open_sftp(ui.ctx(), profile),
                    }
                }
            }
            Some(Action::Activate(id)) => self.select(id),
            Some(Action::Close(id)) => self.close(id),
            Some(Action::Manage(action))
                if !self.settings_save_in_progress() && !self.settings_dialog_open() =>
            {
                self.manage_saved_session(ui.ctx(), action)
            }
            Some(Action::Manage(_)) | None => {}
        }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.save_final_checkpoint();
        for view in &mut self.views {
            view.preserve_transfers();
            view.disconnect();
        }
        for window in &self.detached {
            window.with_workspace_tab(|tab, _| tab.preserve_transfers());
            window.disconnect();
        }
    }
}

fn application_active(input: &egui::RawInput) -> bool {
    #[cfg(target_os = "macos")]
    if let Some(active) = macos_window::application_active() {
        return active;
    }
    input.focused
        || input
            .viewports
            .iter()
            .any(|(id, viewport)| *id != input.viewport_id && viewport.focused == Some(true))
}

impl eframe::App for Workspace {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        // eframe refreshes this window's native state before running its UI,
        // including the first pass before a Focused event may have arrived.
        input.focused = input.viewport().focused.unwrap_or(input.focused);
        let app_active = application_active(input);
        self.terminal_refresh.send_if_modified(|policy| {
            std::mem::replace(&mut policy.app_active, app_active) != app_active
        });
        if input.viewport_id != egui::ViewportId::ROOT {
            if let Some(window) = self
                .detached
                .iter()
                .find(|window| window.id == input.viewport_id)
            {
                window.raw_input(ctx, input, &self.settings.shortcuts);
            }
            return;
        }
        #[cfg(target_os = "macos")]
        macos_window::restore_tab_release(ctx, input, self.tab_bar.is_dragging_tab());
        self.saved_sessions.receive_import_paste(
            input,
            ctx,
            &self.runtime,
            &self.credential_access,
        );
        self.viewport_input
            .restore(ctx, input, &self.settings.shortcuts);
        self.saved_sessions.receive_openssh_drop(ctx, input);
        if !input.dropped_files.is_empty()
            && let Some(Tab {
                view: TabView::Sftp(view),
                ..
            }) = self.active_tab_mut()
        {
            let files = std::mem::take(&mut input.dropped_files);
            view.receive_native_drop(&files);
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.close_exited_terminals();
        if ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        self.open_settings_from_detached(ctx);
        self.restore_detached_tabs(ctx);
        self.split_detached_tabs(ctx);
        self.route_native_menu(ctx);
        let target = self
            .active_tab_mut()
            .and_then(Tab::take_remote_path)
            .or_else(|| self.take_detached_remote_path());
        if let Some(target) = target {
            self.open_terminal_path(ctx, target);
        }
        #[cfg(all(debug_assertions, unix))]
        if let Some(endpoint) = &mut self.dev_screenshot {
            endpoint.capture(ctx, self.detached.iter().map(|window| window.id));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        desktop_titlebar::with_resize_border(ui, |ui| self.show_workspace(ui));
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        self.show_workspace(ui);
    }
}

impl Workspace {
    fn show_workspace(&mut self, ui: &mut egui::Ui) {
        self.poll_saved_sessions(ui.ctx());
        self.poll_settings(ui.ctx());
        if !self.saved_sessions.dialog_open()
            && !self.settings_save_in_progress()
            && !self.workspace_files.active()
        {
            let detections = self.system_detection.take_ready();
            if !detections.is_empty() {
                self.saved_sessions.save_systems(
                    detections,
                    ui.ctx(),
                    &self.runtime,
                    &self.credential_access,
                );
            }
        }
        let palette = self.palette(ui.ctx());
        self.show_menu_bar(ui, &palette);
        let drawn_active = self.active;
        self.tabs(ui, &palette);
        let sidebar = self
            .sidebar
            .panel(ui, &palette, self.settings.workspace.sidebar_width);
        sidebar.show(ui, |ui| self.sidebar(ui, &palette));
        if self.active != drawn_active {
            // Repaint navigation with the new selection before drawing its content.
            ui.ctx().request_discard("workspace tab selection changed");
            if ui.ctx().will_discard() {
                // Deferred viewports must stay registered on every root pass.
                self.show_detached(ui.ctx());
                return;
            }
        }
        let can_save_settings =
            !self.saved_sessions.dialog_open() && !self.workspace_files.active();
        let forwarding_targets = if self
            .active_tab()
            .is_some_and(|tab| matches!(tab.view, TabView::Forwarding(_)))
        {
            self.forwarding_targets()
        } else {
            Vec::new()
        };
        let can_save_forwarding = can_save_settings && !self.settings_save_in_progress();
        let mut forwarding_change = None;
        let mut settings_closed = None;
        let mut editor_action = None;
        let can_connect = self.can_open_tab();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(color(&palette.background)))
            .show(ui, |ui| {
                if let Some(tab) = self
                    .views
                    .iter_mut()
                    .find(|tab| self.active == Some(tab.id))
                {
                    match &mut tab.view {
                        TabView::Terminal(view) => {
                            view.show(ui, &self.settings.appearance, &palette)
                        }
                        TabView::Sftp(view) => view.show(ui, &palette),
                        TabView::Forwarding(manager) => {
                            forwarding_change = manager.show(
                                ui,
                                &self.sidebar,
                                &forwarding_targets,
                                &palette,
                                can_save_forwarding,
                            );
                        }
                        TabView::ProfileEditor(view) => {
                            editor_action = ui
                                .push_id(tab.id, |ui| {
                                    view.show(
                                        ui,
                                        &self.sidebar,
                                        &self.runtime,
                                        saved_sessions::EditorAvailability {
                                            pending: self.saved_sessions.editor_busy(tab.id),
                                            can_save: can_save_forwarding,
                                            can_connect,
                                        },
                                        self.settings.sftp_transfers.policy(None),
                                    )
                                })
                                .inner
                                .map(|action| (tab.id, action));
                        }
                        TabView::Settings(view) => {
                            settings_closed = view
                                .show(
                                    ui,
                                    &palette,
                                    &self.sidebar,
                                    &self.locale,
                                    can_save_settings,
                                    &mut self.about,
                                )
                                .map(|target| (tab.id, target));
                            if view.take_save_request() {
                                view.save(ui.ctx(), &self.config, &self.runtime);
                            }
                        }
                    }
                } else {
                    ui.centered_and_justified(|ui| {
                        if controls::primary_button(
                            ui,
                            true,
                            &self.locale.text("shortcut-local-shell"),
                        )
                        .clicked()
                        {
                            self.open_local(ui.ctx());
                        }
                    });
                }
            });
        if let Some(change) = forwarding_change {
            self.saved_sessions.save_forwarding(
                change,
                ui.ctx(),
                &self.runtime,
                &self.credential_access,
            );
        }
        if let Some((id, target)) = settings_closed {
            if target == settings::CloseTarget::Window {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.close(id);
            }
        }
        if let Some((id, action)) = editor_action {
            self.profile_editor_action(ui.ctx(), id, action);
        }
        self.saved_sessions
            .show(ui.ctx(), &self.runtime, &self.credential_access);
        self.show_detached(ui.ctx());
        self.show_workspace_files(ui.ctx(), &palette);
        self.update_checkpoint(ui.ctx());
        self.refresh_native_menu(ui.ctx());
        let focus = ui.memory(|memory| memory.focused());
        let availability = self.menu_availability(ui.ctx(), focus);
        self.viewport_input.update(focus, availability);
    }
}

pub(super) fn color(value: &str) -> Color32 {
    Color32::from_hex(value).unwrap_or(Color32::GRAY)
}

fn configure_style(ctx: &egui::Context, settings: &AppSettings) {
    apply_theme(ctx, settings);
    configure_fonts(ctx);
}

fn apply_theme(ctx: &egui::Context, settings: &AppSettings) {
    let settings = &settings.appearance.theme;
    ctx.set_theme(match settings.mode {
        ThemeMode::System => egui::ThemePreference::System,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::Dark => egui::ThemePreference::Dark,
    });
    for (theme, palette) in [
        (egui::Theme::Light, settings.light_palette()),
        (egui::Theme::Dark, settings.dark_palette()),
    ] {
        ctx.style_mut_of(theme, |style| controls::apply_theme(style, &palette));
    }
}
