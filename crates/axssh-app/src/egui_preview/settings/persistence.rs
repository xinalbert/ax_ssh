use anyhow::{Context, Result, ensure};
use axssh_config::config::{
    AppSettings, ConfigStore, SftpTransferFilterSettings, WorkspaceSettings,
    WorkspaceSettingsInput, X11Settings,
};

use super::super::{Sidebar, shortcuts::editor};

pub(super) struct Saved {
    pub(super) settings: AppSettings,
    pub(super) sidebar: Option<Sidebar>,
}

pub(super) fn save(
    config: &ConfigStore,
    original: &AppSettings,
    mut draft: AppSettings,
) -> Result<Saved> {
    let mut store = config.load().context("could not read AxSSH settings")?;
    let current = &mut store.settings;
    if draft.workspace.session_mask_character != original.workspace.session_mask_character {
        draft.workspace = WorkspaceSettings::normalized(WorkspaceSettingsInput {
            sidebar_width: draft.workspace.sidebar_width.into(),
            tab_width: draft.workspace.tab_width.into(),
            session_mask_character: &draft.workspace.session_mask_character,
            collapsed_group_label_chars: draft.workspace.collapsed_group_label_chars.into(),
        });
    }
    if draft.x11 != original.x11 {
        draft.x11 = X11Settings::normalized(
            draft.x11.provider.as_setting(),
            &draft.x11.app_path,
            &draft.x11.windows_app_path,
            &draft.x11.xlaunch_config_path,
            draft.x11.launch_on_connect,
            draft.x11.allow_no_auth,
        );
    }
    let filters = &mut draft.sftp_transfer_filters;
    if filters.custom_patterns != original.sftp_transfer_filters.custom_patterns {
        filters.custom_patterns = SftpTransferFilterSettings::normalized(
            filters.enabled,
            filters.use_platform_defaults,
            &filters.custom_patterns.join("\n"),
        )
        .custom_patterns;
    }
    macro_rules! merge_fields {
        ($($first:ident $(.$field:ident)*),+ $(,)?) => {
            $(merge(
                &mut current.$first$(.$field)*,
                &original.$first$(.$field)*,
                &draft.$first$(.$field)*,
                stringify!($first$(.$field)*),
            )?;)+
        };
    }
    merge_fields!(
        ui_language,
        credential_storage,
        terminal.local_shell,
        terminal.default_columns,
        terminal.default_rows,
        terminal.scrollback_lines,
        appearance.local_shell_icon_override,
        appearance.system_icons_follow_theme,
        appearance.theme.mode,
        appearance.theme.palette,
        appearance.terminal_font_size,
        appearance.terminal_line_height_percent,
        appearance.terminal_text_brightness_percent,
        appearance.terminal_color_emoji,
        appearance.terminal_semantic_highlighting,
        appearance.terminal_cursor_blink,
        appearance.focused_terminal_refresh_fps,
        appearance.unfocused_terminal_refresh_fps,
        appearance.limit_egui_background_terminal_refresh,
        appearance.bright_bold_text,
        appearance.terminal_mouse_local_selection_priority,
        appearance.right_click_copy_or_paste,
        appearance.copy_selection_on_select,
        workspace.sidebar_width,
        workspace.tab_width,
        workspace.session_mask_character,
        sftp_transfers.per_tab_transfers,
        sftp_transfers.global_uploads,
        sftp_transfers.rate_limit_mib_per_second,
        sftp_transfer_filters.enabled,
        sftp_transfer_filters.use_platform_defaults,
        sftp_transfer_filters.custom_patterns,
        x11.provider,
        x11.app_path,
        x11.windows_app_path,
        x11.xlaunch_config_path,
        x11.launch_on_connect,
        x11.allow_no_auth,
    );
    if current.appearance.theme != original.appearance.theme {
        current.set_theme(current.appearance.theme.clone());
    }
    if draft.shortcuts != original.shortcuts {
        let mut original_shortcuts = original.shortcuts.clone();
        for (((command, saved), (_, previous)), (_, updated)) in
            editor::editable_fields(&mut current.shortcuts)
                .into_iter()
                .zip(editor::editable_fields(&mut original_shortcuts))
                .zip(editor::editable_fields(&mut draft.shortcuts))
        {
            if *previous != *updated {
                let updated = updated.trim().to_owned();
                merge(saved, previous, &updated, command.label())?;
            }
        }
        editor::validate(&current.shortcuts)?;
    }
    if draft.terminal.local_shell != original.terminal.local_shell {
        axssh_transport::local_shell::resolve_shell(&current.terminal.local_shell)
            .context("could not find the selected local shell")?;
        current.terminal.merge_known_shells([]);
    }
    let refresh_sidebar = current.appearance.local_shell_icon_override
        != original.appearance.local_shell_icon_override
        || current.appearance.system_icons_follow_theme
            != original.appearance.system_icons_follow_theme
        || current.workspace.session_mask_character != original.workspace.session_mask_character;
    config
        .save(&store)
        .context("could not save AxSSH settings")?;
    let sidebar = refresh_sidebar.then(|| {
        let mut sidebar = Sidebar::new(&store);
        sidebar.load_icons();
        sidebar
    });
    Ok(Saved {
        settings: store.settings,
        sidebar,
    })
}

fn merge<T: Clone + PartialEq>(
    saved: &mut T,
    previous: &T,
    updated: &T,
    label: &str,
) -> Result<()> {
    if previous != updated {
        ensure!(
            saved == previous || saved == updated,
            "{label} changed on disk. Restart AxSSH before editing it again."
        );
        saved.clone_from(updated);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_terminal_mouse_preferences_with_other_clipboard_changes() {
        let temp = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(temp.path().join("sessions.json"));
        let mut store = config.load().unwrap();
        let original = store.settings.clone();
        store.settings.appearance.copy_selection_on_select = true;
        config.save(&store).unwrap();

        let mut draft = original.clone();
        draft.appearance.right_click_copy_or_paste = true;
        draft.appearance.terminal_mouse_local_selection_priority = true;
        let saved = save(&config, &original, draft).unwrap();
        assert!(saved.settings.appearance.right_click_copy_or_paste);
        assert!(
            saved
                .settings
                .appearance
                .terminal_mouse_local_selection_priority
        );
        assert!(saved.settings.appearance.copy_selection_on_select);
        assert_eq!(config.load().unwrap().settings, saved.settings);

        let mut draft = saved.settings.clone();
        draft.appearance.copy_selection_on_select = false;
        let updated = save(&config, &saved.settings, draft).unwrap();
        assert!(
            !config
                .load()
                .unwrap()
                .settings
                .appearance
                .copy_selection_on_select
        );
        assert!(updated.settings.appearance.right_click_copy_or_paste);
    }

    #[test]
    fn saves_terminal_refresh_rates_and_background_toggle() {
        let temp = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(temp.path().join("sessions.json"));
        let original = config.load().unwrap().settings;
        assert!(original.appearance.limit_egui_background_terminal_refresh);
        let mut draft = original.clone();
        draft.appearance.focused_terminal_refresh_fps = 120;
        draft.appearance.unfocused_terminal_refresh_fps = 8;
        draft.appearance.limit_egui_background_terminal_refresh = false;
        let saved = save(&config, &original, draft.clone()).unwrap();
        assert_eq!(saved.settings.appearance, draft.appearance);
        assert_eq!(config.load().unwrap().settings.appearance, draft.appearance);
    }

    #[test]
    fn saves_monochrome_emoji_and_preserves_it_on_unrelated_changes() {
        let temp = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(temp.path().join("sessions.json"));
        let original = config.load().unwrap().settings;
        assert!(original.appearance.terminal_color_emoji);

        let mut draft = original.clone();
        draft.appearance.terminal_color_emoji = false;
        assert!(
            !save(&config, &original, draft)
                .unwrap()
                .settings
                .appearance
                .terminal_color_emoji
        );

        let mut other_draft = original.clone();
        other_draft.appearance.terminal_text_brightness_percent = 90;
        save(&config, &original, other_draft).unwrap();
        let settings = config.load().unwrap().settings.appearance;
        assert_eq!(settings.terminal_text_brightness_percent, 90);
        assert!(!settings.terminal_color_emoji);
    }

    #[test]
    fn saves_normalized_sftp_filter_patterns_and_merges_independent_flags() {
        let temp = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(temp.path().join("sessions.json"));
        let mut store = config.load().unwrap();
        let original = store.settings.clone();
        store.settings.sftp_transfer_filters.use_platform_defaults = false;
        config.save(&store).unwrap();

        let mut draft = original.clone();
        draft.sftp_transfer_filters.custom_patterns = [" *.tmp ", "*.tmp", "foo/bar", "目录*", ""]
            .map(str::to_owned)
            .into();
        let filters = save(&config, &original, draft)
            .unwrap()
            .settings
            .sftp_transfer_filters;
        assert_eq!(filters.custom_patterns, ["*.tmp", "目录*"]);
        assert!(filters.enabled);
        assert!(!filters.use_platform_defaults);
        assert_eq!(
            config.load().unwrap().settings.sftp_transfer_filters,
            filters
        );
    }

    #[test]
    fn changing_workspace_mask_persists_and_refreshes_sidebar() {
        let temp = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(temp.path().join("sessions.json"));
        let original = config.load().unwrap().settings;
        let mut draft = original.clone();
        draft.workspace.session_mask_character = "•".into();
        let saved = save(&config, &original, draft).unwrap();
        assert!(saved.sidebar.is_some());
        assert_eq!(
            config
                .load()
                .unwrap()
                .settings
                .workspace
                .session_mask_character,
            "•"
        );
        assert_eq!(saved.settings.workspace.session_mask_character, "•");
    }

    #[test]
    fn saves_only_edited_fields_and_preserves_profiles_and_other_shortcuts() {
        let temp = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(temp.path().join("sessions.json"));
        let mut store = config.load().unwrap();
        let original = store.settings.clone();
        store.add_group("Testing").unwrap();
        store.settings.shortcuts.export_selected = "Ctrl+Alt+E".to_owned();
        store.settings.terminal.default_rows = 40;
        config.save(&store).unwrap();

        let mut draft = original.clone();
        draft.terminal.default_columns = 141;
        draft.ui_language = axssh_config::config::UiLanguage::from_setting("zh-TW");
        draft.shortcuts.copy_selection = "Ctrl+Alt+K".to_owned();
        let updated = save(&config, &original, draft.clone()).unwrap().settings;
        assert_eq!(config.load().unwrap().groups, store.groups);
        assert_eq!(updated.terminal.default_columns, 141);
        assert_eq!(
            config.load().unwrap().settings.ui_language.as_setting(),
            "zh-TW"
        );
        assert_eq!(updated.terminal.default_rows, 40);
        assert_eq!(updated.shortcuts.export_selected, "Ctrl+Alt+E");
        assert_eq!(updated.shortcuts.copy_selection, "Ctrl+Alt+K");

        draft.terminal.default_columns = 142;
        assert!(save(&config, &original, draft).is_err());
        assert_eq!(config.load().unwrap().settings, updated);

        let mut draft = updated.clone();
        draft.shortcuts.export_selected = "Ctrl+Alt+F8".to_owned();
        let saved = save(&config, &updated, draft).unwrap();
        assert_eq!(saved.settings.shortcuts.export_selected, "Ctrl+Alt+F8");
        assert_eq!(config.load().unwrap().settings, saved.settings);
    }

    #[test]
    fn saves_x11_preferences_and_preserves_untouched_platform_paths() {
        use axssh_config::config::X11ServerProvider;

        let temp = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(temp.path().join("sessions.json"));
        let mut store = config.load().unwrap();
        let original = store.settings.clone();
        store.settings.x11.windows_app_path = "C:\\XServer\\vcxsrv.exe".into();
        config.save(&store).unwrap();

        let mut draft = original.clone();
        draft.x11.provider = X11ServerProvider::Custom;
        draft.x11.app_path = "  /usr/local/bin/X11  ".into();
        draft.x11.launch_on_connect = false;
        draft.x11.allow_no_auth = true;
        let saved = save(&config, &original, draft).unwrap().settings.x11;
        assert_eq!(saved.provider, X11ServerProvider::Custom);
        assert_eq!(saved.app_path, "/usr/local/bin/X11");
        assert_eq!(saved.windows_app_path, store.settings.x11.windows_app_path);
        assert!(!saved.launch_on_connect);
        assert!(saved.allow_no_auth);
        assert_eq!(config.load().unwrap().settings.x11, saved);
    }
}
