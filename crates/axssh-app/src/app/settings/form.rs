use std::{borrow::Cow, ops::RangeInclusive};

use axssh_config::config::{
    self, CredentialStorage, SYSTEM_DEFAULT_SHELL, SftpTransferFilterSettings, ThemeMode,
    ThemePalette, ThemePaletteKind, UiLanguage, X11ServerProvider, system_icon_choices,
};
use eframe::egui::{self, Align, Layout, Rect, Response, Ui, vec2};

use super::super::menu::{Availability, Command, EDITABLE_COMMANDS, commands};
use super::super::shortcuts::editor;
use super::super::{controls, i18n::Localizer};
use super::about::{About, SupportAction};
use super::{PAGES, Page, SettingsView, Sidebar, bold, color};

pub(super) fn show(
    view: &mut SettingsView,
    ui: &mut Ui,
    palette: &ThemePalette,
    sidebar: &Sidebar,
    locale: &Localizer,
    about: &mut About,
) {
    let query = view.search.trim().to_lowercase();
    let mut form = Form {
        ui,
        palette,
        locale,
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
                form.group("settings-interface");
                form.row("settings-language", |ui, width, label| {
                    let options = std::iter::once(UiLanguage::SYSTEM)
                        .chain(UiLanguage::bundled())
                        .map(|option| {
                            let name = if option == UiLanguage::SYSTEM {
                                locale.text("settings-follow-system")
                            } else {
                                option.native_name().into()
                            };
                            (option, name)
                        });
                    combo(ui, width, label, &mut draft.ui_language, options);
                });
                form.group("settings-defaults");
                form.row("settings-local-shell", |ui, width, label| {
                    let mut options = draft.terminal.clone();
                    options.merge_known_shells(view.discovered_shells.iter().cloned());
                    let options = options.known_shells.into_iter().map(|shell| {
                        let name = if shell == SYSTEM_DEFAULT_SHELL {
                            locale.text("settings-system-default").into_owned()
                        } else {
                            shell.clone()
                        };
                        (shell, name)
                    });
                    combo(ui, width, label, &mut draft.terminal.local_shell, options);
                });
                form.row("settings-local-shell-icon", |ui, width, label| {
                    let selected = &mut draft.appearance.local_shell_icon_override;
                    let icon = selected
                        .as_deref()
                        .or_else(|| config::system_icon_id(crate::system_icons::local_platform()));
                    let slot =
                        Rect::from_min_size(ui.cursor().min + vec2(6.0, 7.0), vec2(18.0, 18.0));
                    let preview =
                        sidebar.paint_system_icon(ui.painter(), slot, icon, color(&palette.text));
                    let options = std::iter::once((None, locale.text("settings-automatic"))).chain(
                        system_icon_choices()
                            .iter()
                            .map(|icon| (Some(icon.id.to_owned()), icon.name.into())),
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
                });
                form.row("settings-password-storage", |ui, width, label| {
                    combo(
                        ui,
                        width,
                        label,
                        &mut draft.credential_storage,
                        [
                            (
                                CredentialStorage::SystemKeyring,
                                locale.text("settings-system-credential-store"),
                            ),
                            (
                                CredentialStorage::EncryptedVault,
                                locale.text("settings-encrypted-vault"),
                            ),
                        ],
                    );
                });
                form.row("settings-terminal-size", |ui, width, _| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let size = (width - 28.0) * 0.5;
                        number(
                            ui,
                            size,
                            &mut draft.terminal.default_columns,
                            config::MIN_TERMINAL_COLUMNS..=config::MAX_TERMINAL_COLUMNS,
                        )
                        .on_hover_text(locale.text("settings-terminal-columns"));
                        ui.label("×");
                        number(
                            ui,
                            size,
                            &mut draft.terminal.default_rows,
                            config::MIN_TERMINAL_ROWS..=config::MAX_TERMINAL_ROWS,
                        )
                        .on_hover_text(locale.text("settings-terminal-rows"));
                    });
                });
            }
            Page::Appearance => {
                form.group("settings-theme");
                form.row("settings-display-mode", |ui, width, label| {
                    combo(
                        ui,
                        width,
                        label,
                        &mut draft.appearance.theme.mode,
                        [
                            (ThemeMode::System, locale.text("settings-follow-system")),
                            (ThemeMode::Light, locale.text("settings-light")),
                            (ThemeMode::Dark, locale.text("settings-dark")),
                        ],
                    );
                });
                form.row("settings-color-palette", |ui, width, label| {
                    combo(
                        ui,
                        width,
                        label,
                        &mut draft.appearance.theme.palette,
                        [
                            (ThemePaletteKind::AxSsh, "AxSSH".into()),
                            (ThemePaletteKind::Solarized, "Solarized".into()),
                            (ThemePaletteKind::Arctic, "Arctic".into()),
                            (ThemePaletteKind::Tokyo, "Tokyo".into()),
                            (ThemePaletteKind::Ember, "Ember".into()),
                            (ThemePaletteKind::Forest, "Forest".into()),
                            (
                                ThemePaletteKind::Custom,
                                locale.text("settings-palette-custom"),
                            ),
                        ],
                    );
                });
                form.toggle(
                    "settings-tint-icons",
                    &mut draft.appearance.system_icons_follow_theme,
                );
            }
            Page::Terminal => {
                form.group("settings-text");
                form.number(
                    "settings-font-size",
                    &mut draft.appearance.terminal_font_size,
                    config::MIN_TERMINAL_FONT_SIZE..=config::MAX_TERMINAL_FONT_SIZE,
                );
                form.number(
                    "settings-line-height",
                    &mut draft.appearance.terminal_line_height_percent,
                    config::MIN_TERMINAL_LINE_HEIGHT..=config::MAX_TERMINAL_LINE_HEIGHT,
                );
                form.number(
                    "settings-text-brightness",
                    &mut draft.appearance.terminal_text_brightness_percent,
                    config::MIN_TERMINAL_TEXT_BRIGHTNESS_PERCENT
                        ..=config::MAX_TERMINAL_TEXT_BRIGHTNESS_PERCENT,
                );
                form.toggle(
                    "settings-bright-bold",
                    &mut draft.appearance.bright_bold_text,
                );
                form.row("settings-emoji-appearance", |ui, width, label| {
                    combo(
                        ui,
                        width,
                        label,
                        &mut draft.appearance.terminal_color_emoji,
                        [
                            (true, locale.text("settings-emoji-color")),
                            (false, locale.text("settings-emoji-monochrome")),
                        ],
                    );
                });
                form.toggle(
                    "settings-semantic-highlighting",
                    &mut draft.appearance.terminal_semantic_highlighting,
                );
                form.group("settings-behavior");
                form.toggle(
                    "settings-blinking-cursor",
                    &mut draft.appearance.terminal_cursor_blink,
                );
                form.number(
                    "settings-scrollback-lines",
                    &mut draft.terminal.scrollback_lines,
                    config::MIN_SCROLLBACK_LINES..=config::MAX_SCROLLBACK_LINES,
                );
                form.group("settings-terminal-mouse");
                form.toggle(
                    "settings-local-selection-priority",
                    &mut draft.appearance.terminal_mouse_local_selection_priority,
                );
                form.toggle(
                    "settings-right-click-copy-or-paste",
                    &mut draft.appearance.right_click_copy_or_paste,
                );
                form.toggle(
                    "settings-copy-selection-on-select",
                    &mut draft.appearance.copy_selection_on_select,
                );
                form.group("settings-terminal-refresh");
                let fps_range = config::MIN_TERMINAL_REFRESH_FPS..=config::MAX_TERMINAL_REFRESH_FPS;
                form.number(
                    "settings-foreground-refresh-rate",
                    &mut draft.appearance.focused_terminal_refresh_fps,
                    fps_range.clone(),
                );
                form.toggle(
                    "settings-limit-background-refresh",
                    &mut draft.appearance.limit_egui_background_terminal_refresh,
                );
                if draft.appearance.limit_egui_background_terminal_refresh {
                    form.number(
                        "settings-background-refresh-rate",
                        &mut draft.appearance.unfocused_terminal_refresh_fps,
                        fps_range,
                    );
                }
            }
            Page::X11 => {
                let settings = &mut draft.x11;
                let found = view.x11_discovery.found(settings);
                form.group("settings-x11-local-server");
                let mut provider =
                    axssh_transport::x_server::provider_for_current_platform(settings.provider);
                let previous = provider;
                form.row("settings-x11-provider", |ui, width, label| {
                    combo(
                        ui,
                        width,
                        label,
                        &mut provider,
                        super::x11::providers()
                            .map(|provider| (provider, provider_name(locale, provider))),
                    );
                });
                if provider != previous {
                    settings.provider = provider;
                }
                if cfg!(any(target_os = "macos", target_os = "windows")) {
                    form.row("settings-x11-locations", |ui, _, label| {
                        let value = if let Some(found) = found {
                            if found.locations.is_empty() {
                                locale.text("settings-x11-no-server").into_owned()
                            } else {
                                found.locations.join(" · ")
                            }
                        } else {
                            locale.text("settings-x11-detecting").into_owned()
                        };
                        ui.add(egui::Label::new(&value).truncate())
                            .labelled_by(label)
                            .on_hover_text(value);
                    });
                }
                if provider == X11ServerProvider::Custom {
                    form.path("settings-x11-custom-executable", &mut settings.app_path);
                }
                if matches!(
                    provider,
                    X11ServerProvider::Xming | X11ServerProvider::VcXsrv
                ) {
                    form.path(
                        "settings-x11-windows-executable",
                        &mut settings.windows_app_path,
                    );
                    form.path("settings-x11-xlaunch", &mut settings.xlaunch_config_path);
                    if provider == previous
                        && let Some(found) = found.filter(|found| !found.configurations.is_empty())
                    {
                        form.row("settings-x11-xlaunch-detected", |ui, width, label| {
                            combo(
                                ui,
                                width,
                                label,
                                &mut settings.xlaunch_config_path,
                                std::iter::once((
                                    String::new(),
                                    locale.text("settings-automatic").into_owned(),
                                ))
                                .chain(
                                    found
                                        .configurations
                                        .iter()
                                        .map(|path| (path.clone(), path.clone())),
                                ),
                            );
                        });
                    }
                }
                form.row("settings-x11-launch", |ui, _, label| {
                    ui.add_enabled(
                        provider != X11ServerProvider::System,
                        egui::Checkbox::new(&mut settings.launch_on_connect, ""),
                    )
                    .labelled_by(label);
                });
                form.group("settings-x11-compatibility");
                form.toggle("settings-x11-allow-no-auth", &mut settings.allow_no_auth);
            }
            Page::Sftp => {
                form.group("settings-transfers");
                form.number(
                    "settings-per-tab-transfers",
                    &mut draft.sftp_transfers.per_tab_transfers,
                    config::MIN_SFTP_PER_TAB_TRANSFERS..=config::MAX_SFTP_PER_TAB_TRANSFERS,
                );
                form.number(
                    "settings-global-uploads",
                    &mut draft.sftp_transfers.global_uploads,
                    config::MIN_SFTP_GLOBAL_UPLOADS..=config::MAX_SFTP_GLOBAL_UPLOADS,
                );
                form.number(
                    "settings-bandwidth-limit",
                    &mut draft.sftp_transfers.rate_limit_mib_per_second,
                    0..=config::MAX_SFTP_RATE_LIMIT_MIB_PER_SECOND,
                );
                form.sftp_transfer_filters(&mut draft.sftp_transfer_filters);
            }
            Page::Workspace => {
                form.group("settings-layout");
                form.number(
                    "settings-sidebar-width",
                    &mut draft.workspace.sidebar_width,
                    config::MIN_SIDEBAR_WIDTH..=config::MAX_SIDEBAR_WIDTH,
                );
                form.number(
                    "settings-tab-width",
                    &mut draft.workspace.tab_width,
                    config::MIN_TAB_WIDTH..=config::MAX_TAB_WIDTH,
                );
                form.row("settings-session-mask-character", |ui, width, label| {
                    ui.add_sized(
                        [width.min(90.0), 32.0],
                        controls::text_input(&mut draft.workspace.session_mask_character)
                            .char_limit(1),
                    )
                    .labelled_by(label);
                });
            }
            Page::Shortcuts => {
                form.group("settings-editable");
                let defaults = &mut config::ShortcutSettings::default();
                let reset = locale.text("settings-reset");
                for ((command, value), (_, default)) in
                    editor::editable_fields(&mut draft.shortcuts)
                        .into_iter()
                        .zip(editor::editable_fields(defaults))
                {
                    let name = shortcut_message(command);
                    form.row(name, |ui, width, label| {
                        ui.horizontal(|ui| {
                            let spacing = ui.spacing().item_spacing.x;
                            let reset_font = egui::TextStyle::Button.resolve(ui.style());
                            let reset_width = ui
                                .painter()
                                .layout_no_wrap(
                                    reset.to_string(),
                                    reset_font,
                                    ui.visuals().text_color(),
                                )
                                .size()
                                .x
                                + ui.spacing().button_padding.x * 2.0;
                            let reset_width = reset_width.max(60.0).min(width * 0.55);
                            ui.add_sized(
                                [(width - reset_width - spacing).max(1.0), 32.0],
                                controls::text_input(value).char_limit(64),
                            )
                            .labelled_by(label);
                            if ui
                                .add_enabled(
                                    *value != *default,
                                    egui::Button::new(reset.as_ref())
                                        .truncate()
                                        .min_size(vec2(reset_width, 32.0)),
                                )
                                .on_hover_text(reset.as_ref())
                                .clicked()
                            {
                                value.clone_from(default);
                            }
                        });
                    });
                }
                form.group("settings-fixed");
                for command in commands().filter(|command| !EDITABLE_COMMANDS.contains(command)) {
                    if let Some(binding) =
                        Availability::for_terminal_shortcuts().shortcut(command, &draft.shortcuts)
                    {
                        let name = shortcut_message(command);
                        let shortcut = form.ui.ctx().format_shortcut(&binding);
                        form.static_value(name, &shortcut);
                    }
                }
                form.static_value("shortcut-sidebar-menu", "Shift+F10");
            }
            Page::About => {
                if query.is_empty() {
                    about.header(form.ui, locale);
                }
                form.group("settings-application");
                form.static_value("settings-about-version", about.version);
                form.static_value("settings-about-revision", about.revision);
                form.static_value("settings-about-interface", "egui (eframe)");
                form.static_value("settings-about-ssh", "russh");
                form.static_value("settings-about-runtime", "Tokio");
                form.static_value("settings-about-license", "GPL-3.0-only");

                let feedback = about.feedback();
                form.group("settings-about-support");
                form.button(
                    "settings-about-issues",
                    "settings-about-report-bug",
                    !about.busy(),
                    |ctx| {
                        about.open(ctx, SupportAction::ReportBug);
                    },
                );
                form.button(
                    "settings-about-logs",
                    "settings-about-open-logs",
                    !about.busy(),
                    |ctx| {
                        about.open(ctx, SupportAction::OpenLogs);
                    },
                );
                form.button(
                    "settings-about-diagnostics",
                    "settings-about-copy-diagnostics",
                    !about.busy(),
                    |ctx| {
                        about.copy_diagnostics(ctx);
                    },
                );
                if form.group_started
                    && let Some(message) = feedback
                {
                    form.ui.label(locale.text(message));
                }
            }
        }
    }
    if !form.shown {
        form.ui.label(locale.text("settings-no-results"));
    }
}

struct Form<'a> {
    ui: &'a mut Ui,
    palette: &'a ThemePalette,
    locale: &'a Localizer,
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

    fn row(&mut self, id: &str, field: impl FnOnce(&mut Ui, f32, egui::Id)) {
        self.row_with_field_height(id, 32.0, field);
    }

    fn row_with_field_height(
        &mut self,
        id: &str,
        field_height: f32,
        field: impl FnOnce(&mut Ui, f32, egui::Id),
    ) {
        let title = self.locale.text(id);
        let description = self.locale.description(id);
        let page = self.locale.text(self.page.message());
        let group = self.locale.text(self.group);
        if !self.query.is_empty() {
            let terms = [
                title.as_ref(),
                description.as_ref(),
                page.as_ref(),
                group.as_ref(),
                self.locale.english(id, None).as_ref(),
                self.locale.english(id, Some("description")).as_ref(),
                self.locale.english(self.page.message(), None).as_ref(),
                self.locale.english(self.group, None).as_ref(),
            ]
            .map(str::to_lowercase);
            if !self
                .query
                .split_whitespace()
                .all(|word| terms.iter().any(|term| term.contains(word)))
            {
                return;
            }
        }
        let ui = &mut self.ui;
        if !self.group_started {
            let heading = if self.query.is_empty() {
                group.to_uppercase()
            } else {
                format!("{page} · {group}")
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
            vec2(width, field_height + if stacked { 57.0 } else { 24.0 }),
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
            egui::pos2(
                row.right() - field_width,
                row.center().y - field_height / 2.0,
            )
        };
        let label_width = if stacked {
            width
        } else {
            width - field_width - 18.0
        };
        let mut labels = ui.new_child(
            egui::UiBuilder::new()
                .id_salt((id, "label"))
                .max_rect(Rect::from_min_size(
                    row.min + vec2(0.0, 10.0),
                    vec2(label_width, 36.0),
                ))
                .layout(Layout::top_down(Align::Min)),
        );
        labels.spacing_mut().item_spacing.y = 2.0;
        let label = labels
            .add(
                egui::Label::new(egui::RichText::new(title.as_ref()).size(14.0))
                    .truncate()
                    .selectable(false),
            )
            .on_hover_text(title);
        if !description.is_empty() {
            labels
                .add(
                    egui::Label::new(
                        egui::RichText::new(description.as_ref())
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
                .id_salt((id, "field"))
                .max_rect(Rect::from_min_size(
                    field_corner,
                    vec2(field_width, field_height),
                ))
                .layout(Layout::left_to_right(Align::Center)),
        );
        field(&mut control, field_width, label.id);
        ui.painter().hline(
            row.x_range(),
            row.bottom(),
            egui::Stroke::new(1.0, color(&self.palette.border)),
        );
    }

    fn toggle(&mut self, id: &str, value: &mut bool) {
        self.row(id, |ui, _, label| {
            ui.checkbox(value, "").labelled_by(label);
        });
    }

    fn sftp_transfer_filters(&mut self, filters: &mut SftpTransferFilterSettings) {
        self.group("settings-sftp-transfer-filters");
        self.toggle("settings-sftp-filter-system-files", &mut filters.enabled);
        self.row("settings-sftp-filter-platform-defaults", |ui, _, label| {
            ui.add_enabled(
                filters.enabled,
                egui::Checkbox::new(&mut filters.use_platform_defaults, ""),
            )
            .labelled_by(label);
        });
        self.row_with_field_height(
            "settings-sftp-filter-default-patterns",
            96.0,
            |ui, _, label| {
                let defaults = SftpTransferFilterSettings::platform_default_patterns_text();
                filter_patterns(ui, label, &mut defaults.as_str(), true);
            },
        );
        self.row_with_field_height(
            "settings-sftp-filter-custom-patterns",
            96.0,
            |ui, _, label| {
                let mut text = filters.custom_patterns.join("\n");
                if filter_patterns(ui, label, &mut text, filters.enabled) {
                    filters.custom_patterns = if text.is_empty() {
                        Vec::new()
                    } else {
                        text.split('\n').map(str::to_owned).collect()
                    };
                }
            },
        );
        self.button(
            "settings-sftp-filter-reset",
            "settings-sftp-filter-restore",
            *filters != SftpTransferFilterSettings::default(),
            |_| *filters = SftpTransferFilterSettings::reset_to_platform_defaults(),
        );
    }

    fn path(&mut self, id: &str, value: &mut String) {
        self.row(id, |ui, width, label| {
            ui.add_sized([width, 32.0], controls::text_input(value).char_limit(1024))
                .labelled_by(label);
        });
    }

    fn number<T: egui::emath::Numeric>(
        &mut self,
        id: &str,
        value: &mut T,
        range: RangeInclusive<T>,
    ) {
        self.row(id, |ui, width, label| {
            number(ui, width, value, range).labelled_by(label);
        });
    }

    fn static_value(&mut self, id: &str, value: &str) {
        self.row(id, |ui, _, _| {
            ui.monospace(value);
        });
    }

    fn button(
        &mut self,
        id: &str,
        message: &str,
        enabled: bool,
        action: impl FnOnce(&egui::Context),
    ) {
        let title = self.locale.text(message);
        self.row(id, |ui, width, _| {
            if ui
                .add_enabled(
                    enabled,
                    egui::Button::new(title.as_ref())
                        .truncate()
                        .min_size(vec2(width, 32.0)),
                )
                .on_hover_text(title)
                .clicked()
            {
                action(ui.ctx());
            }
        });
    }
}

fn filter_patterns(
    ui: &mut Ui,
    label: egui::Id,
    text: &mut dyn egui::TextBuffer,
    enabled: bool,
) -> bool {
    // Match the input limit used by the configuration normalizer.
    const MAX_CHARS: usize = 16 * 1024;
    let height = ui.available_height();
    ui.vertical(|ui| {
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_enabled(
                    enabled,
                    egui::TextEdit::multiline(text)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .char_limit(MAX_CHARS),
                )
                .labelled_by(label)
                .changed()
            })
            .inner
    })
    .inner
}

fn provider_name(locale: &Localizer, provider: X11ServerProvider) -> Cow<'_, str> {
    match provider {
        X11ServerProvider::Auto => locale.text("settings-automatic"),
        X11ServerProvider::System => locale.text("settings-x11-system-display"),
        X11ServerProvider::Custom => locale.text("settings-x11-custom"),
        X11ServerProvider::XQuartz => "XQuartz".into(),
        X11ServerProvider::MacXServer => "MacXServer".into(),
        X11ServerProvider::VcXsrv => "VcXsrv".into(),
        X11ServerProvider::Xming => "Xming".into(),
    }
}

fn shortcut_message(command: Command) -> &'static str {
    match command {
        Command::Copy => "shortcut-copy-terminal",
        Command::Paste => "shortcut-paste-terminal",
        Command::SelectAll => "shortcut-select-terminal",
        Command::Settings => "shortcut-settings",
        _ => command.message(),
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
