use super::super::terminal_presentation::TerminalPresentationPolicy;
use slint::Color;

use super::*;

pub(in crate::app) fn apply_settings_to_component(ui: &AppWindow, settings: &AppSettings) {
    ui.set_local_shell_platform(
        settings
            .appearance
            .local_shell_icon_override
            .as_deref()
            .and_then(ax_ssh::config::system_icon_id)
            .unwrap_or_else(local_system_platform)
            .into(),
    );
    ui.set_local_shell_automatic_platform(local_system_platform().into());
    ui.set_local_shell_icon_override(
        settings
            .appearance
            .local_shell_icon_override
            .clone()
            .unwrap_or_default()
            .into(),
    );
    ui.set_ui_language(settings.ui_language.as_setting().into());
    ui.set_ui_language_index(settings.ui_language.selector_index());
    apply_theme_to_component(ui, settings);
    ui.set_application_font_family(settings.appearance.application_font_family.clone().into());
    ui.set_application_font_index(font_option_index(
        &ui.get_application_font_options(),
        &settings.appearance.application_font_family,
    ));
    ui.set_renderer_preference(settings.appearance.renderer_preference.as_setting().into());
    ui.set_terminal_drawing_preference(
        settings
            .appearance
            .terminal_drawing_preference
            .as_setting()
            .into(),
    );
    ui.set_software_presentation_mode(
        settings
            .appearance
            .software_presentation
            .as_setting()
            .into(),
    );
    ui.set_terminal_font_family(settings.appearance.terminal_font_family.clone().into());
    ui.set_terminal_font_index(font_option_index(
        &ui.get_terminal_font_options(),
        &settings.appearance.terminal_font_family,
    ));
    ui.set_terminal_font_size(i32::from(settings.appearance.terminal_font_size));
    ui.set_terminal_line_height_percent(i32::from(
        settings.appearance.terminal_line_height_percent,
    ));
    ui.set_terminal_software_block_rows(i32::from(
        settings.appearance.terminal_software_block_rows,
    ));
    ui.set_terminal_text_brightness(
        f32::from(settings.appearance.terminal_text_brightness_percent) / 100.0,
    );
    ui.set_bright_bold_text(settings.appearance.bright_bold_text);
    ui.set_terminal_semantic_highlighting(settings.appearance.terminal_semantic_highlighting);
    ui.set_terminal_compact_rendering(settings.appearance.terminal_compact_rendering);
    ui.set_terminal_row_render_cache(settings.appearance.terminal_row_render_cache);
    ui.set_terminal_cursor_blink(settings.appearance.terminal_cursor_blink);
    ui.set_focused_terminal_refresh_fps(i32::from(
        settings.appearance.focused_terminal_refresh_fps,
    ));
    ui.set_unfocused_terminal_refresh_fps(i32::from(
        settings.appearance.unfocused_terminal_refresh_fps,
    ));
    ui.set_terminal_semantic_link_color(
        settings
            .appearance
            .terminal_semantic_colors
            .link
            .clone()
            .into(),
    );
    ui.set_terminal_semantic_success_color(
        settings
            .appearance
            .terminal_semantic_colors
            .success
            .clone()
            .into(),
    );
    ui.set_terminal_semantic_info_color(
        settings
            .appearance
            .terminal_semantic_colors
            .info
            .clone()
            .into(),
    );
    ui.set_terminal_semantic_warning_color(
        settings
            .appearance
            .terminal_semantic_colors
            .warning
            .clone()
            .into(),
    );
    ui.set_terminal_semantic_error_color(
        settings
            .appearance
            .terminal_semantic_colors
            .error
            .clone()
            .into(),
    );
    ui.set_right_click_copy_or_paste(settings.appearance.right_click_copy_or_paste);
    ui.set_copy_selection_on_select(settings.appearance.copy_selection_on_select);
    ui.set_terminal_mouse_local_selection_priority(
        settings.appearance.terminal_mouse_local_selection_priority,
    );
    ui.set_option_as_meta(settings.terminal.option_as_meta);
    ui.set_alternate_scroll_to_home(settings.terminal.alternate_scroll_to_home);
    ui.set_osc52_clipboard(settings.terminal.osc52_clipboard);
    ui.set_osc_notifications(settings.terminal.osc_notifications);
    ui.set_audio_rate_index(
        super::super::terminal_media::AUDIO_RATES
            .iter()
            .position(|rate| *rate == settings.audio.format().sample_rate)
            .unwrap_or(6) as i32,
    );
    ui.set_audio_channels_index(
        super::super::terminal_media::AUDIO_CHANNELS
            .iter()
            .position(|channels| *channels == settings.audio.format().channels)
            .unwrap_or(1) as i32,
    );
    ui.set_whisper_executable(settings.audio.whisper_executable.clone().into());
    ui.set_whisper_model(settings.audio.whisper_model.clone().into());
    ui.set_x11_server_provider(
        ax_ssh::x_server::provider_for_current_platform(settings.x11.provider)
            .as_setting()
            .into(),
    );
    ui.set_x11_server_provider_index(ax_ssh::x_server::provider_index(settings.x11.provider));
    ui.set_x11_server_app_path(settings.x11.app_path.clone().into());
    ui.set_x11_windows_app_path(settings.x11.windows_app_path.clone().into());
    ui.set_x11_config_path(settings.x11.xlaunch_config_path.clone().into());
    ui.set_x11_launch_on_connect(settings.x11.launch_on_connect);
    ui.set_x11_allow_no_auth(settings.x11.allow_no_auth);
    ui.set_scrollback_lines(settings.terminal.scrollback_lines as i32);
    ui.set_default_terminal_columns(i32::from(settings.terminal.default_columns));
    ui.set_default_terminal_rows(i32::from(settings.terminal.default_rows));
    ui.set_local_shell(settings.terminal.local_shell.clone().into());
    let local_shell_index = settings
        .terminal
        .known_shells
        .iter()
        .position(|shell| shell.eq_ignore_ascii_case(&settings.terminal.local_shell))
        .unwrap_or(0);
    ui.set_local_shell_index(local_shell_index.min(i32::MAX as usize) as i32);
    ui.set_credential_storage(settings.credential_storage.as_setting().into());
    ui.set_sftp_filter_enabled(settings.sftp_transfer_filters.enabled);
    ui.set_sftp_filter_use_platform_defaults(settings.sftp_transfer_filters.use_platform_defaults);
    ui.set_sftp_filter_custom_patterns(
        settings
            .sftp_transfer_filters
            .custom_patterns
            .join("\n")
            .into(),
    );
    ui.set_sftp_filter_platform_defaults(
        ax_ssh::config::SftpTransferFilterSettings::platform_default_patterns_text().into(),
    );
    ui.set_sftp_per_tab_transfers(i32::from(settings.sftp_transfers.per_tab_transfers));
    ui.set_sftp_global_uploads(i32::from(settings.sftp_transfers.global_uploads));
    ui.set_sftp_rate_limit_mib_per_second(settings.sftp_transfers.rate_limit_mib_per_second as i32);
    ui.set_sftp_local_open_max_file_mib(settings.sftp_transfers.local_open_max_file_mib as i32);
    ui.set_sftp_remote_edit_max_file_mib(settings.sftp_transfers.remote_edit_max_file_mib as i32);
    ui.set_sftp_link_open_directory(settings.sftp_link_open.directory().into());
    ui.set_sftp_link_open_retention_days(settings.sftp_link_open.retention_days().into());
    ui.set_sidebar_width(i32::from(settings.workspace.sidebar_width));
    ui.set_tab_width(i32::from(settings.workspace.tab_width));
    ui.set_session_mask_character(settings.workspace.session_mask_character.clone().into());
    ui.set_collapsed_group_label_chars(i32::from(settings.workspace.collapsed_group_label_chars));
    ui.set_open_settings_shortcut(settings.shortcuts.open_settings.clone().into());
    ui.set_new_session_shortcut(settings.shortcuts.new_session.clone().into());
    ui.set_import_sessions_shortcut(settings.shortcuts.import_sessions.clone().into());
    ui.set_export_selected_shortcut(settings.shortcuts.export_selected.clone().into());
    ui.set_toggle_sidebar_shortcut(settings.shortcuts.toggle_sidebar.clone().into());
    ui.set_copy_selection_shortcut(settings.shortcuts.copy_selection.clone().into());
    ui.set_paste_shortcut(settings.shortcuts.paste.clone().into());
    let select_all_shortcut = terminal_select_all_shortcut_for_platform(cfg!(target_os = "macos"));
    ui.set_select_all_shortcut(select_all_shortcut.into());
    let (previous, next) = if cfg!(target_os = "macos") {
        ("Cmd+Shift+[", "Cmd+Shift+]")
    } else {
        ("Ctrl+Shift+[", "Ctrl+Shift+]")
    };
    ui.set_previous_tab_menu_shortcut(menu_shortcut_keys("previous-tab", previous));
    ui.set_next_tab_menu_shortcut(menu_shortcut_keys("next-tab", next));
    ui.set_open_sftp_shortcut(settings.shortcuts.open_sftp.clone().into());
    ui.set_open_settings_menu_shortcut(menu_shortcut_keys(
        "open-settings",
        &settings.shortcuts.open_settings,
    ));
    ui.set_new_session_menu_shortcut(menu_shortcut_keys(
        "new-session",
        &settings.shortcuts.new_session,
    ));
    ui.set_import_sessions_menu_shortcut(menu_shortcut_keys(
        "import-sessions",
        &settings.shortcuts.import_sessions,
    ));
    ui.set_export_selected_menu_shortcut(menu_shortcut_keys(
        "export-selected",
        &settings.shortcuts.export_selected,
    ));
    ui.set_toggle_sidebar_menu_shortcut(menu_shortcut_keys(
        "toggle-sidebar",
        &settings.shortcuts.toggle_sidebar,
    ));
    ui.set_copy_selection_menu_shortcut(menu_shortcut_keys(
        "copy-terminal",
        &settings.shortcuts.copy_selection,
    ));
    ui.set_paste_menu_shortcut(menu_shortcut_keys(
        "paste-terminal",
        &settings.shortcuts.paste,
    ));
    ui.set_select_all_menu_shortcut(menu_shortcut_keys(
        "select-all-terminal",
        select_all_shortcut,
    ));
    ui.set_open_sftp_menu_shortcut(menu_shortcut_keys(
        "open-sftp",
        &settings.shortcuts.open_sftp,
    ));
    let forwarding = &settings.shortcuts.open_forwarding_manager;
    ui.set_open_forwarding_manager_shortcut(forwarding.as_str().into());
    ui.set_forwarding_manager_menu_shortcut(if forwarding.is_empty() {
        slint::Keys::default()
    } else {
        menu_shortcut_keys("forwarding-manager", forwarding)
    });
    let defaults = ShortcutSettings::default();
    ui.set_default_open_settings_shortcut(defaults.open_settings.into());
    ui.set_default_new_session_shortcut(defaults.new_session.into());
    ui.set_default_import_sessions_shortcut(defaults.import_sessions.into());
    ui.set_default_export_selected_shortcut(defaults.export_selected.into());
    ui.set_default_toggle_sidebar_shortcut(defaults.toggle_sidebar.into());
    ui.set_default_copy_selection_shortcut(defaults.copy_selection.into());
    ui.set_default_paste_shortcut(defaults.paste.into());
    ui.set_default_open_sftp_shortcut(defaults.open_sftp.into());
    ui.set_default_open_forwarding_manager_shortcut(defaults.open_forwarding_manager.into());
    ui.set_terminal_appearance_revision(ui.get_terminal_appearance_revision().wrapping_add(1));
    #[cfg(target_os = "macos")]
    schedule_macos_application_menu_configuration(ui);
}

pub(in crate::app) fn apply_terminal_presentation_policy(
    router: &WindowRouter,
    settings: &AppSettings,
) {
    router.set_terminal_presentation_policy(TerminalPresentationPolicy::new(
        settings.appearance.focused_terminal_refresh_fps,
        settings.appearance.unfocused_terminal_refresh_fps,
    ));
}

pub(in crate::app) fn select_ui_language(language: UiLanguage) -> Result<()> {
    let locale = language.resolved_locale(sys_locale::get_locale().as_deref());
    slint::select_bundled_translation(locale)
        .with_context(|| format!("failed to select bundled UI locale {locale}"))
}

pub(in crate::app) fn apply_ui_language_to_open_windows(
    ui: &AppWindow,
    language: UiLanguage,
) -> Result<()> {
    select_ui_language(language)?;
    ui.set_ui_language(language.as_setting().into());
    ui.set_ui_language_index(language.selector_index());
    if let Some(router) = global_window_router() {
        for detached_ui in router.detached_uis() {
            if let Some(detached_ui) = detached_ui.upgrade() {
                detached_ui.set_ui_language(language.as_setting().into());
                detached_ui.set_ui_language_index(language.selector_index());
            }
        }
    }
    #[cfg(target_os = "macos")]
    schedule_macos_application_menu_configuration(ui);
    Ok(())
}

pub(in crate::app) fn apply_settings_to_open_windows(ui: &AppWindow, settings: &AppSettings) {
    apply_settings_to_component(ui, settings);
    #[cfg(target_os = "macos")]
    software_presentation::set_rows(
        ui,
        MAIN_WINDOW_ID,
        settings.appearance.terminal_software_block_rows,
    );
    let Some(router) = global_window_router() else {
        return;
    };
    for (_window_id, detached_ui) in router.detached_window_entries() {
        let Some(detached_ui) = detached_ui.upgrade() else {
            continue;
        };
        apply_settings_to_component(&detached_ui, settings);
        #[cfg(target_os = "macos")]
        software_presentation::set_rows(
            &detached_ui,
            _window_id,
            settings.appearance.terminal_software_block_rows,
        );
        #[cfg(target_os = "macos")]
        if let Err(error) = macos_window::update_detached_titlebar_style(
            detached_ui.window(),
            &detached_titlebar_style(&detached_ui),
        ) {
            warn!(%error, "failed to update detached macOS title-bar style");
        }
        #[cfg(target_os = "macos")]
        if let Err(error) = update_macos_detached_system_icon(&detached_ui) {
            warn!(%error, "failed to update detached macOS system icon theme");
        }
    }
}

pub(in crate::app) fn set_font_registry_generation(ui: &AppWindow, generation: i32) {
    ui.set_font_registry_generation(generation);
    let Some(router) = global_window_router() else {
        return;
    };
    for detached_ui in router.detached_uis() {
        if let Some(detached_ui) = detached_ui.upgrade() {
            detached_ui.set_font_registry_generation(generation);
        }
    }
}

pub(super) fn menu_shortcut_keys(action: &'static str, setting: &str) -> slint::Keys {
    match menu_shortcut_from_setting(setting) {
        Ok(shortcut) => shortcut.keys,
        Err(error) => {
            warn!(action, %error, "cannot bind configured native menu shortcut");
            slint::Keys::default()
        }
    }
}

pub(super) fn apply_theme_to_component(ui: &AppWindow, settings: &AppSettings) {
    let light = settings.appearance.theme.light_palette();
    let dark = settings.appearance.theme.dark_palette();
    let theme = ui.global::<Theme>();
    theme.set_system_icons_follow_theme(settings.appearance.system_icons_follow_theme);
    theme.set_application_font_family(settings.appearance.application_font_family.clone().into());
    theme.set_mode(settings.appearance.theme.mode.as_setting().into());
    theme.set_palette(settings.appearance.theme.palette.as_setting().into());
    set_theme_palette(&theme, &light, true);
    set_theme_palette(&theme, &dark, false);

    ui.set_theme_mode(settings.appearance.theme.mode.as_setting().into());
    ui.set_theme_palette(settings.appearance.theme.palette.as_setting().into());
    set_ui_theme_palette(ui, &settings.appearance.theme.custom_light, true);
    set_ui_theme_palette(ui, &settings.appearance.theme.custom_dark, false);
}

pub(super) fn set_theme_palette(theme: &Theme, palette: &ThemePalette, light: bool) {
    if light {
        theme.set_light_background(theme_color(&palette.background));
        theme.set_light_panel(theme_color(&palette.panel));
        theme.set_light_panel_alt(theme_color(&palette.panel_alt));
        theme.set_light_border(theme_color(&palette.border));
        theme.set_light_text(theme_color(&palette.text));
        theme.set_light_muted(theme_color(&palette.muted));
        theme.set_light_accent(theme_color(&palette.accent));
        theme.set_light_success(theme_color(&palette.success));
        theme.set_light_danger(theme_color(&palette.danger));
        theme.set_light_overlay(theme_color(&palette.overlay));
        theme.set_light_terminal_foreground(theme_color(&palette.terminal_foreground));
        theme.set_light_terminal_background(theme_color(&palette.terminal_background));
        theme.set_light_terminal_selection(theme_color(&palette.terminal_selection));
    } else {
        theme.set_dark_background(theme_color(&palette.background));
        theme.set_dark_panel(theme_color(&palette.panel));
        theme.set_dark_panel_alt(theme_color(&palette.panel_alt));
        theme.set_dark_border(theme_color(&palette.border));
        theme.set_dark_text(theme_color(&palette.text));
        theme.set_dark_muted(theme_color(&palette.muted));
        theme.set_dark_accent(theme_color(&palette.accent));
        theme.set_dark_success(theme_color(&palette.success));
        theme.set_dark_danger(theme_color(&palette.danger));
        theme.set_dark_overlay(theme_color(&palette.overlay));
        theme.set_dark_terminal_foreground(theme_color(&palette.terminal_foreground));
        theme.set_dark_terminal_background(theme_color(&palette.terminal_background));
        theme.set_dark_terminal_selection(theme_color(&palette.terminal_selection));
    }
}

pub(super) fn set_ui_theme_palette(ui: &AppWindow, palette: &ThemePalette, light: bool) {
    if light {
        ui.set_theme_light_background(palette.background.clone().into());
        ui.set_theme_light_panel(palette.panel.clone().into());
        ui.set_theme_light_panel_alt(palette.panel_alt.clone().into());
        ui.set_theme_light_border(palette.border.clone().into());
        ui.set_theme_light_text(palette.text.clone().into());
        ui.set_theme_light_muted(palette.muted.clone().into());
        ui.set_theme_light_accent(palette.accent.clone().into());
        ui.set_theme_light_success(palette.success.clone().into());
        ui.set_theme_light_danger(palette.danger.clone().into());
        ui.set_theme_light_overlay(palette.overlay.clone().into());
        ui.set_theme_light_terminal_foreground(palette.terminal_foreground.clone().into());
        ui.set_theme_light_terminal_background(palette.terminal_background.clone().into());
        ui.set_theme_light_terminal_selection(palette.terminal_selection.clone().into());
    } else {
        ui.set_theme_dark_background(palette.background.clone().into());
        ui.set_theme_dark_panel(palette.panel.clone().into());
        ui.set_theme_dark_panel_alt(palette.panel_alt.clone().into());
        ui.set_theme_dark_border(palette.border.clone().into());
        ui.set_theme_dark_text(palette.text.clone().into());
        ui.set_theme_dark_muted(palette.muted.clone().into());
        ui.set_theme_dark_accent(palette.accent.clone().into());
        ui.set_theme_dark_success(palette.success.clone().into());
        ui.set_theme_dark_danger(palette.danger.clone().into());
        ui.set_theme_dark_overlay(palette.overlay.clone().into());
        ui.set_theme_dark_terminal_foreground(palette.terminal_foreground.clone().into());
        ui.set_theme_dark_terminal_background(palette.terminal_background.clone().into());
        ui.set_theme_dark_terminal_selection(palette.terminal_selection.clone().into());
    }
}

pub(in crate::app) fn empty_terminal_snapshot() -> TerminalSnapshot {
    TerminalSnapshot {
        fixed_columns: None,
        lines: vec![Arc::new(Default::default())],
        dirty_rows: vec![0],
        full_refresh: true,
        max_columns: 0,
        cursor_row: 0,
        cursor_column: 0,
        cursor_cells: 1,
        cursor_visible: false,
        cursor_shape: ax_ssh::terminal::TerminalCursorShape::Block,
        cursor_blinking: false,
        foreground_color: ax_ssh::terminal::TerminalColor::Default,
        background_color: ax_ssh::terminal::TerminalColor::Default,
        cursor_color: ax_ssh::terminal::TerminalColor::Default,
        cursor_text: " ".to_owned(),
        display_offset: 0,
        viewport_mode: ax_ssh::terminal::TerminalViewportMode::Follow,
        pointer_shape: ax_ssh::terminal::TerminalPointerShape::Text,
        mouse_reporting: Default::default(),
        mouse_button_reporting_active: false,
        mouse_wheel_reporting_active: false,
        bell_revision: 0,
    }
}

pub(in crate::app) fn terminal_render_line(line: RenderedTerminalLine) -> TerminalRenderLine {
    let backgrounds = line
        .backgrounds
        .into_iter()
        .map(|run| TerminalBackgroundRun {
            column: run.column.min(i32::MAX as usize) as i32,
            cells: run.cells.min(i32::MAX as usize) as i32,
            background: to_slint_color(run.background),
        })
        .collect::<Vec<_>>();
    let decorations = line
        .decorations
        .into_iter()
        .map(|run| TerminalDecorationRun {
            column: run.column.min(i32::MAX as usize) as i32,
            cells: run.cells.min(i32::MAX as usize) as i32,
            foreground: to_slint_color(run.foreground),
            underline_style: terminal_underline_style(run.underline_style),
            strikethrough: run.strikethrough,
            blink: terminal_blink(run.blink),
        })
        .collect::<Vec<_>>();
    let shaped_source = line.shaped_runs;
    let mut shaped_index = 0;
    let runs = line
        .runs
        .into_iter()
        .map(|run| {
            let column = run.column;
            let end = column.saturating_add(run.cells);
            while shaped_index < shaped_source.len()
                && shaped_source[shaped_index]
                    .column
                    .saturating_add(shaped_source[shaped_index].cells)
                    <= column
            {
                shaped_index += 1;
            }
            let mut rendered = terminal_render_run(run);
            rendered.shape_overlay = shaped_source.get(shaped_index).is_some_and(|shaped| {
                column >= shaped.column && end <= shaped.column.saturating_add(shaped.cells)
            });
            rendered
        })
        .collect::<Vec<_>>();
    let shaped_runs = shaped_source
        .into_iter()
        .map(|run| TerminalShapedText {
            text: slint::StyledText::from_markdown(&run.markup)
                .unwrap_or_else(|_| slint::StyledText::from_plain_text(&run.text)),
            plain_text: run.text.into(),
            column: run.column.min(i32::MAX as usize) as i32,
            cells: run.cells.min(i32::MAX as usize) as i32,
            foreground: to_slint_color(run.foreground),
            bold: run.bold,
            italic: run.italic,
            blink: terminal_blink(run.blink),
            font_role: terminal_font_role(run.font_role),
        })
        .collect::<Vec<_>>();
    let visual_to_logical = line
        .visual_to_logical
        .into_iter()
        .map(|column| column.min(i32::MAX as usize) as i32)
        .collect::<Vec<_>>();
    let logical_to_visual = line
        .logical_to_visual
        .into_iter()
        .map(|column| column as i32)
        .collect::<Vec<_>>();
    let mut images = Vec::new();
    let mut foreground_images = Vec::new();
    for span in line.images {
        let destination = if span.above_text {
            &mut foreground_images
        } else {
            &mut images
        };
        destination.push(super::terminal::terminal_image_span(span));
    }
    TerminalRenderLine {
        images: ModelRc::new(VecModel::from(images)),
        foreground_images: ModelRc::new(VecModel::from(foreground_images)),
        failed_prompt: line.failed_prompt,
        line_size: match line.size {
            ax_ssh::terminal::TerminalLineSize::Normal => 0,
            ax_ssh::terminal::TerminalLineSize::DoubleWidth => 1,
            ax_ssh::terminal::TerminalLineSize::DoubleHeightTop => 2,
            ax_ssh::terminal::TerminalLineSize::DoubleHeightBottom => 3,
        },
        blinking: runs.iter().any(|run| run.blink != 0),
        source_revision_low: line.source_revision as u32 as i32,
        source_revision_high: (line.source_revision >> 32) as u32 as i32,
        render_cache_key_low: line.render_cache_key as u32 as i32,
        render_cache_key_high: (line.render_cache_key >> 32) as u32 as i32,
        visual_to_logical: ModelRc::new(VecModel::from(visual_to_logical)),
        logical_to_visual: ModelRc::new(VecModel::from(logical_to_visual)),
        visual_rtl: ModelRc::new(VecModel::from(line.visual_rtl)),
        backgrounds: ModelRc::new(VecModel::from(backgrounds)),
        decorations: ModelRc::new(VecModel::from(decorations)),
        runs: ModelRc::new(VecModel::from(runs)),
        shaped_runs: ModelRc::new(VecModel::from(shaped_runs)),
    }
}

fn terminal_underline_style(style: ax_ssh::terminal::TerminalUnderlineStyle) -> i32 {
    match style {
        ax_ssh::terminal::TerminalUnderlineStyle::None => 0,
        ax_ssh::terminal::TerminalUnderlineStyle::Single => 1,
        ax_ssh::terminal::TerminalUnderlineStyle::Double => 2,
        ax_ssh::terminal::TerminalUnderlineStyle::Curly => 3,
        ax_ssh::terminal::TerminalUnderlineStyle::Dotted => 4,
        ax_ssh::terminal::TerminalUnderlineStyle::Dashed => 5,
    }
}

fn terminal_blink(blink: ax_ssh::terminal::TerminalBlink) -> i32 {
    match blink {
        ax_ssh::terminal::TerminalBlink::None => 0,
        ax_ssh::terminal::TerminalBlink::Slow => 1,
        ax_ssh::terminal::TerminalBlink::Rapid => 2,
    }
}

pub(in crate::app) fn terminal_render_run(run: RenderedTerminalRun) -> TerminalRenderRun {
    let (icon_ink_left, icon_ink_right, icon_uses_fallback) =
        if run.text_size == 0 && run.cells == 1 && run.geometry.is_empty() {
            super::super::terminal_render::nerd_icon_ink(&run.text, run.bold).unwrap_or_default()
        } else {
            (0.0, 0.0, false)
        };
    let denominator = (run.text_size >> 4) & 15;
    let scale = if denominator == 0 {
        1.0
    } else {
        f32::from(run.text_size & 15) / f32::from(denominator)
    };
    let alignment = |bits| match bits {
        1 => 1.0,
        2 => 0.5,
        _ => 0.0,
    };
    TerminalRenderRun {
        text_scale: scale,
        text_offset_x: (1.0 - scale) * alignment((run.text_size >> 10) & 3),
        text_offset_y: (1.0 - scale) * alignment((run.text_size >> 8) & 3),
        sized_text: run.text_size != 0,
        text: run.text.into(),
        hyperlink: run.hyperlink.unwrap_or_default().into(),
        column: run.column.min(i32::MAX as usize) as i32,
        cells: run.cells.min(i32::MAX as usize) as i32,
        foreground: to_slint_color(run.foreground),
        bold: run.bold,
        italic: run.italic,
        blink: terminal_blink(run.blink),
        font_role: terminal_font_role(run.font_role),
        fixed_spacing: run.fixed_spacing,
        fill_path: run.geometry.fill.into(),
        light_path: run.geometry.light.into(),
        heavy_path: run.geometry.heavy.into(),
        symbol_path: run.geometry.symbol.into(),
        symbol_stroke: run.geometry.symbol_stroke,
        symbol_braille: run.geometry.symbol_braille,
        icon_ink_left,
        icon_ink_right,
        icon_uses_fallback,
        glyph_opacity: run.geometry.opacity,
        shape_overlay: false,
    }
}

pub(super) fn terminal_font_role(role: super::super::terminal_render::FontRole) -> i32 {
    match role {
        super::super::terminal_render::FontRole::Primary => 0,
        super::super::terminal_render::FontRole::Symbol => 1,
        super::super::terminal_render::FontRole::Emoji => 2,
        super::super::terminal_render::FontRole::Shortcut => 3,
    }
}

pub(in crate::app) fn to_slint_color(color: RgbColor) -> Color {
    Color::from_rgb_u8(color.red, color.green, color.blue)
}

pub(super) fn to_rgb_color(color: Color) -> RgbColor {
    let rgba = color.to_argb_u8();
    RgbColor::new(rgba.red, rgba.green, rgba.blue)
}

pub(super) fn theme_color(value: &str) -> Color {
    let value = value.trim().trim_start_matches('#');
    let fallback = Color::from_rgb_u8(23, 25, 24);
    let (red, green, blue, alpha) = match value.as_bytes() {
        [red_a, red_b, green_a, green_b, blue_a, blue_b] => (
            hex_byte(*red_a, *red_b),
            hex_byte(*green_a, *green_b),
            hex_byte(*blue_a, *blue_b),
            Some(255),
        ),
        [
            red_a,
            red_b,
            green_a,
            green_b,
            blue_a,
            blue_b,
            alpha_a,
            alpha_b,
        ] => (
            hex_byte(*red_a, *red_b),
            hex_byte(*green_a, *green_b),
            hex_byte(*blue_a, *blue_b),
            hex_byte(*alpha_a, *alpha_b),
        ),
        _ => return fallback,
    };
    match (red, green, blue, alpha) {
        (Some(red), Some(green), Some(blue), Some(alpha)) => {
            Color::from_argb_u8(alpha, red, green, blue)
        }
        _ => fallback,
    }
}

pub(super) fn hex_byte(high: u8, low: u8) -> Option<u8> {
    let high = hex_digit(high)?;
    let low = hex_digit(low)?;
    Some(high * 16 + low)
}

pub(super) fn hex_digit(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}
