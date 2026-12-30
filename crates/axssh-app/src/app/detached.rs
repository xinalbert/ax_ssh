//! Native viewports for live tabs moved out of the main workspace.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use axssh_config::config::{AppearanceSettings, ShortcutSettings, ThemePalette, WindowPlacement};
use eframe::egui::{self, Context, Pos2, RawInput, Ui, ViewportId};

use super::menu::{self, Availability, Command, MenuAction};
use super::{
    Tab, TabView, Workspace, color, i18n::Localizer, panes::Direction, settings::Page, shortcuts,
    tab_bar,
};

fn viewport_id(tab: u64) -> ViewportId {
    ViewportId::from_hash_of(("axssh-detached-tab", tab))
}

pub(super) fn focus(ctx: &Context, viewport: ViewportId) {
    ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
    ctx.request_repaint_of(viewport);
}

/// Workers can wake whichever viewport currently presents their tab.
#[derive(Clone)]
pub(super) struct Repaint {
    ctx: Context,
    child: ViewportId,
    detached: Arc<AtomicBool>,
}

impl Repaint {
    pub(super) fn new(ctx: &Context, tab: u64) -> Self {
        Self {
            ctx: ctx.clone(),
            child: viewport_id(tab),
            detached: Arc::default(),
        }
    }

    pub(super) fn request(&self) {
        let viewport = if self.detached.load(Ordering::Relaxed) {
            self.child
        } else {
            ViewportId::ROOT
        };
        self.ctx.request_repaint_of(viewport);
    }

    pub(super) fn request_workspace(&self) {
        self.ctx.request_repaint_of(ViewportId::ROOT);
    }
}

pub(super) struct Window {
    pub(super) id: ViewportId,
    source_index: usize,
    position: Option<Pos2>,
    restore_placement: Option<WindowPlacement>,
    // Only UI callbacks access the tab. The deferred viewport API requires
    // a Send + Sync callback, and no async task takes this lock.
    state: Arc<Mutex<State>>,
}

struct State {
    tab: Option<Tab>,
    focus_on_open: bool,
    exit_requested: Option<Exit>,
    input: shortcuts::ViewportInput,
    focused: bool,
    native_command: Option<Command>,
    split_request: Option<Direction>,
    settings_requested: Option<Command>,
    remote_path: Option<super::session::RemotePath>,
    placement: Option<WindowPlacement>,
}

#[derive(Clone, Copy)]
enum Exit {
    Return,
    Close,
}

impl Window {
    fn new(
        mut tab: Tab,
        source_index: usize,
        position: Option<Pos2>,
        placement: Option<WindowPlacement>,
        activate: bool,
    ) -> Self {
        tab.blur();
        if let Some(repaint) = &tab.repaint {
            repaint.detached.store(true, Ordering::Relaxed);
        }
        tab.request_focus();
        Self {
            id: viewport_id(tab.id),
            source_index,
            position,
            restore_placement: placement,
            state: Arc::new(Mutex::new(State {
                tab: Some(tab),
                focus_on_open: activate,
                exit_requested: None,
                input: shortcuts::ViewportInput::default(),
                focused: false,
                native_command: None,
                split_request: None,
                settings_requested: None,
                remote_path: None,
                placement,
            })),
        }
    }

    pub(super) fn restored(
        tab: Tab,
        source_index: usize,
        placement: Option<WindowPlacement>,
    ) -> Self {
        Self::new(tab, source_index, None, placement, false)
    }

    pub(super) fn with_workspace_tab<T>(
        &self,
        snapshot: impl FnOnce(&Tab, Option<WindowPlacement>) -> T,
    ) -> Option<T> {
        let state = self.state();
        Some(snapshot(state.tab.as_ref()?, state.placement))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub(super) fn disconnect(&self) {
        if let Some(mut tab) = self.state().tab.take() {
            tab.disconnect();
        }
    }

    pub(super) fn raw_input(
        &self,
        ctx: &Context,
        input: &mut RawInput,
        settings: &ShortcutSettings,
    ) {
        let mut state = self.state();
        state.input.restore(ctx, input, settings);
        if !input.dropped_files.is_empty()
            && let Some(Tab {
                view: TabView::Sftp(view),
                ..
            }) = state.tab.as_mut()
        {
            view.receive_native_drop(&std::mem::take(&mut input.dropped_files));
        }
    }

    fn show(&self, ctx: &Context, workspace: &Workspace) {
        let (title, profile, can_split, focus_on_open) = {
            let mut state = self.state();
            let Some(tab) = state.tab.as_ref() else {
                return;
            };
            (
                title(tab, &workspace.locale).into_owned(),
                tab.profile_id,
                workspace.can_split(tab),
                std::mem::take(&mut state.focus_on_open),
            )
        };
        let mut builder =
            super::workspace::restore_size(tab_bar::window_options(), self.restore_placement)
                .with_title(title)
                .with_active(false);
        if let Some(position) = self.position {
            builder = builder.with_position(position - egui::vec2(24.0, 16.0));
        }
        let icon = tab_bar::DetachedIcon {
            image: workspace.sidebar.system_icon(profile).cloned(),
            system_release: profile.and_then(|id| {
                workspace
                    .sidebar
                    .profile(id)?
                    .cached_system()
                    .map(|system| system.release().to_owned())
            }),
        };
        let state = Arc::clone(&self.state);
        let appearance = workspace.settings.appearance.clone();
        let shortcuts = workspace.settings.shortcuts.clone();
        let native_menu = workspace.menu.has_native_menu();
        ctx.show_viewport_deferred(self.id, builder, move |ui, _| {
            let mut state = state.lock().unwrap_or_else(|error| error.into_inner());
            let show = |ui: &mut Ui| {
                state.show(ui, &appearance, &shortcuts, native_menu, can_split, &icon);
            };
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            super::desktop_titlebar::with_resize_border(ui, show);
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            {
                let mut show = show;
                show(ui);
            }
        });
        if focus_on_open {
            ctx.send_viewport_cmd_to(self.id, egui::ViewportCommand::Focus);
        }
    }
}

impl State {
    fn show(
        &mut self,
        ui: &mut Ui,
        appearance: &AppearanceSettings,
        shortcuts: &ShortcutSettings,
        native_menu: bool,
        can_split: bool,
        icon: &tab_bar::DetachedIcon,
    ) {
        let ctx = ui.ctx().clone();
        ui.input(|input| {
            super::workspace::observe_placement(&mut self.placement, input.viewport())
        });
        if self.exit_requested.is_some() {
            return;
        }
        let Some(tab) = self.tab.as_mut() else { return };
        let focused = ui.input(|input| input.focused);
        let focus = ui.memory(|memory| memory.focused());
        let availability = Availability::detached(&ctx, tab, focus, can_split);
        let command = self.native_command.take();
        if command.is_some() {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        let command = if focused {
            command.or_else(|| {
                ui.input_mut(|input| {
                    menu::keyboard_command(input, shortcuts, availability, native_menu)
                })
            })
        } else {
            None
        };
        let command = command.filter(|&command| availability.allows(command));
        self.exit_requested = match command {
            Some(Command::CloseTab) => Some(Exit::Close),
            Some(Command::ReturnTab) => Some(Exit::Return),
            _ => ui
                .input(|input| input.viewport().close_requested())
                .then_some(Exit::Return),
        };
        if self.exit_requested.is_some() {
            ctx.request_repaint_of(ViewportId::ROOT);
            return;
        }
        if let Some(command) = command {
            match command {
                Command::Copy | Command::Paste | Command::SelectAll => {
                    if let Some(focus) = focus {
                        menu::edit_from_menu(
                            &ctx,
                            Some(tab),
                            focus,
                            command,
                            appearance.copy_selection_on_select,
                        );
                    }
                }
                Command::Fullscreen => ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                    !ctx.input(|input| input.viewport().fullscreen.unwrap_or_default()),
                )),
                Command::Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                Command::OpenRemoteCommandPanel | Command::PortForwarding => {
                    menu::open_ssh_tool(Some(tab), focus, command);
                }
                Command::SplitRight | Command::SplitDown => {
                    self.split_request = command.split_direction();
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
                Command::Settings | Command::About | Command::ForwardingManager => {
                    self.settings_requested = Some(command);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
                _ => {}
            }
        }

        let theme = &appearance.theme;
        let palette = match ctx.theme() {
            egui::Theme::Light => theme.light_palette(),
            egui::Theme::Dark => theme.dark_palette(),
        };
        let split = matches!(&tab.view, TabView::Terminal(_))
            .then(|| availability.allows(Command::SplitRight));
        let locale = Localizer::current(&ctx);
        let title = title(tab, &locale);
        if !ui.input(|input| input.viewport().title.as_deref() == Some(title.as_ref())) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
        }
        let latency = tab.latency();
        let x11_statuses = tab.x11_statuses();
        match tab_bar::detached_title_bar(
            ui,
            &palette,
            &title,
            icon,
            tab_bar::DetachedStatus {
                latency: latency.as_ref(),
                x11: &x11_statuses,
            },
            split,
            tab.can_detach(),
        ) {
            Some(tab_bar::DetachedAction::Return) => {
                self.exit_requested = Some(Exit::Return);
                ctx.request_repaint_of(ViewportId::ROOT);
                return;
            }
            Some(tab_bar::DetachedAction::Split(direction)) => {
                self.split_request = Some(direction);
                ctx.request_repaint_of(ViewportId::ROOT);
            }
            None => {}
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(color(&palette.background)))
            .show(ui, |ui| show_tab(tab, ui, appearance, &palette));
        if let Some(path) = tab.take_remote_path() {
            self.remote_path = Some(path);
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        let focus = ui.memory(|memory| memory.focused());
        let availability = Availability::detached(&ctx, tab, focus, can_split);
        if self.focused != focused || focused && self.input.availability != availability {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        self.focused = focused;
        self.input.update(focus, availability);
    }
}

fn title<'a>(tab: &'a Tab, locale: &'a Localizer) -> Cow<'a, str> {
    match &tab.view {
        TabView::Terminal(panes) => {
            let view = panes.focused_view();
            if let Some(title) = view.window_title() {
                Cow::Owned(title.to_string())
            } else if tab.profile_id.is_none() {
                tab.local_shell_title(locale)
            } else {
                view.title().into()
            }
        }
        TabView::Sftp(view) => view.title().into(),
        TabView::Settings(_) => locale.text("settings"),
        TabView::ProfileEditor(view) => view.title(locale),
        TabView::Forwarding(_) => locale.text("forward-manager"),
    }
}

fn show_tab(tab: &mut Tab, ui: &mut Ui, appearance: &AppearanceSettings, palette: &ThemePalette) {
    match &mut tab.view {
        TabView::Terminal(view) => view.show(ui, appearance, palette),
        TabView::Sftp(view) => view.show(ui, palette),
        TabView::Settings(_) | TabView::Forwarding(_) | TabView::ProfileEditor(_) => {}
    }
}

impl Workspace {
    pub(super) fn can_detach_tabs(&self, ctx: &Context) -> bool {
        !ctx.embed_viewports() && !self.saved_sessions.dialog_open() && !self.settings_dialog_open()
    }

    pub(super) fn detach(&mut self, ctx: &Context, id: u64, position: Option<Pos2>) {
        if !self.can_detach_tabs(ctx) {
            return;
        }
        let Some(index) = self
            .views
            .iter()
            .position(|tab| tab.id == id && tab.can_detach())
        else {
            return;
        };
        let tab = self.remove_tab(index);
        self.detached
            .push(Window::new(tab, index, position, None, true));
    }

    pub(super) fn show_detached(&self, ctx: &Context) {
        for window in &self.detached {
            window.show(ctx, self);
        }
    }

    pub(super) fn take_detached_remote_path(&self) -> Option<super::session::RemotePath> {
        self.detached
            .iter()
            .find_map(|window| window.state().remote_path.take())
    }

    pub(super) fn locate_in_detached_sftp(
        &self,
        ctx: &Context,
        target: &super::session::RemotePath,
    ) -> bool {
        for window in &self.detached {
            let mut state = window.state();
            if state.exit_requested.is_none()
                && let Some(tab) = state.tab.as_mut().filter(|tab| tab.matches_sftp(target))
                && let TabView::Sftp(view) = &mut tab.view
            {
                view.locate(target.file.clone());
                drop(state);
                focus(ctx, window.id);
                return true;
            }
        }
        false
    }

    pub(super) fn split_detached_tabs(&mut self, ctx: &Context) {
        for index in 0..self.detached.len() {
            let (direction, source) = {
                let mut state = self.detached[index].state();
                let Some(direction) = state.split_request.take() else {
                    continue;
                };
                (direction, state.tab.as_ref().and_then(Tab::split_source))
            };
            if let Some((profile, repaint)) = source
                && let Some(view) = self.terminal_for_split(ctx, profile, repaint)
            {
                let window = &self.detached[index];
                if let Some(Tab {
                    view: TabView::Terminal(panes),
                    ..
                }) = window.state().tab.as_mut()
                {
                    panes.split(view, direction);
                    ctx.request_repaint_of(window.id);
                }
            }
        }
    }

    pub(super) fn open_settings_from_detached(&mut self, ctx: &Context) {
        let mut requested = None;
        for window in &self.detached {
            requested = window.state().settings_requested.take().or(requested);
        }
        if let Some(command) = requested
            && self
                .menu_availability(ctx, self.menu.focus(ctx))
                .allows(command)
        {
            let page = if command == Command::About {
                Page::About
            } else {
                Page::General
            };
            if command == Command::ForwardingManager {
                self.open_forwarding_manager(ctx);
            } else {
                self.open_settings(ctx, page);
            }
            ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Focus);
        }
    }

    pub(super) fn restore_detached_tabs(&mut self, ctx: &Context) {
        let mut index = 0;
        while index < self.detached.len() {
            let window = &self.detached[index];
            let mut state = window.state();
            if let Some(Tab {
                view: TabView::Terminal(panes),
                ..
            }) = state.tab.as_mut()
            {
                let pane_count = panes.workspace_views().len();
                if panes.close_exited_panes(true) {
                    state.exit_requested = Some(Exit::Close);
                } else if panes.workspace_views().len() != pane_count {
                    ctx.request_repaint_of(window.id);
                }
            }
            let native_close = ctx.input(|input| {
                input
                    .raw
                    .viewports
                    .get(&window.id)
                    .is_some_and(egui::ViewportInfo::close_requested)
            });
            let Some(exit) = state
                .exit_requested
                .or(native_close.then_some(Exit::Return))
            else {
                index += 1;
                continue;
            };
            let tab = state.tab.take();
            drop(state);
            let window = self.detached.remove(index);
            if let Some(mut tab) = tab {
                if matches!(exit, Exit::Close) {
                    ctx.send_viewport_cmd_to(window.id, egui::ViewportCommand::Close);
                    tab.disconnect();
                    continue;
                }
                tab.blur();
                if let Some(repaint) = &tab.repaint {
                    repaint.detached.store(false, Ordering::Relaxed);
                }
                let id = tab.id;
                self.views
                    .insert(window.source_index.min(self.views.len()), tab);
                self.select(id);
                ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(ViewportId::ROOT, egui::ViewportCommand::Focus);
            }
        }
    }

    fn focused_detached(&self, ctx: &Context) -> Option<&Window> {
        ctx.input(|input| {
            if input.raw.focused {
                return None;
            }
            self.detached.iter().find(|window| {
                input
                    .raw
                    .viewports
                    .get(&window.id)
                    .and_then(|info| info.focused)
                    == Some(true)
            })
        })
    }

    pub(super) fn route_native_menu(&mut self, ctx: &Context) {
        if let Some(window) = self.focused_detached(ctx) {
            let mut state = window.state();
            self.menu.update_native(
                state.input.availability,
                &self.settings.shortcuts,
                self.workspace_files.recent_paths(),
            );
            if state.native_command.is_none()
                && let Some(MenuAction::Command(command)) = self.menu.take_native_action()
            {
                state.native_command = Some(command);
                ctx.request_repaint_of(window.id);
            }
        } else if let Some(action) = self.menu.take_native_action() {
            ctx.request_repaint_of(ViewportId::ROOT);
            if action == MenuAction::Command(Command::About) || ctx.input(|input| input.raw.focused)
            {
                self.activate_menu_action(ctx, self.menu.focus(ctx), action);
            }
        }
    }

    pub(super) fn refresh_native_menu(&self, ctx: &Context) {
        let availability = self.focused_detached(ctx).map_or_else(
            || self.menu_availability(ctx, self.menu.focus(ctx)),
            |window| window.state().input.availability,
        );
        self.menu.update_native(
            availability,
            &self.settings.shortcuts,
            self.workspace_files.recent_paths(),
        );
    }
}
