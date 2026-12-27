//! Workspace commands shared by the system menu and the in-window menu bar.

use axssh_config::config::ShortcutSettings;
use eframe::egui::{self, Id, Key, KeyboardShortcut, Modifiers};

use super::{i18n::Localizer, panes::Direction, settings::Page, shortcuts, sidebar::Management};

#[cfg(target_os = "macos")]
mod macos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    NewServer,
    NewGroup,
    ImportSessions,
    ImportOpenSsh,
    ExportSelected,
    WorkspaceOpen,
    WorkspaceRecent,
    WorkspaceSave,
    WorkspaceSaveAs,
    WorkspaceClearRecent,
    Copy,
    Paste,
    SelectAll,
    ToggleSidebar,
    FindConnections,
    Fullscreen,
    LocalShell,
    SwitchSftp,
    SplitRight,
    SplitDown,
    OpenRemoteCommandPanel,
    PortForwarding,
    ForwardingManager,
    PreviousTab,
    NextTab,
    DetachTab,
    ReturnTab,
    CloseTab,
    Minimize,
    Settings,
    Shortcuts,
    About,
}

use Command::*;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum MenuAction {
    Command(Command),
    OpenRecent(String),
}

const SECTIONS: &[(&str, &[Command])] = &[
    (
        "menu-file",
        &[
            NewServer,
            NewGroup,
            ImportSessions,
            ImportOpenSsh,
            ExportSelected,
            WorkspaceOpen,
            WorkspaceRecent,
            WorkspaceSave,
            WorkspaceSaveAs,
        ],
    ),
    ("menu-edit", &[Copy, Paste, SelectAll, Settings]),
    ("menu-view", &[ToggleSidebar, FindConnections, Fullscreen]),
    (
        "menu-pane",
        &[
            LocalShell,
            SplitRight,
            SplitDown,
            SwitchSftp,
            OpenRemoteCommandPanel,
            PortForwarding,
            ForwardingManager,
        ],
    ),
    (
        "menu-window",
        &[
            PreviousTab,
            NextTab,
            DetachTab,
            ReturnTab,
            CloseTab,
            Minimize,
        ],
    ),
    ("menu-help", &[Shortcuts, About]),
];

pub(super) const MENU_HEIGHT: f32 = 34.0;

fn menu_bar_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    style.spacing.item_spacing.x = 2.0;
    style.spacing.interact_size.y = MENU_HEIGHT - 8.0;
}

fn menu_popup_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = egui::vec2(6.0, 3.0);
    style.spacing.interact_size.y = 24.0;
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn menu_width(ui: &egui::Ui) -> f32 {
    let locale = Localizer::current(ui.ctx());
    let font = egui::TextStyle::Button.resolve(ui.style());
    let mut style = (**ui.style()).clone();
    menu_bar_style(&mut style);
    SECTIONS
        .iter()
        .map(|(section, _)| {
            let label = ui.painter().layout_no_wrap(
                locale.text(section).into_owned(),
                font.clone(),
                egui::Color32::WHITE,
            );
            (label.size().x + 2.0 * style.spacing.button_padding.x)
                .max(style.spacing.interact_size.x)
                .ceil()
        })
        .sum::<f32>()
        + style.spacing.item_spacing.x * (SECTIONS.len() - 1) as f32
}

impl Command {
    pub(super) fn message(self) -> &'static str {
        match self {
            NewServer => "shortcut-new-server",
            NewGroup => "shortcut-new-group",
            ImportSessions => "shortcut-import-sessions",
            ImportOpenSsh => "openssh-title",
            ExportSelected => "shortcut-export-selected",
            WorkspaceOpen => "workspace-open",
            WorkspaceRecent => "workspace-recent",
            WorkspaceSave => "workspace-save",
            WorkspaceSaveAs => "workspace-save-as",
            WorkspaceClearRecent => "workspace-clear-recent",
            Copy => "menu-copy",
            Paste => "menu-paste",
            SelectAll => "menu-select-all",
            ToggleSidebar => "shortcut-toggle-sidebar",
            FindConnections => "shortcut-find-connections",
            Fullscreen => "shortcut-fullscreen",
            LocalShell => "shortcut-local-shell",
            SwitchSftp => "shortcut-switch-sftp",
            SplitRight => "terminal-split-right",
            SplitDown => "terminal-split-down",
            OpenRemoteCommandPanel => "remote-command",
            PortForwarding => "forward-title",
            ForwardingManager => "forward-manager",
            PreviousTab => "shortcut-previous-tab",
            NextTab => "shortcut-next-tab",
            DetachTab => "tab-detach",
            ReturnTab => "tab-return",
            CloseTab => "shortcut-close-tab",
            Minimize => "shortcut-minimize",
            Settings => "settings",
            Shortcuts => "shortcut-keyboard-shortcuts",
            About => "shortcut-about",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            NewServer => "New SSH Server",
            NewGroup => "New Group",
            ImportSessions => "Import from Clipboard",
            ImportOpenSsh => "Import OpenSSH Configuration",
            ExportSelected => "Export Selected to Clipboard",
            WorkspaceOpen => "Open Workspace",
            WorkspaceRecent => "Open Recent Workspace",
            WorkspaceSave => "Save Workspace",
            WorkspaceSaveAs => "Save Workspace As",
            WorkspaceClearRecent => "Clear Recent Workspaces",
            Copy => "Copy",
            Paste => "Paste",
            SelectAll => "Select All",
            ToggleSidebar => "Toggle Session Sidebar",
            FindConnections => "Find Connections",
            Fullscreen => "Toggle Full Screen",
            LocalShell => "New Local Shell",
            SwitchSftp => "Switch SSH/SFTP Tab",
            SplitRight => "Split Right",
            SplitDown => "Split Down",
            OpenRemoteCommandPanel => "Run Remote Command",
            PortForwarding => "Port Forwarding",
            ForwardingManager => "Forwarding Manager",
            PreviousTab => "Previous Tab",
            NextTab => "Next Tab",
            DetachTab => "Move Tab to New Window",
            ReturnTab => "Return Tab to Main Window",
            CloseTab => "Close Current Tab",
            Minimize => "Minimize",
            Settings => "Settings",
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
            SplitRight => KeyboardShortcut::new(Modifiers::ALT | Modifiers::SHIFT, Key::L),
            SplitDown => KeyboardShortcut::new(Modifiers::ALT | Modifiers::SHIFT, Key::J),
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

    pub(super) fn setting(self, settings: &ShortcutSettings) -> Option<&str> {
        Some(match self {
            NewServer => &settings.new_session,
            ImportSessions => &settings.import_sessions,
            ExportSelected => &settings.export_selected,
            ToggleSidebar => &settings.toggle_sidebar,
            SwitchSftp => &settings.open_sftp,
            ForwardingManager => &settings.open_forwarding_manager,
            Copy => &settings.copy_selection,
            Paste => &settings.paste,
            Settings => &settings.open_settings,
            _ => return None,
        })
    }

    pub(super) fn split_direction(self) -> Option<Direction> {
        match self {
            SplitRight => Some(Direction::Right),
            SplitDown => Some(Direction::Down),
            _ => None,
        }
    }
}

pub(super) fn commands() -> impl Iterator<Item = Command> {
    SECTIONS
        .iter()
        .flat_map(|(_, commands)| commands.iter().copied())
        .chain([WorkspaceClearRecent])
}

pub(super) const EDITABLE_COMMANDS: &[Command] = &[
    Settings,
    NewServer,
    ImportSessions,
    ExportSelected,
    ToggleSidebar,
    SwitchSftp,
    ForwardingManager,
    Copy,
    Paste,
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Availability {
    modal: bool,
    detached: bool,
    has_tab: bool,
    multiple_tabs: bool,
    can_open: bool,
    saving_settings: bool,
    can_switch_sftp: bool,
    can_split: bool,
    can_run_remote_command: bool,
    can_detach: bool,
    editable: bool,
    text_edit: bool,
    can_copy: bool,
    terminal_focused: bool,
    has_recent_workspaces: bool,
    can_export_selection: bool,
}

impl Availability {
    pub(super) fn for_terminal_shortcuts() -> Self {
        Self {
            terminal_focused: true,
            ..Self::default()
        }
    }

    pub(super) fn allows(self, command: Command) -> bool {
        !self.modal
            && (!self.detached
                || matches!(
                    command,
                    Copy | Paste
                        | SelectAll
                        | ReturnTab
                        | CloseTab
                        | Fullscreen
                        | Minimize
                        | SplitRight
                        | SplitDown
                        | OpenRemoteCommandPanel
                        | PortForwarding
                        | ForwardingManager
                        | Settings
                        | About
                ))
            && match command {
                LocalShell => self.can_open,
                NewServer | NewGroup | ImportSessions | ImportOpenSsh => !self.saving_settings,
                ExportSelected => self.can_export_selection && !self.saving_settings,
                WorkspaceOpen | WorkspaceSave | WorkspaceSaveAs => !self.saving_settings,
                WorkspaceRecent | WorkspaceClearRecent => {
                    self.has_recent_workspaces && !self.saving_settings
                }
                SwitchSftp => self.can_switch_sftp,
                SplitRight | SplitDown => self.can_split,
                OpenRemoteCommandPanel | PortForwarding => self.can_run_remote_command,
                DetachTab => self.can_detach,
                ReturnTab => self.detached && self.has_tab,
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

    pub(super) fn detached(
        ctx: &egui::Context,
        tab: &super::Tab,
        focus: Option<Id>,
        can_split: bool,
    ) -> Self {
        let mut availability = Self::for_view(ctx, Some(&tab.view), focus);
        availability.detached = true;
        availability.can_split = can_split;
        availability
    }

    fn for_view(ctx: &egui::Context, view: Option<&super::TabView>, focus: Option<Id>) -> Self {
        let terminal = match view {
            Some(super::TabView::Terminal(view)) => view.target(focus),
            _ => None,
        };
        let text_edit = focus.is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        Self {
            modal: ctx.memory(|memory| memory.top_modal_layer().is_some())
                || match view {
                    Some(super::TabView::Terminal(view)) => view.dialog_open(),
                    Some(super::TabView::Sftp(view)) => view.dialog_open(),
                    Some(super::TabView::Forwarding(view)) => view.dialog_open(),
                    _ => false,
                },
            has_tab: view.is_some(),
            editable: text_edit || terminal.is_some_and(|view| view.menu_editable()),
            text_edit,
            can_copy: text_edit || terminal.is_some_and(|view| view.can_copy()),
            terminal_focused: terminal.is_some(),
            can_run_remote_command: matches!(
                view,
                Some(super::TabView::Terminal(panes)) if panes.remote_command_target(focus).is_some()
            ),
            ..Self::default()
        }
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
    workspace_focus: Option<Id>,
    bar_rect: Option<egui::Rect>,
    open_popup: Option<Id>,
}

impl Menu {
    pub(super) fn new(
        ctx: &egui::Context,
        settings: &ShortcutSettings,
        locale: &Localizer,
    ) -> Self {
        #[cfg(target_os = "macos")]
        {
            Self {
                native: macos::NativeMenu::install(ctx, settings, locale)
                    .inspect_err(|error| tracing::warn!(%error, "Cannot install AxSSH system menu"))
                    .ok(),
                ..Self::default()
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (ctx, settings, locale);
            Self::default()
        }
    }

    pub(super) fn relabel(&self, locale: &Localizer) {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.relabel(locale);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = locale;
    }

    pub(super) fn has_native_menu(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.native.is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    pub(super) fn take_native_action(&self) -> Option<MenuAction> {
        #[cfg(target_os = "macos")]
        return self.native.as_ref()?.receive();
        #[cfg(not(target_os = "macos"))]
        None
    }

    pub(super) fn update_native(
        &self,
        availability: Availability,
        settings: &ShortcutSettings,
        recent: &[String],
    ) {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.update(availability, settings, recent);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (availability, settings, recent);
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
        recent: &[String],
    ) -> Option<MenuAction> {
        self.workspace_focus = self.focus(ui.ctx());
        let locale = Localizer::current(ui.ctx());
        let mut picked = None;
        self.open_popup = None;
        let bar = egui::ScrollArea::horizontal()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::MenuBar::new()
                    .style(menu_bar_style)
                    .config(egui::containers::menu::MenuConfig::new().style(menu_popup_style))
                    .ui(ui, |ui| {
                        for (section, commands) in SECTIONS {
                            let (button, popup) = egui::containers::menu::MenuButton::new(
                                locale.text(section),
                            )
                            .ui(ui, |ui| {
                                show_section(ui, &locale, commands, settings, availability, recent)
                            });
                            if let Some(popup) = popup {
                                self.open_popup = Some(egui::Popup::default_response_id(&button));
                                picked = popup.inner.or(picked.take());
                            }
                        }
                    });
            });
        self.bar_rect = Some(bar.inner_rect);
        picked
    }
}

fn show_section(
    ui: &mut egui::Ui,
    locale: &Localizer,
    commands: &[Command],
    settings: &ShortcutSettings,
    availability: Availability,
    recent: &[String],
) -> Option<MenuAction> {
    for &command in commands {
        if command == WorkspaceRecent {
            if let Some(action) = show_recent_menu(ui, locale, availability, recent) {
                return Some(action);
            }
            continue;
        }
        let mut button = egui::Button::new(locale.text(command.message()));
        if let Some(shortcut) = availability.shortcut(command, settings) {
            button = button.shortcut_text(ui.ctx().format_shortcut(&shortcut));
        }
        if ui
            .add_enabled(availability.allows(command), button)
            .clicked()
        {
            ui.close();
            return Some(MenuAction::Command(command));
        }
    }
    None
}

fn show_recent_menu(
    ui: &mut egui::Ui,
    locale: &Localizer,
    availability: Availability,
    recent: &[String],
) -> Option<MenuAction> {
    let mut picked = None;
    ui.add_enabled_ui(availability.allows(WorkspaceRecent), |ui| {
        let (header, popup) = egui::containers::menu::SubMenuButton::new(
            locale.text(WorkspaceRecent.message()),
        )
        .ui(ui, |ui| {
            ui.set_max_width(360.0);
            let mut first = None;
            for path in recent {
                let response = ui
                    .add(egui::Button::new(path.as_str()).truncate())
                    .on_hover_text(path);
                first.get_or_insert(response.id);
                if response.clicked() {
                    picked = Some(MenuAction::OpenRecent(path.clone()));
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .button(locale.text(WorkspaceClearRecent.message()))
                .clicked()
            {
                picked = Some(MenuAction::Command(WorkspaceClearRecent));
                ui.close();
            }
            first
        });
        if header.clicked()
            && !header.clicked_by(egui::PointerButton::Primary)
            && let Some(first) = popup.and_then(|popup| popup.inner)
        {
            ui.memory_mut(|memory| memory.request_focus(first));
        }
    });
    picked
}

pub(super) fn keyboard_command(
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
                    || matches!(command, PreviousTab | NextTab | SplitRight | SplitDown)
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
        let command = ui.input_mut(|input| {
            keyboard_command(input, &self.settings.shortcuts, availability, native)
        });
        if let Some(command) = command {
            self.activate_menu_command(ui.ctx(), focus, command);
        }

        if !native {
            let focus = self.menu.focus(ui.ctx());
            let availability = self.menu_availability(ui.ctx(), focus);
            let menu = |ui: &mut egui::Ui| {
                self.menu.show(
                    ui,
                    &self.settings.shortcuts,
                    availability,
                    self.workspace_files.recent_paths(),
                )
            };
            let frame = egui::Frame::new().fill(super::color(&palette.panel));
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            let clicked = egui::Panel::top("workspace_menu")
                .exact_size(MENU_HEIGHT)
                .frame(frame)
                .show(ui, |ui| {
                    let width = menu_width(ui);
                    super::desktop_titlebar::show(ui, palette, width, menu)
                })
                .inner;
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            let clicked = egui::Panel::top("workspace_menu")
                .exact_size(MENU_HEIGHT)
                .frame(frame.inner_margin(egui::Margin::symmetric(8, 4)))
                .show(ui, menu)
                .inner;
            if let Some(action) = clicked {
                self.activate_menu_action(ui.ctx(), focus, action);
            }
        }
    }

    pub(super) fn menu_availability(&self, ctx: &egui::Context, focus: Option<Id>) -> Availability {
        let active = self
            .active
            .and_then(|id| self.views.iter().find(|tab| tab.id == id));
        let availability = Availability::for_view(ctx, active.map(|tab| &tab.view), focus);
        Availability {
            modal: availability.modal
                || self.settings_dialog_open()
                || self.saved_sessions.dialog_open()
                || self.workspace_files.active(),
            has_recent_workspaces: !self.workspace_files.recent_paths().is_empty(),
            can_export_selection: self.sidebar.can_export_selection(),
            multiple_tabs: self.views.len() > 1,
            can_open: self.can_open_tab(),
            can_split: active.is_some_and(|tab| self.can_split(tab)),
            can_detach: active.is_some_and(super::Tab::can_detach) && self.can_detach_tabs(ctx),
            saving_settings: self.settings_save_in_progress(),
            can_switch_sftp: self.other_connection().is_some_and(|(profile, kind)| {
                self.connection_tab(profile, kind).is_some()
                    || (self.can_open_tab() && self.sidebar.profile(profile).is_some())
            }),
            ..availability
        }
    }

    pub(super) fn activate_menu_action(
        &mut self,
        ctx: &egui::Context,
        focus: Option<Id>,
        action: MenuAction,
    ) {
        match action {
            MenuAction::Command(command) => self.activate_menu_command(ctx, focus, command),
            MenuAction::OpenRecent(path) => {
                if self.menu_availability(ctx, focus).allows(WorkspaceRecent) {
                    self.open_recent_workspace(path);
                    ctx.request_repaint();
                }
            }
        }
    }

    pub(super) fn activate_menu_command(
        &mut self,
        ctx: &egui::Context,
        focus: Option<Id>,
        command: Command,
    ) {
        if !self.menu_availability(ctx, focus).allows(command) {
            return;
        }
        match command {
            WorkspaceRecent => {}
            WorkspaceOpen | WorkspaceSave | WorkspaceSaveAs | WorkspaceClearRecent => {
                self.workspace_file_action(ctx, command);
            }
            NewServer | NewGroup | ExportSelected => {
                let action = match command {
                    NewGroup => Some(Management::NewGroup),
                    ExportSelected => self.sidebar.export_selection(),
                    _ => Some(Management::NewServer(String::new())),
                };
                if let Some(action) = action {
                    self.manage_saved_session(ctx, action);
                }
            }
            ImportSessions => self.saved_sessions.request_import(ctx),
            ImportOpenSsh => self.saved_sessions.open_openssh_import(ctx),
            LocalShell => self.open_local(ctx),
            OpenRemoteCommandPanel | PortForwarding => {
                open_ssh_tool(self.active_tab_mut(), focus, command);
            }
            ForwardingManager => self.open_forwarding_manager(ctx),
            SplitRight | SplitDown => {
                if let Some(direction) = command.split_direction() {
                    self.split_active(ctx, direction);
                }
            }
            ToggleSidebar => self.sidebar.toggle(),
            FindConnections => self.sidebar.focus_search(),
            Fullscreen => ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                !ctx.input(|input| input.viewport().fullscreen.unwrap_or_default()),
            )),
            Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            DetachTab => {
                if let Some(id) = self.active {
                    self.detach(ctx, id, None);
                }
            }
            ReturnTab => {}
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
                            super::Kind::Terminal => self.open_profile(ctx, profile),
                            super::Kind::Sftp => self.open_sftp(ctx, profile),
                        }
                    }
                }
            }
            Settings => self.open_settings(ctx, Page::General),
            Shortcuts => self.open_settings(ctx, Page::Shortcuts),
            About => {
                self.open_settings(ctx, Page::About);
                ctx.send_viewport_cmd_to(
                    egui::ViewportId::ROOT,
                    egui::ViewportCommand::Minimized(false),
                );
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
            }
            Copy | Paste | SelectAll => {
                if let Some(id) = focus {
                    let copy_on_select = self.settings.appearance.copy_selection_on_select;
                    edit_from_menu(ctx, self.active_tab_mut(), id, command, copy_on_select);
                }
            }
        }
        ctx.request_repaint();
    }
}

pub(super) fn open_ssh_tool(tab: Option<&mut super::Tab>, focus: Option<Id>, command: Command) {
    if let Some(super::TabView::Terminal(panes)) = tab.map(|tab| &mut tab.view) {
        panes.open_ssh_tool(focus, command == PortForwarding);
    }
}

pub(super) fn edit_from_menu(
    ctx: &egui::Context,
    tab: Option<&mut super::Tab>,
    focus: Id,
    command: Command,
    copy_on_select: bool,
) {
    ctx.memory_mut(|memory| memory.request_focus(focus));
    if let Some(tab) = tab
        && let super::TabView::Terminal(panes) = &mut tab.view
        && let Some(view) = panes.target_mut(focus)
    {
        match command {
            Copy => view.copy_from_menu(),
            Paste => view.paste_from_clipboard(None),
            _ => view.select_visible_from_menu(copy_on_select),
        }
        return;
    }
    if command == Paste {
        shortcuts::request_paste(ctx, focus);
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

impl super::Workspace {
    fn other_connection(&self) -> Option<(uuid::Uuid, super::Kind)> {
        let tab = self.views.iter().find(|tab| Some(tab.id) == self.active)?;
        let id = tab.profile_id?;
        self.sidebar.profile(id)?.ssh()?;
        let kind = match tab.view {
            super::TabView::Terminal(_) => super::Kind::Sftp,
            super::TabView::Sftp(_) => super::Kind::Terminal,
            super::TabView::Settings(_)
            | super::TabView::Forwarding(_)
            | super::TabView::ProfileEditor(_) => return None,
        };
        Some((id, kind))
    }

    fn connection_tab(&self, id: uuid::Uuid, kind: super::Kind) -> Option<u64> {
        self.views.iter().find_map(|tab| {
            (tab.profile_id == Some(id)
                && matches!(
                    (&tab.view, kind),
                    (super::TabView::Terminal(_), super::Kind::Terminal)
                        | (super::TabView::Sftp(_), super::Kind::Sftp)
                ))
            .then_some(tab.id)
        })
    }
}

#[cfg(test)]
mod tests;
