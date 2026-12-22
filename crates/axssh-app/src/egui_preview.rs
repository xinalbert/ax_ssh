//! Experimental native workspace using the current AxSSH visual settings.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use axssh_config::config::{AppSettings, ConfigStore, SessionProfile, ThemeMode, ThemePalette};
use eframe::egui::{self, Color32, FontData, FontFamily};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::terminal_render::TerminalRenderer;
use saved_sessions::SavedSessions;
use session::{Launch, Session, ssh};
use sidebar::{Action, Kind, Sidebar};
use ssh_prompt::ConnectionPrompt;
use terminal::{TerminalView, render_settings};

mod controls;
mod i18n;
mod menu;
mod saved_sessions;
mod session;
mod settings;
mod sftp;
mod shortcuts;
mod sidebar;
mod ssh_prompt;
mod tab_bar;
mod terminal;

const MAX_TABS: u32 = 8;

pub fn run() -> Result<()> {
    super::terminal_render::prepare_semantic_highlighting();
    let config = ConfigStore::new(ConfigStore::default_path()?);
    let store = config.load()?;
    let mut sidebar = Sidebar::new(&store);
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
    let permits = Arc::new(Semaphore::new(MAX_TABS as usize));
    let workspace_permits = permits.clone();
    let gui = eframe::run_native(
        "AxSSH",
        eframe::NativeOptions {
            viewport: tab_bar::window_options(),
            ..Default::default()
        },
        Box::new(move |creation| {
            let context = &creation.egui_ctx;
            configure_style(context, &settings);
            sidebar.upload_icons(context);
            locale.install(context);
            let mut workspace = Workspace {
                menu: menu::Menu::new(context, &settings.shortcuts, &locale),
                terminal_keys: shortcuts::TerminalKeys::default(),
                locale,
                settings,
                sidebar,
                saved_sessions: SavedSessions::new(config.clone()),
                config,
                runtime: handle,
                permits: workspace_permits,
                credential_access: Arc::new(Semaphore::new(1)),
                views: Vec::new(),
                active: None,
                tab_bar: tab_bar::TabBar::default(),
                reveal_active_tab: false,
                next_id: 1,
            };
            workspace.open_local(context);
            Ok(Box::new(workspace))
        }),
    );
    let stopped = runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(25), permits.acquire_many(MAX_TABS)).await
    });
    runtime.shutdown_timeout(Duration::from_secs(1));
    gui.map_err(|error| anyhow!("egui workspace failed: {error}"))?;
    let _all_sessions_stopped =
        stopped.map_err(|_| anyhow!("workspace session cleanup timed out"))??;
    Ok(())
}

struct Workspace {
    settings: AppSettings,
    locale: Arc<i18n::Localizer>,
    config: ConfigStore,
    sidebar: Sidebar,
    saved_sessions: SavedSessions,
    menu: menu::Menu,
    terminal_keys: shortcuts::TerminalKeys,
    runtime: Handle,
    permits: Arc<Semaphore>,
    credential_access: Arc<Semaphore>,
    views: Vec<Tab>,
    active: Option<u64>,
    tab_bar: tab_bar::TabBar,
    reveal_active_tab: bool,
    next_id: u64,
}

struct Tab {
    id: u64,
    profile_id: Option<Uuid>,
    view: TabView,
}

enum TabView {
    Terminal(Box<TerminalView>),
    Sftp(Box<sftp::SftpView>),
    Settings(Box<settings::SettingsView>),
}

impl Tab {
    fn tab_entry<'a>(
        &'a self,
        sidebar: &'a Sidebar,
        locale: &'a i18n::Localizer,
    ) -> tab_bar::Entry<'a> {
        let (title, close_label, sftp, state, window_title) = match &self.view {
            TabView::Terminal(view) => (
                if self.profile_id.is_none() {
                    locale.with("tab-local-shell", [("number", self.id.to_string().into())])
                } else {
                    view.title().into()
                },
                view.close_message(),
                false,
                Some(view.connection_state()),
                view.window_title(),
            ),
            TabView::Sftp(view) => (
                view.title().into(),
                "tab-disconnect-sftp",
                true,
                Some(view.connection_state()),
                None,
            ),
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
            sftp,
        }
    }

    fn disconnect(&mut self) {
        match &mut self.view {
            TabView::Terminal(view) => view.disconnect(),
            TabView::Sftp(view) => view.disconnect(),
            TabView::Settings(_) => {}
        }
    }

    fn blur(&mut self) {
        match &mut self.view {
            TabView::Terminal(view) => view.blur(),
            TabView::Sftp(view) => view.blur(),
            TabView::Settings(_) => {}
        }
    }

    fn request_focus(&mut self) {
        match &mut self.view {
            TabView::Terminal(view) => view.request_focus(),
            TabView::Settings(view) => view.request_focus(),
            TabView::Sftp(_) => {}
        }
    }

    fn sidebar_link(&self, number: usize, active: Option<u64>) -> Option<sidebar::Link<'_>> {
        let profile_id = self.profile_id?;
        let (kind, state, title) = match &self.view {
            TabView::Terminal(view) => (Kind::Ssh, view.connection_state(), view.title()),
            TabView::Sftp(view) => (Kind::Sftp, view.connection_state(), view.title()),
            TabView::Settings(_) => return None,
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

    fn open_ssh(&mut self, ctx: &egui::Context, profile: SessionProfile) {
        let title = profile.name.clone();
        let profile_id = profile.id;
        if let Some((job, connection_ui)) = ssh::prepare(profile, self.credential_access.clone()) {
            self.open_terminal(
                ctx,
                Launch::Ssh(Box::new(job)),
                title,
                Some(ConnectionPrompt::new(connection_ui)),
                Some(profile_id),
            );
        }
    }

    fn open_sftp(&mut self, ctx: &egui::Context, profile: SessionProfile) {
        let Some(config) = profile.ssh() else {
            return;
        };
        let transfers = &self.settings.sftp_transfers;
        let options = sftp::Options {
            local_path: config.sftp_local_path.clone(),
            policy: transfers.policy(config.sftp_transfer_policy),
            filters: self.settings.sftp_transfer_filters.effective_patterns(),
        };
        let title = format!("{} · SFTP", profile.name);
        let profile_id = profile.id;
        let Some((job, connection_ui)) = ssh::prepare(profile, self.credential_access.clone())
        else {
            return;
        };
        let Some(permit) = self.reserve_tab() else {
            return;
        };
        axssh_transport::sftp::configure_global_upload_limit(usize::from(
            self.settings.sftp_transfers.global_uploads,
        ));
        let repaint = ctx.clone();
        let session = sftp::Session::start(&self.runtime, permit, job, options, move || {
            repaint.request_repaint()
        });
        let view = sftp::SftpView::new(
            self.next_id,
            title,
            ConnectionPrompt::new(connection_ui),
            session,
        );
        self.add_tab(TabView::Sftp(Box::new(view)), Some(profile_id));
    }

    fn open_terminal(
        &mut self,
        ctx: &egui::Context,
        launch: Launch,
        title: String,
        prompt: Option<ConnectionPrompt>,
        profile_id: Option<Uuid>,
    ) {
        let Some(permit) = self.reserve_tab() else {
            return;
        };
        let appearance = &self.settings.appearance;
        let render = render_settings(appearance, &self.palette(ctx), ctx.theme());
        let repaint = ctx.clone();
        let session = Session::start(
            &self.runtime,
            permit,
            &self.settings.terminal,
            TerminalRenderer::new(render).query_palette(),
            appearance,
            launch,
            move || repaint.request_repaint(),
        );
        let view = TerminalView::new(self.next_id, title, session, prompt);
        self.add_tab(TabView::Terminal(Box::new(view)), profile_id);
    }

    fn reserve_tab(&self) -> Option<tokio::sync::OwnedSemaphorePermit> {
        if !self.can_open_tab() {
            return None;
        }
        self.permits.clone().try_acquire_owned().ok()
    }

    fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        let id = self.active?;
        self.views.iter_mut().find(|tab| tab.id == id)
    }

    fn add_tab(&mut self, view: TabView, profile_id: Option<Uuid>) {
        if let Some(current) = self.active_tab_mut() {
            current.blur();
        }
        let id = self.next_id;
        self.views.push(Tab {
            id,
            profile_id,
            view,
        });
        self.next_id += 1;
        self.active = Some(id);
        self.reveal_active_tab = true;
    }

    fn can_open_tab(&self) -> bool {
        self.permits.available_permits() > 0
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
        let Some(index) = self.views.iter().position(|tab| tab.id == id) else {
            return;
        };
        if let TabView::Settings(view) = &mut self.views[index].view
            && view.request_close(settings::CloseTarget::Tab)
        {
            self.select(id);
            return;
        }
        self.views[index].disconnect();
        self.views.remove(index);
        if self.active == Some(id) {
            self.active = self
                .views
                .get(index.min(self.views.len().saturating_sub(1)))
                .map(|tab| tab.id);
            if let Some(current) = self.active_tab_mut() {
                current.request_focus();
                self.reveal_active_tab = true;
            }
        }
    }

    fn tabs(&mut self, ui: &mut egui::Ui, palette: &ThemePalette) {
        let can_open = self.can_open_tab();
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
                Action::LocalShell => self.open_local(ctx),
                Action::Connect(id) => {
                    if let Some(profile) = self.sidebar.profile(id).cloned() {
                        self.open_ssh(ctx, profile);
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
                        Kind::Ssh => self.open_ssh(ui.ctx(), profile),
                        Kind::Sftp => self.open_sftp(ui.ctx(), profile),
                    }
                }
            }
            Some(Action::Activate(id)) => self.select(id),
            Some(Action::Close(id)) => self.close(id),
            Some(Action::Manage(action))
                if !self.settings_save_in_progress() && !self.settings_dialog_open() =>
            {
                self.saved_sessions.activate(
                    action,
                    &self.sidebar,
                    ui.ctx(),
                    &self.runtime,
                    &self.credential_access,
                )
            }
            Some(Action::Manage(_)) | None => {}
        }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        for view in &mut self.views {
            view.disconnect();
        }
    }
}

impl eframe::App for Workspace {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let explicit_paste = shortcuts::check_paste_target(ctx, input);
        let availability = self.menu_availability(ctx, ctx.memory(|memory| memory.focused()));
        if input.focused && availability.accepts_terminal_keys() {
            self.terminal_keys.restore(
                input,
                ctx.input(|input| input.modifiers),
                &self.settings.shortcuts,
                explicit_paste,
            );
        } else {
            self.terminal_keys.clear();
        }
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

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.saved_sessions.poll(&mut self.sidebar, ui.ctx());
        self.poll_settings(ui.ctx());
        let palette = self.palette(ui.ctx());
        self.show_menu_bar(ui, &palette);
        self.tabs(ui, &palette);
        let sidebar = self
            .sidebar
            .panel(ui, &palette, self.settings.workspace.sidebar_width);
        sidebar.show(ui, |ui| self.sidebar(ui, &palette));
        let can_save_settings = !self.saved_sessions.dialog_open();
        let mut settings_closed = None;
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
                        TabView::Settings(view) => {
                            settings_closed = view
                                .show(ui, &palette, &self.sidebar, &self.locale, can_save_settings)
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
        if let Some((id, target)) = settings_closed {
            self.close(id);
            if target == settings::CloseTarget::Window {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        self.saved_sessions.show(
            ui.ctx(),
            &self.runtime,
            &self.credential_access,
            &self.sidebar,
        );
        self.menu.update_native(
            self.menu_availability(ui.ctx(), self.menu.focus(ui.ctx())),
            &self.settings.shortcuts,
        );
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

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let faces = [
        (
            "AxSSH regular",
            include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf").as_slice(),
        ),
        (
            "AxSSH bold",
            include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf").as_slice(),
        ),
        (
            "AxSSH CJK",
            include_bytes!("../../../assets/fonts/MapleMono-NF-CN-Regular.ttf").as_slice(),
        ),
        (
            "AxSSH Hangul fallback",
            include_bytes!("../../../assets/fonts/AxSSH-HangulFallback-Regular.ttf").as_slice(),
        ),
        (
            "AxSSH Nerd fallback",
            include_bytes!("../../../assets/fonts/AxSSH-NerdFontFallback-Regular.ttf").as_slice(),
        ),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    for family in [
        FontFamily::Proportional,
        FontFamily::Monospace,
        FontFamily::Name("AxSSH bold".into()),
    ] {
        let primary = if family == FontFamily::Name("AxSSH bold".into()) {
            "AxSSH bold"
        } else {
            "AxSSH regular"
        };
        let stack = fonts.families.entry(family).or_default();
        stack.splice(
            ..0,
            [
                primary.into(),
                "AxSSH CJK".into(),
                "AxSSH Hangul fallback".into(),
                "AxSSH Nerd fallback".into(),
            ],
        );
    }
    ctx.set_fonts(fonts);
}
