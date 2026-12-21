use std::ops::RangeInclusive;

use axssh_config::config::{
    self, CredentialStorage, SYSTEM_DEFAULT_SHELL, ThemeMode, ThemePalette, ThemePaletteKind,
    UiLanguage, system_icon_choices,
};
use eframe::egui::{self, Align, Layout, Rect, Response, Ui, vec2};

use super::super::menu::{Availability, Command, EDITABLE_COMMANDS, commands};
use super::super::shortcuts::editor;
use super::{PAGES, Page, SettingsView, Sidebar, bold, color};

pub(super) fn show(
    view: &mut SettingsView,
    ui: &mut Ui,
    palette: &ThemePalette,
    sidebar: &Sidebar,
) {
    let query = view.search.trim().to_lowercase();
    let mut form = Form {
        ui,
        palette,
        query: &query,
        page: view.page,
        shown: false,
        group: "",
        group_started: false,
    };
    let draft = &mut view.draft;
    for page in PAGES {
        if query.is_empty() && view.page != page {
            continue;
        }
        form.page = page;
        match page {
            Page::General => {
                form.group("Interface");
                form.row(
                    "Language",
                    "Language used by the release interface",
                    |ui, width, label| {
                        let options = std::iter::once(UiLanguage::SYSTEM)
                            .chain(UiLanguage::bundled())
                            .map(|option| (option, option.native_name()));
                        combo(ui, width, label, &mut draft.ui_language, options);
                    },
                );
                form.group("Defaults");
                form.row(
                    "Local shell",
                    "Executable used for new local terminal tabs",
                    |ui, width, label| {
                        let mut options = draft.terminal.clone();
                        options.merge_known_shells(view.discovered_shells.iter().cloned());
                        let options = options.known_shells.into_iter().map(|shell| {
                            let name = if shell == SYSTEM_DEFAULT_SHELL {
                                "System default".to_owned()
                            } else {
                                shell.clone()
                            };
                            (shell, name)
                        });
                        combo(ui, width, label, &mut draft.terminal.local_shell, options);
                    },
                );
                form.row(
                    "Local shell icon",
                    "System icon shown for local terminal tabs",
                    |ui, width, label| {
                        let selected = &mut draft.appearance.local_shell_icon_override;
                        let icon = selected
                            .as_deref()
                            .or_else(|| config::system_icon_id(std::env::consts::OS));
                        let slot =
                            Rect::from_min_size(ui.cursor().min + vec2(6.0, 7.0), vec2(18.0, 18.0));
                        let preview = sidebar.paint_system_icon(
                            ui.painter(),
                            slot,
                            icon,
                            color(&palette.text),
                        );
                        let options = std::iter::once((None, "Automatic")).chain(
                            system_icon_choices()
                                .iter()
                                .map(|icon| (Some(icon.id.to_owned()), icon.name)),
                        );
                        if preview {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.add_space(29.0);
                                combo(ui, (width - 29.0).max(1.0), label, selected, options);
                            });
                        } else {
                            combo(ui, width, label, selected, options);
                        }
                    },
                );
                form.row(
                    "Remembered password storage",
                    "Default backend for new saved passwords in the release frontend",
                    |ui, width, label| {
                        combo(
                            ui,
                            width,
                            label,
                            &mut draft.credential_storage,
                            [
                                (CredentialStorage::SystemKeyring, "System credential store"),
                                (
                                    CredentialStorage::EncryptedVault,
                                    "Encrypted application vault",
                                ),
                            ],
                        );
                    },
                );
                form.row(
                    "Default terminal size",
                    "10–300 columns, 3–100 rows",
                    |ui, width, _| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let size = (width - 28.0) * 0.5;
                            number(
                                ui,
                                size,
                                &mut draft.terminal.default_columns,
                                config::MIN_TERMINAL_COLUMNS..=config::MAX_TERMINAL_COLUMNS,
                            )
                            .on_hover_text("Default terminal columns");
                            ui.label("×");
                            number(
                                ui,
                                size,
                                &mut draft.terminal.default_rows,
                                config::MIN_TERMINAL_ROWS..=config::MAX_TERMINAL_ROWS,
                            )
                            .on_hover_text("Default terminal rows");
                        });
                    },
                );
            }
            Page::Appearance => {
                form.group("Theme");
                form.row(
                    "Display mode",
                    "Choose light, dark, or follow the operating system",
                    |ui, width, label| {
                        combo(
                            ui,
                            width,
                            label,
                            &mut draft.appearance.theme.mode,
                            [
                                (ThemeMode::System, "Follow system"),
                                (ThemeMode::Light, "Light"),
                                (ThemeMode::Dark, "Dark"),
                            ],
                        );
                    },
                );
                form.row(
                    "Color palette",
                    "Colors used by the interface and terminal",
                    |ui, width, label| {
                        combo(
                            ui,
                            width,
                            label,
                            &mut draft.appearance.theme.palette,
                            [
                                (ThemePaletteKind::AxSsh, "AxSSH"),
                                (ThemePaletteKind::Solarized, "Solarized"),
                                (ThemePaletteKind::Arctic, "Arctic"),
                                (ThemePaletteKind::Tokyo, "Tokyo"),
                                (ThemePaletteKind::Ember, "Ember"),
                                (ThemePaletteKind::Forest, "Forest"),
                                (ThemePaletteKind::Custom, "Custom"),
                            ],
                        );
                    },
                );
                form.toggle(
                    "Tint system icons",
                    "Use theme colors for local and server icons",
                    &mut draft.appearance.system_icons_follow_theme,
                );
            }
            Page::Terminal => {
                form.group("Text");
                form.number(
                    "Font size",
                    "Terminal text size in points",
                    &mut draft.appearance.terminal_font_size,
                    config::MIN_TERMINAL_FONT_SIZE..=config::MAX_TERMINAL_FONT_SIZE,
                );
                form.number(
                    "Line height",
                    "Percentage of the font's line height",
                    &mut draft.appearance.terminal_line_height_percent,
                    config::MIN_TERMINAL_LINE_HEIGHT..=config::MAX_TERMINAL_LINE_HEIGHT,
                );
                form.number(
                    "Text brightness",
                    "Terminal text brightness in percent",
                    &mut draft.appearance.terminal_text_brightness_percent,
                    config::MIN_TERMINAL_TEXT_BRIGHTNESS_PERCENT
                        ..=config::MAX_TERMINAL_TEXT_BRIGHTNESS_PERCENT,
                );
                form.toggle(
                    "Bright bold text",
                    "Use bright ANSI colors for bold text",
                    &mut draft.appearance.bright_bold_text,
                );
                form.toggle(
                    "Semantic highlighting",
                    "Highlight links and recognizable output",
                    &mut draft.appearance.terminal_semantic_highlighting,
                );
                form.group("Behavior");
                form.toggle(
                    "Blinking cursor",
                    "Allow the terminal cursor to blink",
                    &mut draft.appearance.terminal_cursor_blink,
                );
                form.number(
                    "Scrollback lines",
                    "History kept by newly opened terminals",
                    &mut draft.terminal.scrollback_lines,
                    config::MIN_SCROLLBACK_LINES..=config::MAX_SCROLLBACK_LINES,
                );
            }
            Page::X11 => {
                form.group("Forwarding");
                form.row(
                    "X11 forwarding",
                    "Configure X11 forwarding in the release frontend",
                    |_, _, _| {},
                );
            }
            Page::Sftp => {
                form.group("Transfers");
                form.number(
                    "Simultaneous transfers per tab",
                    "Applies to newly opened SFTP tabs",
                    &mut draft.sftp_transfers.per_tab_transfers,
                    config::MIN_SFTP_PER_TAB_TRANSFERS..=config::MAX_SFTP_PER_TAB_TRANSFERS,
                );
                form.number(
                    "Global simultaneous uploads",
                    "Upload limit across all SFTP tabs",
                    &mut draft.sftp_transfers.global_uploads,
                    config::MIN_SFTP_GLOBAL_UPLOADS..=config::MAX_SFTP_GLOBAL_UPLOADS,
                );
                form.number(
                    "Bandwidth limit (MiB/s)",
                    "Per connection for new SFTP tabs. Zero means unlimited.",
                    &mut draft.sftp_transfers.rate_limit_mib_per_second,
                    0..=config::MAX_SFTP_RATE_LIMIT_MIB_PER_SECOND,
                );
            }
            Page::Workspace => {
                form.group("Layout");
                form.number(
                    "Session sidebar width",
                    "Width of the expanded session sidebar in points",
                    &mut draft.workspace.sidebar_width,
                    config::MIN_SIDEBAR_WIDTH..=config::MAX_SIDEBAR_WIDTH,
                );
                form.number(
                    "Tab width",
                    "Width of workspace tabs in points",
                    &mut draft.workspace.tab_width,
                    config::MIN_TAB_WIDTH..=config::MAX_TAB_WIDTH,
                );
            }
            Page::Shortcuts => {
                form.group("Editable");
                let defaults = &mut config::ShortcutSettings::default();
                for ((command, value), (_, default)) in
                    editor::editable_fields(&mut draft.shortcuts)
                        .into_iter()
                        .zip(editor::editable_fields(defaults))
                {
                    let name = match command {
                        Command::Copy => "Copy Terminal Selection",
                        Command::Paste => "Paste into Terminal",
                        _ => command.label(),
                    };
                    form.row(name, "", |ui, width, label| {
                        ui.horizontal(|ui| {
                            let reset_width = 60.0;
                            let spacing = ui.spacing().item_spacing.x;
                            ui.add_sized(
                                [(width - reset_width - spacing).max(1.0), 32.0],
                                egui::TextEdit::singleline(value).char_limit(64),
                            )
                            .labelled_by(label);
                            if ui
                                .add_enabled(
                                    *value != *default,
                                    egui::Button::new("Reset").min_size(vec2(reset_width, 32.0)),
                                )
                                .clicked()
                            {
                                value.clone_from(default);
                            }
                        });
                    });
                }
                form.group("Fixed");
                for command in commands().filter(|command| !EDITABLE_COMMANDS.contains(command)) {
                    if let Some(binding) =
                        Availability::for_terminal_shortcuts().shortcut(command, &draft.shortcuts)
                    {
                        let name = if command == Command::SelectAll {
                            "Select Visible Terminal Text"
                        } else {
                            command.label()
                        };
                        let shortcut = form.ui.ctx().format_shortcut(&binding);
                        form.static_value(name, &shortcut);
                    }
                }
                form.static_value("Open Sidebar Context Menu", "Shift+F10");
            }
            Page::About => {
                form.group("Application");
                form.row(
                    "AxSSH",
                    "egui workspace for local terminals, SSH and SFTP",
                    |_, _, _| {},
                );
            }
        }
    }
    if !form.shown {
        form.ui.label("No matching settings.");
    }
}

struct Form<'a> {
    ui: &'a mut Ui,
    palette: &'a ThemePalette,
    query: &'a str,
    page: Page,
    shown: bool,
    group: &'static str,
    group_started: bool,
}

impl Form<'_> {
    fn group(&mut self, name: &'static str) {
        self.group = name;
        self.group_started = false;
    }

    fn row(&mut self, title: &str, description: &str, field: impl FnOnce(&mut Ui, f32, egui::Id)) {
        if !self.query.is_empty()
            && !self.query.split_whitespace().all(|word| {
                [title, description, self.page.title(), self.group]
                    .iter()
                    .any(|part| part.to_lowercase().contains(word))
            })
        {
            return;
        }
        let ui = &mut self.ui;
        if !self.group_started {
            let heading = if self.query.is_empty() {
                self.group.to_uppercase()
            } else {
                format!("{} · {}", self.page.title(), self.group)
            };
            ui.add_space(8.0);
            ui.label(bold(&heading, 11.0).color(color(&self.palette.muted)));
            ui.add_space(5.0);
            self.group_started = true;
        }
        self.shown = true;
        let width = ui.available_width();
        let stacked = width < 480.0;
        let (row, _) = ui.allocate_exact_size(
            vec2(width, if stacked { 89.0 } else { 56.0 }),
            egui::Sense::hover(),
        );
        let field_width = if stacked {
            width
        } else {
            (width * 0.44).min(280.0)
        };
        let field_corner = if stacked {
            row.min + vec2(0.0, 47.0)
        } else {
            egui::pos2(row.right() - field_width, row.center().y - 16.0)
        };
        let label_width = if stacked {
            width
        } else {
            width - field_width - 18.0
        };
        let mut labels = ui.new_child(
            egui::UiBuilder::new()
                .id_salt((title, "label"))
                .max_rect(Rect::from_min_size(
                    row.min + vec2(0.0, 10.0),
                    vec2(label_width, 36.0),
                ))
                .layout(Layout::top_down(Align::Min)),
        );
        labels.spacing_mut().item_spacing.y = 2.0;
        let label = labels.add(
            egui::Label::new(egui::RichText::new(title).size(14.0))
                .truncate()
                .selectable(false),
        );
        if !description.is_empty() {
            labels
                .add(
                    egui::Label::new(
                        egui::RichText::new(description)
                            .size(11.0)
                            .color(color(&self.palette.muted)),
                    )
                    .truncate()
                    .selectable(false),
                )
                .on_hover_text(description);
        }
        let mut control = ui.new_child(
            egui::UiBuilder::new()
                .id_salt((title, "field"))
                .max_rect(Rect::from_min_size(field_corner, vec2(field_width, 32.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        field(&mut control, field_width, label.id);
        ui.painter().hline(
            row.x_range(),
            row.bottom(),
            egui::Stroke::new(1.0, color(&self.palette.border)),
        );
    }

    fn toggle(&mut self, title: &str, description: &str, value: &mut bool) {
        self.row(title, description, |ui, _, label| {
            ui.checkbox(value, "").labelled_by(label);
        });
    }

    fn number<T: egui::emath::Numeric>(
        &mut self,
        title: &str,
        description: &str,
        value: &mut T,
        range: RangeInclusive<T>,
    ) {
        self.row(title, description, |ui, width, label| {
            number(ui, width, value, range).labelled_by(label);
        });
    }

    fn static_value(&mut self, title: &str, value: &str) {
        self.row(title, "", |ui, _, _| {
            ui.monospace(value);
        });
    }
}

fn combo<T: PartialEq, S: AsRef<str>>(
    ui: &mut Ui,
    width: f32,
    label: egui::Id,
    value: &mut T,
    options: impl IntoIterator<Item = (T, S)>,
) {
    let options = options.into_iter().collect::<Vec<_>>();
    let selected = options
        .iter()
        .find(|(option, _)| option == value)
        .map_or("", |(_, name)| name.as_ref())
        .to_owned();
    ui.spacing_mut().interact_size.y = 32.0;
    egui::ComboBox::from_id_salt("choice")
        .selected_text(selected)
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for (option, title) in options {
                if ui
                    .selectable_label(*value == option, title.as_ref())
                    .clicked()
                {
                    *value = option;
                }
            }
        })
        .response
        .labelled_by(label);
}

fn number<T: egui::emath::Numeric>(
    ui: &mut Ui,
    width: f32,
    value: &mut T,
    range: RangeInclusive<T>,
) -> Response {
    ui.add_sized(
        [width.max(1.0), 32.0],
        egui::DragValue::new(value).range(range),
    )
}
