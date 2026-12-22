use anyhow::{Context, Result, ensure};
use axssh_config::config::{AppSettings, ConfigStore, WorkspaceSettings, WorkspaceSettingsInput};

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
        appearance.terminal_semantic_highlighting,
        appearance.terminal_cursor_blink,
        appearance.bright_bold_text,
        workspace.sidebar_width,
        workspace.tab_width,
        workspace.session_mask_character,
        sftp_transfers.per_tab_transfers,
        sftp_transfers.global_uploads,
        sftp_transfers.rate_limit_mib_per_second,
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
    }
}
