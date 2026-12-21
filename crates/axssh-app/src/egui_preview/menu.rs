//! Workspace commands shared by the system menu and the in-window menu bar.

use axssh_config::config::{ConfigStore, ShortcutSettings};
use eframe::egui::{self, Id, Key, KeyboardShortcut, Modifiers};
use tokio::runtime::Handle;

use super::{controls, shortcuts};
use shortcuts::editor::ShortcutEditor;

#[cfg(target_os = "macos")]
mod macos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    NewServer,
    NewGroup,
    Copy,
    Paste,
    SelectAll,
    ToggleSidebar,
    FindConnections,
    Fullscreen,
    LocalShell,
    SwitchSftp,
    PreviousTab,
    NextTab,
    CloseTab,
    Minimize,
    Shortcuts,
    About,
}

use Command::*;

const SECTIONS: &[(&str, &[Command])] = &[
    ("File", &[NewServer, NewGroup]),
    ("Edit", &[Copy, Paste, SelectAll]),
    ("View", &[ToggleSidebar, FindConnections, Fullscreen]),
    ("Pane", &[LocalShell, SwitchSftp]),
    ("Window", &[PreviousTab, NextTab, CloseTab, Minimize]),
    ("Help", &[Shortcuts, About]),
];

impl Command {
    pub(super) fn label(self) -> &'static str {
        match self {
            NewServer => "New SSH Server",
            NewGroup => "New Group",
            Copy => "Copy",
            Paste => "Paste",
            SelectAll => "Select All",
            ToggleSidebar => "Toggle Session Sidebar",
            FindConnections => "Find Connections",
            Fullscreen => "Toggle Full Screen",
            LocalShell => "New Local Shell",
            SwitchSftp => "Switch SSH/SFTP Tab",
            PreviousTab => "Previous Tab",
            NextTab => "Next Tab",
            CloseTab => "Close Current Tab",
            Minimize => "Minimize",
            Shortcuts => "Keyboard Shortcuts",
            About => "About AxSSH",
        }
    }

    pub(super) fn shortcut(self, settings: &ShortcutSettings) -> Option<KeyboardShortcut> {
        if let Some(value) = self.setting(settings) {
            return shortcuts::configured(value);
        }
        let command = platform_command();
        let shift_command = command | Modifiers::SHIFT;
        Some(match self {
            SelectAll => KeyboardShortcut::new(
                if cfg!(target_os = "macos") {
                    command
                } else {
                    shift_command
                },
                Key::A,
            ),
            LocalShell => KeyboardShortcut::new(shift_command, Key::T),
            FindConnections => KeyboardShortcut::new(shift_command, Key::L),
            Fullscreen => KeyboardShortcut::new(
                if cfg!(target_os = "macos") {
                    command | Modifiers::CTRL
                } else {
                    Modifiers::NONE
                },
                if cfg!(target_os = "macos") {
                    Key::F
                } else {
                    Key::F11
                },
            ),
            PreviousTab => KeyboardShortcut::new(shift_command, Key::OpenBracket),
            NextTab => KeyboardShortcut::new(shift_command, Key::CloseBracket),
            CloseTab => KeyboardShortcut::new(
                if cfg!(target_os = "macos") {
                    command
                } else {
                    shift_command
                },
                Key::W,
            ),
            Minimize if cfg!(target_os = "macos") => KeyboardShortcut::new(command, Key::M),
            _ => return None,
        })
    }

    fn setting(self, settings: &ShortcutSettings) -> Option<&str> {
        Some(match self {
            NewServer => &settings.new_session,
            ToggleSidebar => &settings.toggle_sidebar,
            SwitchSftp => &settings.open_sftp,
            Copy => &settings.copy_selection,
            Paste => &settings.paste,
            Shortcuts => &settings.open_settings,
            _ => return None,
        })
    }
}

pub(super) fn commands() -> impl Iterator<Item = Command> {
    SECTIONS
        .iter()
        .flat_map(|(_, commands)| commands.iter().copied())
}

pub(super) const EDITABLE_COMMANDS: &[Command] =
    &[Shortcuts, NewServer, ToggleSidebar, SwitchSftp, Copy, Paste];

#[derive(Clone, Copy, Default)]
pub(super) struct Availability {
    modal: bool,
    has_tab: bool,
    multiple_tabs: bool,
    can_open: bool,
    can_switch_sftp: bool,
    editable: bool,
    text_edit: bool,
    can_copy: bool,
    terminal_focused: bool,
}

impl Availability {
    pub(super) fn for_terminal_shortcuts() -> Self {
        Self {
            terminal_focused: true,
            ..Self::default()
        }
    }

    fn allows(self, command: Command) -> bool {
        !self.modal
            && match command {
                LocalShell => self.can_open,
                SwitchSftp => self.can_switch_sftp,
                CloseTab => self.has_tab,
                PreviousTab | NextTab => self.multiple_tabs,
                Copy => self.can_copy,
                Paste | SelectAll => self.editable,
                _ => true,
            }
    }

    pub(super) fn accepts_terminal_keys(self) -> bool {
        self.terminal_focused && !self.modal
    }

    pub(super) fn shortcut(
        self,
        command: Command,
        settings: &ShortcutSettings,
    ) -> Option<KeyboardShortcut> {
        if !self.terminal_focused && matches!(command, Copy | Paste | SelectAll) {
            let key = match command {
                Copy => Key::C,
                Paste => Key::V,
                _ => Key::A,
            };
            return Some(KeyboardShortcut::new(platform_command(), key));
        }
        let shortcut = command.shortcut(settings)?;
        // Keep an existing configured binding usable if it overlaps a newer fixed shortcut.
        let duplicate = !EDITABLE_COMMANDS.contains(&command)
            && EDITABLE_COMMANDS.iter().any(|&other| {
                (self.terminal_focused || !matches!(other, Copy | Paste))
                    && other.shortcut(settings) == Some(shortcut)
            });
        let text_shortcut = self.text_edit
            && !matches!(command, Copy | Paste | SelectAll)
            && [Key::A, Key::C, Key::V, Key::X, Key::Z, Key::Y].contains(&shortcut.logical_key)
            && shortcut.modifiers == platform_command();
        (!duplicate && !text_shortcut).then_some(shortcut)
    }
}

fn platform_command() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::MAC_CMD | Modifiers::COMMAND
    } else {
        Modifiers::CTRL
    }
}

#[derive(Default)]
pub(super) struct Menu {
    #[cfg(target_os = "macos")]
    native: Option<macos::NativeMenu>,
    dialog: Option<Command>,
    shortcut_editor: Option<Box<ShortcutEditor>>,
    workspace_focus: Option<Id>,
    bar_rect: Option<egui::Rect>,
    open_popup: Option<Id>,
}

impl Menu {
    pub(super) fn new(ctx: &egui::Context, settings: &ShortcutSettings) -> Self {
        #[cfg(target_os = "macos")]
        {
            Self {
                native: macos::NativeMenu::install(ctx, settings)
                    .inspect_err(|error| tracing::warn!(%error, "Cannot install AxSSH system menu"))
                    .ok(),
                ..Self::default()
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (ctx, settings);
            Self::default()
        }
    }

    fn has_native_menu(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.native.is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    fn take_native_command(&self) -> Option<Command> {
        #[cfg(target_os = "macos")]
        return self.native.as_ref()?.receive();
        #[cfg(not(target_os = "macos"))]
        None
    }

    pub(super) fn update_native(&self, availability: Availability, settings: &ShortcutSettings) {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.update(availability, settings);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (availability, settings);
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    fn open_dialog(&mut self, command: Command, settings: &ShortcutSettings) {
        self.dialog = Some(command);
        if command == Shortcuts {
            self.shortcut_editor = Some(Box::new(ShortcutEditor::new(settings)));
        }
    }

    pub(super) fn poll_shortcuts(&mut self, settings: &mut ShortcutSettings) {
        if let Some(updated) = self
            .shortcut_editor
            .as_mut()
            .and_then(|editor| editor.poll())
        {
            *settings = updated;
            self.shortcut_editor = None;
            self.dialog = None;
        }
    }

    pub(super) fn focus(&self, ctx: &egui::Context) -> Option<Id> {
        let interacting_with_bar = self.bar_rect.is_some_and(|rect| {
            ctx.input(|input| {
                (input.pointer.any_down() || input.pointer.any_released())
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| rect.contains(pos))
            })
        });
        let menu_open = self
            .open_popup
            .is_some_and(|id| egui::Popup::is_id_open(ctx, id));
        if interacting_with_bar || menu_open {
            self.workspace_focus
        } else {
            ctx.memory(|memory| memory.focused())
        }
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        settings: &ShortcutSettings,
        availability: Availability,
    ) -> Option<Command> {
        self.workspace_focus = self.focus(ui.ctx());
        let mut picked = None;
        self.open_popup = None;
        let bar = egui::MenuBar::new().ui(ui, |ui| {
            for (section, commands) in SECTIONS {
                let (button, popup) =
                    egui::containers::menu::MenuButton::new(*section).ui(ui, |ui| {
                        for &command in *commands {
                            let mut button = egui::Button::new(command.label());
                            if let Some(shortcut) = availability.shortcut(command, settings) {
                                button = button.shortcut_text(ui.ctx().format_shortcut(&shortcut));
                            }
                            if ui
                                .add_enabled(availability.allows(command), button)
                                .clicked()
                            {
                                picked = Some(command);
                                ui.close();
                            }
                        }
                    });
                if popup.is_some() {
                    self.open_popup = Some(egui::Popup::default_response_id(&button));
                }
            }
        });
        self.bar_rect = Some(bar.response.rect);
        picked
    }

    pub(super) fn show_dialog(
        &mut self,
        ctx: &egui::Context,
        settings: &ShortcutSettings,
        backdrop: egui::Color32,
        config: &ConfigStore,
        runtime: &Handle,
    ) {
        let Some(command) = self.dialog else { return };
        if let Some(editor) = &mut self.shortcut_editor {
            if editor.show(ctx, settings, backdrop, config, runtime) {
                self.shortcut_editor = None;
                self.dialog = None;
                ctx.request_repaint();
            }
            return;
        }
        let response = controls::dialog(
            ctx,
            Id::new("workspace-menu-dialog"),
            command.label(),
            backdrop,
            |ui| {
                ui.label("Local shells, SSH connections and SFTP transfers.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.button("Close").clicked()
                })
                .inner
            },
        );
        if response.inner || response.should_close() {
            self.dialog = None;
            ctx.request_repaint();
        }
    }
}

fn keyboard_command(
    input: &mut egui::InputState,
    settings: &ShortcutSettings,
    availability: Availability,
    native: bool,
) -> Option<Command> {
    for command in commands() {
        if !(availability.allows(command)
            || command == Copy && availability.accepts_terminal_keys())
            || (matches!(command, Copy | Paste | SelectAll) && !availability.terminal_focused)
        {
            continue;
        }
        let Some(shortcut) = availability.shortcut(command, settings) else {
            continue;
        };
        #[cfg(target_os = "macos")]
        if native && macos::key_equivalent(shortcut).is_some() {
            continue;
        }
        #[cfg(not(target_os = "macos"))]
        let _ = native;
        if let Some(index) = input.events.iter().position(|event| {
            matches!(
                event,
                egui::Event::Key { key, physical_key, pressed: true, modifiers, .. }
                if shortcuts::matches(shortcut, *key, *modifiers)
                    || matches!(command, PreviousTab | NextTab)
                        && physical_key.is_some_and(|key| shortcuts::matches(shortcut, key, *modifiers))
            )
        }) {
            let egui::Event::Key { repeat, modifiers, .. } = input.events.remove(index) else {
                return None;
            };
            if !modifiers.ctrl && !modifiers.command && !modifiers.mac_cmd
                && matches!(input.events.get(index), Some(egui::Event::Text(_)))
            {
                input.events.remove(index);
            }
            if repeat {
                return None;
            }
            return Some(command);
        }
    }
    None
}

impl super::Workspace {
    pub(super) fn show_menu_bar(
        &mut self,
        ui: &mut egui::Ui,
        palette: &axssh_config::config::ThemePalette,
    ) {
        let focus = self.menu.focus(ui.ctx());
        let availability = self.menu_availability(ui.ctx(), focus);
        let native = self.menu.has_native_menu();
        let queued = self.menu.take_native_command();
        if queued.is_some() {
            ui.ctx().request_repaint();
        }
        let command = queued.or_else(|| {
            ui.input_mut(|input| {
                keyboard_command(input, &self.settings.shortcuts, availability, native)
            })
        });
        if let Some(command) = command {
            self.activate_menu_command(ui.ctx(), focus, command);
        }

        if !native {
            let focus = self.menu.focus(ui.ctx());
            let availability = self.menu_availability(ui.ctx(), focus);
            let clicked = egui::Panel::top("workspace_menu")
                .exact_size(28.0)
                .frame(
                    egui::Frame::new()
                        .fill(super::color(&palette.panel))
                        .inner_margin(egui::Margin::symmetric(8, 2)),
                )
                .show(ui, |ui| {
                    self.menu.show(ui, &self.settings.shortcuts, availability)
                })
                .inner;
            if let Some(command) = clicked {
                self.activate_menu_command(ui.ctx(), focus, command);
            }
        }
    }

    pub(super) fn menu_availability(&self, ctx: &egui::Context, focus: Option<Id>) -> Availability {
        let active = self
            .active
            .and_then(|id| self.views.iter().find(|tab| tab.id == id));
        let view = active.map(|tab| &tab.view);
        let terminal = view.and_then(|view| match view {
            super::TabView::Terminal(view) if view.menu_target(focus) => Some(view),
            _ => None,
        });
        let text_edit = focus.is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        Availability {
            modal: self.menu.dialog_open()
                || self.saved_sessions.dialog_open()
                || view.is_some_and(|view| match view {
                    super::TabView::Terminal(view) => view.dialog_open(),
                    super::TabView::Sftp(view) => view.dialog_open(),
                })
                || ctx.memory(|memory| memory.top_modal_layer().is_some()),
            has_tab: active.is_some(),
            multiple_tabs: self.views.len() > 1,
            can_open: self.can_open_tab(),
            can_switch_sftp: self.other_connection().is_some_and(|(profile, kind)| {
                self.connection_tab(profile, kind).is_some()
                    || (self.can_open_tab() && self.sidebar.profile(profile).is_some())
            }),
            editable: text_edit || terminal.is_some_and(|view| view.menu_editable()),
            text_edit,
            can_copy: text_edit || terminal.is_some_and(|view| view.can_copy()),
            terminal_focused: terminal.is_some(),
        }
    }

    fn activate_menu_command(&mut self, ctx: &egui::Context, focus: Option<Id>, command: Command) {
        if !self.menu_availability(ctx, focus).allows(command) {
            return;
        }
        match command {
            NewServer | NewGroup => {
                let action = if command == NewGroup {
                    super::sidebar::Management::NewGroup
                } else {
                    super::sidebar::Management::NewServer(String::new())
                };
                self.saved_sessions.activate(
                    action,
                    &self.sidebar,
                    ctx,
                    &self.runtime,
                    &self.credential_access,
                );
            }
            LocalShell => self.open_local(ctx),
            ToggleSidebar => self.sidebar.toggle(),
            FindConnections => self.sidebar.focus_search(),
            Fullscreen => ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                !ctx.input(|input| input.viewport().fullscreen.unwrap_or_default()),
            )),
            Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            CloseTab => {
                if let Some(id) = self.active {
                    self.close(id);
                }
            }
            PreviousTab | NextTab => {
                if let Some(index) = self
                    .views
                    .iter()
                    .position(|tab| Some(tab.id) == self.active)
                {
                    let len = self.views.len();
                    let offset = if command == NextTab { 1 } else { len - 1 };
                    self.select(self.views[(index + offset) % len].id);
                }
            }
            SwitchSftp => {
                if let Some((id, kind)) = self.other_connection() {
                    if let Some(tab) = self.connection_tab(id, kind) {
                        self.select(tab);
                    } else if let Some(profile) = self.sidebar.profile(id).cloned() {
                        match kind {
                            super::Kind::Ssh => self.open_ssh(ctx, profile),
                            super::Kind::Sftp => self.open_sftp(ctx, profile),
                        }
                    }
                }
            }
            Shortcuts | About => self.menu.open_dialog(command, &self.settings.shortcuts),
            Copy | Paste | SelectAll => {
                if let Some(id) = focus {
                    self.edit_from_menu(ctx, id, command);
                }
            }
        }
        ctx.request_repaint();
    }

    fn edit_from_menu(&mut self, ctx: &egui::Context, focus: Id, command: Command) {
        ctx.memory_mut(|memory| memory.request_focus(focus));
        if command == Paste {
            shortcuts::request_paste(ctx, focus);
            return;
        }
        if let Some(tab) = self.active_tab_mut()
            && let super::TabView::Terminal(view) = &mut tab.view
            && view.menu_target(Some(focus))
        {
            if command == Copy {
                view.copy_from_menu();
            } else {
                view.select_visible_from_menu();
            }
            return;
        }

        let event = if command == Copy {
            egui::Event::Copy
        } else {
            egui::Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }
        };
        ctx.input_mut(|input| input.events.push(event));
    }

    fn other_connection(&self) -> Option<(uuid::Uuid, super::Kind)> {
        let tab = self.views.iter().find(|tab| Some(tab.id) == self.active)?;
        let kind = match tab.view {
            super::TabView::Terminal(_) => super::Kind::Sftp,
            super::TabView::Sftp(_) => super::Kind::Ssh,
        };
        Some((tab.profile_id?, kind))
    }

    fn connection_tab(&self, id: uuid::Uuid, kind: super::Kind) -> Option<u64> {
        self.views.iter().find_map(|tab| {
            (tab.profile_id == Some(id)
                && matches!(
                    (&tab.view, kind),
                    (super::TabView::Terminal(_), super::Kind::Ssh)
                        | (super::TabView::Sftp(_), super::Kind::Sftp)
                ))
            .then_some(tab.id)
        })
    }
}

#[cfg(test)]
mod tests;
