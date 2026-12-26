use std::fs;
use std::path::PathBuf;

use uuid::Uuid;

use super::*;

fn ssh(profile: &SessionProfile) -> &SshConfig {
    profile.ssh().expect("test profile should use SSH")
}

fn ssh_mut(profile: &mut SessionProfile) -> &mut SshConfig {
    profile.ssh_mut().expect("test profile should use SSH")
}

fn normalized_workspace(
    session_mask_character: &str,
    collapsed_group_label_chars: i32,
) -> WorkspaceSettings {
    WorkspaceSettings::normalized(WorkspaceSettingsInput {
        sidebar_width: 220,
        tab_width: 172,
        session_mask_character,
        collapsed_group_label_chars,
    })
}

#[test]
fn profile_validation_rejects_missing_host() {
    let profile = SessionProfile::new("demo", "", "alice");
    assert!(profile.validate().is_err());
}

#[test]
fn profile_validation_enforces_shared_text_limits() {
    let mut profile = SessionProfile::new(
        "x".repeat(MAX_SESSION_NAME_CHARS + 1),
        "host.example",
        "alice",
    );
    assert!(profile.validate().is_err());

    profile.name = "demo".to_owned();
    ssh_mut(&mut profile).host = "bad\nhost".to_owned();
    assert!(profile.validate().is_err());

    ssh_mut(&mut profile).host = "host.example".to_owned();
    ssh_mut(&mut profile).username = "x".repeat(MAX_USERNAME_CHARS + 1);
    assert!(profile.validate().is_err());

    ssh_mut(&mut profile).username = "alice".to_owned();
    ssh_mut(&mut profile).auth = AuthMethod::PrivateKey {
        path: PathBuf::from("x".repeat(MAX_PRIVATE_KEY_PATH_CHARS + 1)),
    };
    assert!(profile.validate().is_err());

    ssh_mut(&mut profile).auth = AuthMethod::Password;
    ssh_mut(&mut profile).sftp_remote_path = "bad\npath".to_owned();
    assert!(profile.validate().is_err());

    ssh_mut(&mut profile).sftp_remote_path = "~".to_owned();
    ssh_mut(&mut profile).sftp_local_path = "x".repeat(4_097);
    assert!(profile.validate().is_err());
}

#[test]
fn forwarding_history_is_bounded_deduplicated_and_persisted() {
    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    {
        let config = ssh_mut(&mut profile);
        for index in 0..MAX_FORWARDING_HISTORY {
            config
                .record_forwarding_preset(
                    ForwardingPreset::new(
                        ForwardingPresetMode::Local,
                        format!("{index}"),
                        "127.0.0.1:8080",
                    )
                    .expect("forwarding preset should be valid"),
                )
                .expect("history should be recorded");
        }
        assert_eq!(config.forwarding_history.len(), MAX_FORWARDING_HISTORY);
        assert_eq!(
            config.forwarding_history[0].listen,
            (MAX_FORWARDING_HISTORY - 1).to_string()
        );
        assert!(
            config
                .record_forwarding_preset(
                    ForwardingPreset::new(ForwardingPresetMode::Local, "19080", "127.0.0.1:8080")
                        .unwrap(),
                )
                .is_err()
        );

        config
            .record_forwarding_preset(
                ForwardingPreset::new(ForwardingPresetMode::Local, "4", "127.0.0.1:8080")
                    .expect("duplicate preset should be valid"),
            )
            .expect("duplicate history should be recorded");
        assert_eq!(config.forwarding_history[0].listen, "4");
        assert_eq!(config.forwarding_history.len(), MAX_FORWARDING_HISTORY);
        config
            .set_forwarding_preset_enabled(0, false)
            .expect("history entry should be editable");
        config
            .record_forwarding_preset(
                ForwardingPreset::new(ForwardingPresetMode::Local, "4", "127.0.0.1:8080").unwrap(),
            )
            .expect("starting a saved rule preserves its automatic start preference");
        assert!(!config.forwarding_history[0].enabled);
    }

    profile
        .validate()
        .expect("forwarding history should validate");
    let encoded = serde_json::to_string(&profile).expect("profile should serialize");
    let restored: SessionProfile =
        serde_json::from_str(&encoded).expect("profile should deserialize");
    assert_eq!(restored, profile);
    assert!(
        !restored
            .ssh()
            .expect("restored SSH profile")
            .forwarding_history[0]
            .enabled
    );
}

#[test]
fn forwarding_history_rejects_unbounded_or_invalid_entries() {
    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    {
        let config = ssh_mut(&mut profile);
        config.forwarding_history = (0..=MAX_FORWARDING_HISTORY)
            .map(|index| ForwardingPreset {
                mode: ForwardingPresetMode::Dynamic,
                listen: index.to_string(),
                target: String::new(),
                enabled: true,
            })
            .collect();
    }
    assert!(profile.validate().is_err());

    ssh_mut(&mut profile).forwarding_history = vec![ForwardingPreset {
        mode: ForwardingPresetMode::Dynamic,
        listen: "19080".into(),
        target: "unexpected".into(),
        enabled: true,
    }];
    assert!(profile.validate().is_err());
}

#[test]
fn profile_deserialization_rejects_invalid_normal_fields() {
    let profile = SessionProfile::new("bad\nname", "host.example", "alice");
    let json = serde_json::to_string(&profile).expect("invalid fixture should still serialize");

    assert!(serde_json::from_str::<SessionProfile>(&json).is_err());
}

#[test]
fn store_validation_enforces_group_and_profile_count_limits() {
    let groups = SessionStore {
        groups: (0..=MAX_GROUPS)
            .map(|index| format!("group-{index}"))
            .collect(),
        ..SessionStore::default()
    };
    assert!(groups.validate().is_err());

    let template = SessionProfile::new("demo", "host.example", "alice");
    let profiles = SessionStore {
        sessions: (0..=MAX_SESSION_PROFILES)
            .map(|_| SessionProfile {
                id: Uuid::new_v4(),
                ..template.clone()
            })
            .collect(),
        ..SessionStore::default()
    };
    assert!(profiles.validate().is_err());
}

#[test]
fn recent_workspace_paths_are_bounded_and_most_recent_first() {
    let mut store = SessionStore::default();
    for index in 0..(MAX_RECENT_WORKSPACES + 2) {
        store
            .record_workspace_path(&PathBuf::from(format!("/tmp/workspace-{index}.json")))
            .expect("workspace path should be accepted");
    }

    assert_eq!(store.recent_workspace_paths().len(), MAX_RECENT_WORKSPACES);
    assert_eq!(
        store.recent_workspace_paths().first(),
        Some(&format!(
            "/tmp/workspace-{}.json",
            MAX_RECENT_WORKSPACES + 1
        ))
    );

    store
        .record_workspace_path(&PathBuf::from("/tmp/workspace-3.json"))
        .expect("existing workspace path should be accepted");
    assert_eq!(
        store.recent_workspace_paths().first(),
        Some(&"/tmp/workspace-3.json".to_owned())
    );
    assert_eq!(
        store
            .recent_workspace_paths()
            .iter()
            .filter(|path| path.as_str() == "/tmp/workspace-3.json")
            .count(),
        1
    );
}

#[test]
fn recent_workspace_paths_reject_invalid_values() {
    let mut store = SessionStore::default();
    assert!(store.record_workspace_path(&PathBuf::from(" ")).is_err());
    assert!(
        store
            .record_workspace_path(&PathBuf::from("bad\npath"))
            .is_err()
    );
    assert!(
        store
            .record_workspace_path(&PathBuf::from("x".repeat(4_097)))
            .is_err()
    );
}

#[test]
fn config_load_rejects_oversized_files_before_deserialization() {
    let path = std::env::temp_dir().join(format!("ax-ssh-oversized-{}.json", Uuid::new_v4()));
    fs::write(&path, vec![b' '; MAX_CONFIG_FILE_BYTES + 1])
        .expect("oversized config fixture should be written");

    let error = ConfigStore::new(&path)
        .load()
        .expect_err("oversized config should be rejected");
    assert!(error.to_string().contains("exceeds"));
    let _ = fs::remove_file(path);
}

#[test]
fn workspace_snapshot_round_trips_separately_from_session_store() {
    let root = std::env::temp_dir().join(format!("ax-ssh-workspace-{}", Uuid::new_v4()));
    fs::create_dir_all(&root).expect("workspace test directory should be created");
    let path = root.join("sessions.json");
    let store = ConfigStore::new(&path);
    let tab_id = Uuid::new_v4();
    let snapshot = WorkspaceSnapshot {
        version: WORKSPACE_SNAPSHOT_VERSION,
        tabs: vec![WorkspaceTabSnapshot {
            id: tab_id,
            title: "Shell".to_owned(),
            kind: "terminal".to_owned(),
            terminal_text: "hello\n".to_owned(),
            sftp_remote_path: "/tmp".to_owned(),
            sftp_local_path: "/tmp/local".to_owned(),
            ..WorkspaceTabSnapshot::default()
        }],
        active_tab_id: Some(tab_id),
        windows: vec![WorkspaceWindowSnapshot {
            id: Uuid::nil(),
            tab_ids: vec![tab_id],
            active_tab_id: Some(tab_id),
            focused_tab_id: Some(tab_id),
            panes: vec![PaneNodeSnapshot::Leaf(tab_id)],
            placement: Some(WindowPlacement {
                width: 980,
                height: 640,
                position: Some(WindowPosition { x: -1200, y: 80 }),
                maximized: true,
            }),
        }],
    };
    store
        .save_workspace(&snapshot)
        .expect("workspace save should succeed");
    assert_eq!(
        store
            .load_workspace()
            .expect("workspace load should succeed"),
        Some(snapshot)
    );
    assert_ne!(store.path(), &store.workspace_path());
    assert!(store.workspace_path().exists());
    fs::remove_dir_all(root).expect("workspace test directory should be removed");
}

#[test]
fn workspace_snapshot_round_trips_through_a_user_selected_path() {
    let root = std::env::temp_dir().join(format!("ax-ssh-workspace-file-{}", Uuid::new_v4()));
    let path = root.join("team.axworkspace.json");
    let tab_id = Uuid::new_v4();
    let snapshot = WorkspaceSnapshot {
        version: WORKSPACE_SNAPSHOT_VERSION,
        tabs: vec![WorkspaceTabSnapshot {
            id: tab_id,
            title: "Local Shell".to_owned(),
            kind: "terminal".to_owned(),
            ..WorkspaceTabSnapshot::default()
        }],
        active_tab_id: Some(tab_id),
        windows: Vec::new(),
    };

    ConfigStore::save_workspace_file(&path, &snapshot)
        .expect("selected workspace path should be writable");
    assert_eq!(
        ConfigStore::load_workspace_file(&path)
            .expect("selected workspace path should be readable"),
        snapshot
    );

    fs::remove_dir_all(root).expect("workspace fixture should be removed");
}

#[test]
fn workspace_file_load_rejects_an_unsupported_snapshot_version() {
    let path = std::env::temp_dir().join(format!("ax-ssh-workspace-version-{}", Uuid::new_v4()));
    fs::write(&path, br#"{"version":99,"tabs":[],"windows":[]}"#)
        .expect("workspace fixture should be written");

    let error = ConfigStore::load_workspace_file(&path)
        .expect_err("unsupported workspace version should be rejected");
    assert!(error.to_string().contains("invalid workspace snapshot"));

    fs::remove_file(path).expect("workspace fixture should be removed");
}

#[test]
fn store_round_trips_and_upserts() {
    let root = std::env::temp_dir().join(format!("ax-ssh-{}", Uuid::new_v4()));
    let store = ConfigStore::new(root.join("sessions.json"));
    let mut data = SessionStore::default();
    assert!(
        data.add_group(" Empty group ")
            .expect("group should be valid")
    );
    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    profile.group_name = "Production".into();
    ssh_mut(&mut profile).credential_storage = Some(CredentialStorage::SystemKeyring);
    data.upsert(profile.clone());
    data.upsert(SessionProfile {
        name: "renamed".into(),
        ..profile.clone()
    });
    assert_eq!(data.sessions.len(), 1);
    assert_eq!(data.groups, ["Empty group", "Production"]);
    store.save(&data).expect("save should succeed");
    assert_eq!(store.load().expect("load should succeed"), data);
    data.sessions[0].name = "saved-again".into();
    store.save(&data).expect("replacement save should succeed");
    assert_eq!(store.load().expect("replacement load should succeed"), data);
    fs::remove_dir_all(root).expect("isolated configuration directory should be removed");
}

#[test]
fn legacy_profile_defaults_group_and_migrates_credential_marker() {
    let id = Uuid::new_v4();
    let json = format!(
        r#"{{"sessions":[{{"id":"{id}","name":"legacy","host":"host.example","port":22,"username":"alice","auth":"Password"}}]}}"#
    );

    let store: SessionStore =
        serde_json::from_str(&json).expect("legacy profile should deserialize");
    assert_eq!(store.sessions[0].group_name, "");
    assert!(store.groups.is_empty());
    assert_eq!(ssh(&store.sessions[0]).credential_storage, None);
    let mut migrated_defaults = AppSettings::default();
    migrated_defaults.sftp_transfer_filters.enabled = false;
    assert_eq!(store.settings, migrated_defaults);
}

#[test]
fn legacy_credential_marker_migrates_to_the_system_keyring() {
    let id = Uuid::new_v4();
    let json = format!(
        r#"{{"sessions":[{{"id":"{id}","name":"legacy","host":"host.example","port":22,"username":"alice","auth":"Password","credential_stored":true}}]}}"#
    );

    let store: SessionStore =
        serde_json::from_str(&json).expect("legacy profile should deserialize");

    assert_eq!(
        ssh(&store.sessions[0]).credential_storage,
        Some(CredentialStorage::SystemKeyring)
    );
    let encoded = serde_json::to_string(&store).expect("migrated store should serialize");
    assert!(encoded.contains("credential_storage"));
    assert!(!encoded.contains("credential_stored"));
}

#[test]
fn global_default_does_not_change_an_existing_credential_reference() {
    let mut store = SessionStore::default();
    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    ssh_mut(&mut profile).credential_storage = Some(CredentialStorage::SystemKeyring);
    store.upsert(profile);

    store.settings.credential_storage = CredentialStorage::EncryptedVault;

    assert_eq!(
        ssh(&store.sessions[0]).credential_storage,
        Some(CredentialStorage::SystemKeyring)
    );
    assert_eq!(
        store.settings.credential_storage,
        CredentialStorage::EncryptedVault
    );
}

#[test]
fn appearance_settings_normalize_application_and_terminal_fonts() {
    assert_eq!(
        AppearanceSettings::normalized(AppearanceSettingsInput {
            renderer_preference: "gpu",
            terminal_drawing_preference: "item-tree",
            software_presentation: "damage-backing-store",
            application_font_family: "  JetBrains Mono  ",
            terminal_font_family: "  Menlo  ",
            terminal_font_size: 18,
            terminal_line_height_percent: 135,
            terminal_software_block_rows: 6,
            color_scheme: "light",
            text_brightness: 1.13,
            semantic_highlighting: true,
            terminal_compact_rendering: false,
            terminal_row_render_cache: true,
            terminal_cursor_blink: false,
            system_icons_follow_theme: false,
            focused_terminal_refresh_fps: 60,
            unfocused_terminal_refresh_fps: 4,
            terminal_semantic_colors: TerminalSemanticColorsInput {
                link: "#17a8cd",
                success: " #21cd8b ",
                info: "#3b8eea",
                warning: "#f5f543",
                error: "#f14c4c",
            },
            bright_bold_text: false,
            right_click_copy_or_paste: true,
            copy_selection_on_select: true,
            terminal_mouse_local_selection_priority: true,
        }),
        AppearanceSettings {
            renderer_preference: RendererPreference::Gpu,
            terminal_drawing_preference: TerminalDrawingPreference::ItemTree,
            software_presentation: SoftwarePresentationMode::DamageBackingStore,
            application_font_family: "JetBrains Mono".into(),
            terminal_font_family: "Menlo".into(),
            terminal_font_size: 18,
            terminal_line_height_percent: 135,
            terminal_software_block_rows: 6,
            terminal_color_scheme: TerminalColorScheme::Light,
            theme: ThemeSettings {
                mode: ThemeMode::Light,
                palette: ThemePaletteKind::AxSsh,
                custom_light: ThemePalette::axssh_light(),
                custom_dark: ThemePalette::axssh_dark(),
            },
            terminal_text_brightness_percent: 115,
            terminal_color_emoji: true,
            terminal_semantic_highlighting: true,
            terminal_compact_rendering: false,
            terminal_row_render_cache: true,
            terminal_cursor_blink: false,
            system_icons_follow_theme: false,
            local_shell_icon_override: None,
            focused_terminal_refresh_fps: 60,
            unfocused_terminal_refresh_fps: 4,
            limit_egui_background_terminal_refresh: true,
            terminal_semantic_colors: TerminalSemanticColors {
                link: "#17A8CD".into(),
                success: "#21CD8B".into(),
                info: "#3B8EEA".into(),
                warning: "#F5F543".into(),
                error: "#F14C4C".into(),
            },
            bright_bold_text: false,
            right_click_copy_or_paste: true,
            copy_selection_on_select: true,
            terminal_mouse_local_selection_priority: true,
        }
    );
    assert_eq!(
        AppearanceSettings::normalized(AppearanceSettingsInput {
            renderer_preference: "unsupported",
            terminal_drawing_preference: "unsupported",
            software_presentation: "unsupported",
            application_font_family: "",
            terminal_font_family: "",
            terminal_font_size: 100,
            terminal_line_height_percent: 1_000,
            terminal_software_block_rows: 1_000,
            color_scheme: "unknown",
            text_brightness: 1_000.0,
            semantic_highlighting: false,
            terminal_compact_rendering: true,
            terminal_row_render_cache: false,
            terminal_cursor_blink: true,
            system_icons_follow_theme: false,
            focused_terminal_refresh_fps: 60,
            unfocused_terminal_refresh_fps: 4,
            terminal_semantic_colors: TerminalSemanticColorsInput {
                link: "blue",
                success: "#FFF",
                info: "#12345678",
                warning: "#12XZ56",
                error: "",
            },
            bright_bold_text: true,
            right_click_copy_or_paste: false,
            copy_selection_on_select: false,
            terminal_mouse_local_selection_priority: false,
        }),
        AppearanceSettings {
            renderer_preference: RendererPreference::Automatic,
            terminal_drawing_preference: TerminalDrawingPreference::ItemTree,
            software_presentation: SoftwarePresentationMode::DamageBackingStore,
            application_font_family: DEFAULT_APPLICATION_FONT_FAMILY.into(),
            terminal_font_family: DEFAULT_TERMINAL_FONT_FAMILY.into(),
            terminal_font_size: MAX_TERMINAL_FONT_SIZE,
            terminal_line_height_percent: MAX_TERMINAL_LINE_HEIGHT,
            terminal_software_block_rows: 16,
            terminal_color_scheme: TerminalColorScheme::Dark,
            theme: ThemeSettings::default(),
            terminal_text_brightness_percent: MAX_TERMINAL_TEXT_BRIGHTNESS_PERCENT,
            terminal_color_emoji: true,
            terminal_semantic_highlighting: false,
            terminal_compact_rendering: true,
            terminal_row_render_cache: false,
            terminal_cursor_blink: true,
            system_icons_follow_theme: false,
            local_shell_icon_override: None,
            focused_terminal_refresh_fps: 60,
            unfocused_terminal_refresh_fps: 4,
            limit_egui_background_terminal_refresh: true,
            terminal_semantic_colors: TerminalSemanticColors::default(),
            bright_bold_text: true,
            right_click_copy_or_paste: false,
            copy_selection_on_select: false,
            terminal_mouse_local_selection_priority: false,
        }
    );
}

#[test]
fn terminal_refresh_rates_are_clamped_to_supported_fps_range() {
    let known_shells = [SYSTEM_DEFAULT_SHELL.to_owned()];
    let settings = AppSettings::normalized(AppSettingsInput {
        appearance: AppearanceSettingsInput {
            renderer_preference: "automatic",
            terminal_drawing_preference: "item-tree",
            software_presentation: "layer-images",
            application_font_family: "",
            terminal_font_family: "",
            terminal_font_size: 14,
            terminal_line_height_percent: 120,
            terminal_software_block_rows: 4,
            color_scheme: "dark",
            text_brightness: 1.0,
            semantic_highlighting: false,
            terminal_compact_rendering: true,
            terminal_row_render_cache: false,
            terminal_cursor_blink: true,
            system_icons_follow_theme: false,
            focused_terminal_refresh_fps: -10,
            unfocused_terminal_refresh_fps: 999,
            terminal_semantic_colors: TerminalSemanticColorsInput {
                link: "",
                success: "",
                info: "",
                warning: "",
                error: "",
            },
            bright_bold_text: true,
            right_click_copy_or_paste: false,
            copy_selection_on_select: false,
            terminal_mouse_local_selection_priority: true,
        },
        terminal: TerminalSettingsInput {
            scrollback_lines: 2_000,
            default_columns: 120,
            default_rows: 36,
            local_shell: SYSTEM_DEFAULT_SHELL,
            known_shells: &known_shells,
            option_as_meta: false,
            alternate_scroll_to_home: false,
            osc52_clipboard: false,
            osc_notifications: false,
        },
        workspace: WorkspaceSettingsInput {
            sidebar_width: 220,
            tab_width: 172,
            session_mask_character: "*",
            collapsed_group_label_chars: 2,
        },
        shortcuts: ShortcutSettings::default(),
        credential_storage: "system-keyring",
        ui_language: "english",
        sftp_per_tab_transfers: 2,
        sftp_global_uploads: 8,
        sftp_rate_limit_mib_per_second: 0,
        sftp_local_open_max_file_mib: 512,
        sftp_remote_edit_max_file_mib: 4,
    });

    assert_eq!(
        settings.appearance.focused_terminal_refresh_fps,
        MIN_TERMINAL_REFRESH_FPS
    );
    assert_eq!(
        settings.appearance.unfocused_terminal_refresh_fps,
        MAX_TERMINAL_REFRESH_FPS
    );
}

#[test]
fn legacy_appearance_migrates_into_versioned_settings() {
    let json = r#"{
            "sessions": [],
            "appearance": {
                "terminal_font_family": "Menlo",
                "terminal_font_size": 17
            }
        }"#;

    let store: SessionStore = serde_json::from_str(json).expect("legacy settings should load");

    assert_eq!(store.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(
        store.settings.appearance.application_font_family,
        DEFAULT_APPLICATION_FONT_FAMILY
    );
    assert_eq!(store.settings.appearance.terminal_font_family, "Menlo");
    assert_eq!(store.settings.appearance.terminal_font_size, 17);
    assert_eq!(
        store.settings.appearance.terminal_line_height_percent,
        DEFAULT_TERMINAL_LINE_HEIGHT
    );
    assert_eq!(
        store.settings.appearance.terminal_color_scheme,
        TerminalColorScheme::Dark
    );
    assert_eq!(
        store.settings.appearance.terminal_text_brightness_percent,
        DEFAULT_TERMINAL_TEXT_BRIGHTNESS_PERCENT
    );
    assert!(store.settings.appearance.terminal_color_emoji);
    assert!(!store.settings.appearance.terminal_semantic_highlighting);
    assert!(store.settings.appearance.terminal_compact_rendering);
    assert!(!store.settings.appearance.terminal_row_render_cache);
    assert!(store.settings.appearance.terminal_cursor_blink);
    assert!(
        store
            .settings
            .appearance
            .limit_egui_background_terminal_refresh
    );
    assert!(store.settings.appearance.bright_bold_text);
    assert!(!store.settings.appearance.right_click_copy_or_paste);
    assert!(!store.settings.appearance.copy_selection_on_select);
    assert_eq!(
        store.settings.appearance.terminal_semantic_colors,
        TerminalSemanticColors::default()
    );
    assert_eq!(store.settings.terminal, TerminalSettings::default());
    assert_eq!(store.settings.shortcuts, ShortcutSettings::default());
    let serialized = serde_json::to_value(store).expect("settings should serialize");
    assert!(serialized.get("settings").is_some());
    assert!(serialized.get("appearance").is_none());
    assert_eq!(
        serialized["settings"]["appearance"]["application_font_family"],
        DEFAULT_APPLICATION_FONT_FAMILY
    );
    assert_eq!(
        serialized["settings"]["appearance"]["terminal_line_height_percent"],
        DEFAULT_TERMINAL_LINE_HEIGHT
    );
}

#[test]
fn version_twenty_one_contrast_migrates_to_default_text_brightness() {
    let json = r#"{
        "version": 21,
        "settings": {
            "appearance": {
                "terminal_minimum_contrast_ratio_tenths": 210,
                "terminal_semantic_highlighting": true
            }
        }
    }"#;

    let store: SessionStore =
        serde_json::from_str(json).expect("version twenty-one should migrate");

    assert_eq!(store.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(
        store.settings.appearance.terminal_text_brightness_percent,
        DEFAULT_TERMINAL_TEXT_BRIGHTNESS_PERCENT
    );
    assert!(!store.settings.appearance.terminal_semantic_highlighting);
    let serialized = serde_json::to_value(store).expect("migrated settings should serialize");
    let appearance = &serialized["settings"]["appearance"];
    assert_eq!(
        appearance["terminal_text_brightness_percent"],
        DEFAULT_TERMINAL_TEXT_BRIGHTNESS_PERCENT
    );
    assert!(
        appearance
            .get("terminal_minimum_contrast_ratio_tenths")
            .is_none()
    );
}

#[test]
fn terminal_render_preferences_round_trip() {
    let mut store = SessionStore::default();
    store.settings.appearance.terminal_text_brightness_percent = 115;
    store.settings.appearance.terminal_semantic_highlighting = true;
    store.settings.appearance.terminal_compact_rendering = false;
    store.settings.appearance.terminal_row_render_cache = true;
    store.settings.appearance.terminal_cursor_blink = false;

    let encoded = serde_json::to_string(&store).expect("settings should serialize");
    let decoded: SessionStore =
        serde_json::from_str(&encoded).expect("settings should deserialize");

    assert_eq!(
        decoded.settings.appearance.terminal_text_brightness_percent,
        115
    );
    assert!(decoded.settings.appearance.terminal_semantic_highlighting);
    assert!(!decoded.settings.appearance.terminal_compact_rendering);
    assert!(decoded.settings.appearance.terminal_row_render_cache);
    assert!(!decoded.settings.appearance.terminal_cursor_blink);
}

#[test]
fn terminal_semantic_colors_round_trip_and_reject_invalid_values() {
    let json = r##"{
        "version": 19,
        "settings": {
            "appearance": {
                "terminal_semantic_colors": {
                    "link": "#17a8cd",
                    "success": "#21cd8b",
                    "info": "#12345678",
                    "warning": "#F5F543",
                    "error": "red"
                }
            }
        }
    }"##;

    let store: SessionStore = serde_json::from_str(json).expect("settings should deserialize");

    assert_eq!(store.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(
        store.settings.appearance.terminal_semantic_colors,
        TerminalSemanticColors {
            link: "#17A8CD".into(),
            success: "#21CD8B".into(),
            info: String::new(),
            warning: "#F5F543".into(),
            error: String::new(),
        }
    );
    let encoded = serde_json::to_value(store).expect("settings should serialize");
    assert_eq!(
        encoded["settings"]["appearance"]["terminal_semantic_colors"]["link"],
        "#17A8CD"
    );
}

#[test]
fn theme_mode_normalizes_aliases_and_unknown_values() {
    assert_eq!(ThemeMode::from_setting("follow-system"), ThemeMode::System);
    assert_eq!(ThemeMode::from_setting("AUTO"), ThemeMode::System);
    assert_eq!(ThemeMode::from_setting("Solarized Dark"), ThemeMode::Dark);
    assert_eq!(ThemeMode::from_setting("unexpected"), ThemeMode::Dark);
    assert_eq!(
        ThemePaletteKind::from_setting("Solarized Dark"),
        ThemePaletteKind::Solarized
    );
    for (value, expected) in [
        ("arctic-dark", ThemePaletteKind::Arctic),
        ("Tokyo Dark", ThemePaletteKind::Tokyo),
        ("ember", ThemePaletteKind::Ember),
        ("FOREST", ThemePaletteKind::Forest),
    ] {
        assert_eq!(ThemePaletteKind::from_setting(value), expected);
    }
}

#[test]
fn fixed_palette_terminal_schemes_follow_dark_mode() {
    for (palette, expected) in [
        ("solarized", TerminalColorScheme::SolarizedDark),
        ("arctic", TerminalColorScheme::ArcticDark),
        ("tokyo", TerminalColorScheme::TokyoDark),
        ("ember", TerminalColorScheme::EmberDark),
        ("forest", TerminalColorScheme::ForestDark),
    ] {
        let dark = ThemeSettings::normalized(
            "dark",
            palette,
            ThemePalette::axssh_light(),
            ThemePalette::axssh_dark(),
        );
        let light = ThemeSettings::normalized(
            "light",
            palette,
            ThemePalette::axssh_light(),
            ThemePalette::axssh_dark(),
        );
        let system = ThemeSettings::normalized(
            "system",
            palette,
            ThemePalette::axssh_light(),
            ThemePalette::axssh_dark(),
        );

        assert_eq!(dark.terminal_color_scheme(), expected);
        assert_eq!(light.terminal_color_scheme(), TerminalColorScheme::Light);
        assert_eq!(system.terminal_color_scheme(), expected);
    }
}

#[test]
fn persisted_theme_mode_accepts_system_aliases() {
    for alias in ["system", "follow-system", "auto"] {
        let json = format!(
            r#"{{"version":9,"settings":{{"appearance":{{"theme":{{"mode":"{alias}"}}}}}}}}"#
        );
        let store: SessionStore =
            serde_json::from_str(&json).expect("system mode alias should deserialize");

        assert_eq!(store.settings.appearance.theme.mode, ThemeMode::System);
    }
}

#[test]
fn custom_palette_normalizes_each_hex_value_independently() {
    let palette = ThemePalette::normalized(ThemePalette {
        background: " #abc ".into(),
        panel: "#abcd".into(),
        panel_alt: "#1a2b3c".into(),
        border: "not-a-color".into(),
        text: "#12345678".into(),
        muted: "#0A0B0C".into(),
        accent: "#112233".into(),
        success: "#445566".into(),
        danger: "#778899".into(),
        overlay: "#AABBCCDD".into(),
        terminal_foreground: "#010203".into(),
        terminal_background: "#040506".into(),
        terminal_selection: "#070809".into(),
    });

    assert_eq!(palette.background, "#AABBCC");
    assert_eq!(palette.panel, "#AABBCCDD");
    assert_eq!(palette.panel_alt, "#1A2B3C");
    assert_eq!(palette.border, default_theme_border());
    assert_eq!(palette.text, "#12345678");
    assert_eq!(palette.terminal_selection, "#070809");
}

#[test]
fn version_eight_terminal_palette_migrates_to_theme_mode() {
    for (legacy_scheme, expected_mode, expected_palette) in [
        ("dark", ThemeMode::Dark, ThemePaletteKind::AxSsh),
        ("light", ThemeMode::Light, ThemePaletteKind::AxSsh),
        (
            "solarized-dark",
            ThemeMode::Dark,
            ThemePaletteKind::Solarized,
        ),
    ] {
        let json = format!(
            r#"{{"version":8,"settings":{{"appearance":{{"terminal_color_scheme":"{legacy_scheme}"}}}}}}"#
        );
        let store: SessionStore =
            serde_json::from_str(&json).expect("version eight settings should migrate");

        assert_eq!(store.version, CURRENT_SCHEMA_VERSION);
        assert_eq!(store.settings.appearance.theme.mode, expected_mode);
        assert_eq!(store.settings.appearance.theme.palette, expected_palette);
        assert_eq!(
            store.settings.appearance.terminal_color_scheme.as_setting(),
            legacy_scheme
        );
    }
}

#[test]
fn version_eleven_custom_theme_round_trips_without_secrets() {
    let mut settings = AppSettings::default();
    settings.set_theme(ThemeSettings::normalized(
        "dark",
        "custom",
        ThemePalette::axssh_light(),
        ThemePalette::normalized(ThemePalette {
            background: "#102030".into(),
            panel: "#203040".into(),
            panel_alt: "#304050".into(),
            border: "#405060".into(),
            text: "#506070".into(),
            muted: "#607080".into(),
            accent: "#708090".into(),
            success: "#8090A0".into(),
            danger: "#90A0B0".into(),
            overlay: "#00000080".into(),
            terminal_foreground: "#A0B0C0".into(),
            terminal_background: "#0A0B0C".into(),
            terminal_selection: "#102938".into(),
        }),
    ));
    let store = SessionStore {
        version: CURRENT_SCHEMA_VERSION,
        groups: Vec::new(),
        sessions: Vec::new(),
        recent_workspaces: Vec::new(),
        settings,
    };

    let encoded = serde_json::to_string(&store).expect("custom theme should serialize");
    let decoded: SessionStore =
        serde_json::from_str(&encoded).expect("custom theme should deserialize");

    assert_eq!(decoded, store);
    assert!(encoded.contains("\"theme\""));
    assert!(!encoded.contains("password"));
    assert!(!encoded.contains("passphrase"));
}

#[test]
fn version_ten_combined_theme_modes_migrate_without_changing_direction() {
    let solarized: SessionStore = serde_json::from_str(
        r##"{"version":10,"settings":{"appearance":{"theme":{"mode":"solarized-dark"}}}}"##,
    )
    .expect("legacy solarized theme should migrate");
    assert_eq!(solarized.settings.appearance.theme.mode, ThemeMode::Dark);
    assert_eq!(
        solarized.settings.appearance.theme.palette,
        ThemePaletteKind::Solarized
    );

    let custom: SessionStore = serde_json::from_str(
            r##"{"version":10,"settings":{"appearance":{"theme":{"mode":"custom","custom":{"background":"#F8F8F8","panel":"#FFFFFF","panel_alt":"#EEEEEE","border":"#555555","text":"#111111","muted":"#444444","accent":"#005F50","success":"#17633C","danger":"#982A25","overlay":"#00000099","terminal_foreground":"#222222","terminal_background":"#FFFFFF","terminal_selection":"#CDE4F8"}}}}}"##,
        )
        .expect("legacy custom theme should migrate");
    assert_eq!(custom.settings.appearance.theme.mode, ThemeMode::Light);
    assert_eq!(
        custom.settings.appearance.theme.palette,
        ThemePaletteKind::Custom
    );
    assert_eq!(
        custom.settings.appearance.theme.custom_light.background,
        "#F8F8F8"
    );
    assert_eq!(
        custom.settings.appearance.theme.custom_dark,
        ThemePalette::axssh_dark()
    );
}

#[test]
fn custom_palettes_repair_invisible_surfaces_and_semantic_roles() {
    let invisible = ThemePalette::from_hex([
        "#111111",
        "#111111",
        "#111111",
        "#111111",
        "#111111",
        "#111111",
        "#111111",
        "#111111",
        "#111111",
        "#00000000",
        "#111111",
        "#111111",
        "#111111",
    ]);
    let theme = ThemeSettings::normalized("light", "custom", invisible, ThemePalette::axssh_dark());
    let palette = theme.light_palette();
    let surfaces = [&palette.background, &palette.panel, &palette.panel_alt];

    assert!(role_meets_contrast(&palette.text, &surfaces, 4.5));
    assert!(role_meets_contrast(&palette.muted, &surfaces, 4.5));
    assert!(role_meets_contrast(&palette.accent, &surfaces, 4.5));
    assert!(role_meets_contrast(&palette.success, &surfaces, 4.5));
    assert!(role_meets_contrast(&palette.danger, &surfaces, 4.5));
    assert!(role_meets_contrast(&palette.border, &surfaces, 3.0));
    assert!(
        theme_contrast_ratio(&palette.terminal_foreground, &palette.terminal_background)
            .is_some_and(|ratio| ratio >= 4.5)
    );
    assert!(
        theme_contrast_ratio(&palette.terminal_foreground, &palette.terminal_selection)
            .is_some_and(|ratio| ratio >= 4.5)
    );
}

#[test]
fn fixed_palettes_keep_text_states_borders_and_terminal_selection_visible() {
    for palette in [
        ThemePalette::axssh_light(),
        ThemePalette::axssh_dark(),
        ThemePalette::solarized_light(),
        ThemePalette::solarized_dark(),
        ThemePalette::arctic_light(),
        ThemePalette::arctic_dark(),
        ThemePalette::tokyo_light(),
        ThemePalette::tokyo_dark(),
        ThemePalette::ember_light(),
        ThemePalette::ember_dark(),
        ThemePalette::forest_light(),
        ThemePalette::forest_dark(),
    ] {
        let surfaces = [&palette.background, &palette.panel, &palette.panel_alt];
        for role in [
            &palette.text,
            &palette.muted,
            &palette.accent,
            &palette.success,
            &palette.danger,
        ] {
            assert!(role_meets_contrast(role, &surfaces, 4.5));
        }
        assert!(role_meets_contrast(&palette.border, &surfaces, 3.0));
        assert!(
            theme_contrast_ratio(&palette.terminal_foreground, &palette.terminal_background)
                .is_some_and(|ratio| ratio >= 4.5)
        );
        assert!(
            theme_contrast_ratio(&palette.terminal_foreground, &palette.terminal_selection)
                .is_some_and(|ratio| ratio >= 4.5)
        );
        assert!(
            theme_contrast_ratio(&palette.terminal_selection, &palette.terminal_background)
                .is_some_and(|ratio| ratio >= 1.5)
        );
    }
}

#[test]
fn legacy_right_click_setting_uses_the_copy_or_paste_parameter() {
    let json = r#"{
            "version": 5,
            "settings": {
                "appearance": {
                    "right_click_copies_selection": true
                }
            }
        }"#;
    let store: SessionStore =
        serde_json::from_str(json).expect("legacy right-click setting should load");
    assert!(store.settings.appearance.right_click_copy_or_paste);

    let serialized = serde_json::to_value(store).expect("settings should serialize");
    let appearance = &serialized["settings"]["appearance"];
    assert_eq!(appearance["right_click_copy_or_paste"], true);
    assert!(appearance.get("right_click_copies_selection").is_none());
}

#[test]
fn copy_selection_on_select_defaults_disabled_and_round_trips() {
    let legacy: SessionStore = serde_json::from_str(
        r#"{"version":17,"settings":{"appearance":{"right_click_copy_or_paste":true}}}"#,
    )
    .expect("previous settings should deserialize");
    assert_eq!(legacy.version, CURRENT_SCHEMA_VERSION);
    assert!(legacy.settings.appearance.right_click_copy_or_paste);
    assert!(!legacy.settings.appearance.copy_selection_on_select);
    assert!(
        !legacy
            .settings
            .appearance
            .terminal_mouse_local_selection_priority
    );

    let mut current = SessionStore::default();
    current.settings.appearance.copy_selection_on_select = true;
    current
        .settings
        .appearance
        .terminal_mouse_local_selection_priority = false;
    let encoded = serde_json::to_string(&current).expect("settings should serialize");
    let decoded: SessionStore =
        serde_json::from_str(&encoded).expect("settings should deserialize");
    assert!(decoded.settings.appearance.copy_selection_on_select);
    assert!(
        !decoded
            .settings
            .appearance
            .terminal_mouse_local_selection_priority
    );
}

#[test]
fn app_settings_clamp_all_persisted_dimensions() {
    let known_shells = [SYSTEM_DEFAULT_SHELL.into(), "zsh".into()];
    let settings = AppSettings::normalized(AppSettingsInput {
        appearance: AppearanceSettingsInput {
            renderer_preference: "software",
            terminal_drawing_preference: "item-tree",
            software_presentation: "layer-images",
            application_font_family: "Maple Mono NF CN",
            terminal_font_family: "",
            terminal_font_size: 100,
            terminal_line_height_percent: -1,
            terminal_software_block_rows: 0,
            color_scheme: "solarized-dark",
            text_brightness: -1.0,
            semantic_highlighting: true,
            terminal_compact_rendering: false,
            terminal_row_render_cache: true,
            terminal_cursor_blink: false,
            system_icons_follow_theme: false,
            focused_terminal_refresh_fps: 60,
            unfocused_terminal_refresh_fps: 4,
            terminal_semantic_colors: TerminalSemanticColorsInput {
                link: "#17A8CD",
                success: "#21CD8B",
                info: "#3B8EEA",
                warning: "#F5F543",
                error: "#F14C4C",
            },
            bright_bold_text: false,
            right_click_copy_or_paste: true,
            copy_selection_on_select: true,
            terminal_mouse_local_selection_priority: true,
        },
        terminal: TerminalSettingsInput {
            scrollback_lines: -1,
            default_columns: 1,
            default_rows: 1_000,
            local_shell: "zsh",
            known_shells: &known_shells,
            option_as_meta: true,
            alternate_scroll_to_home: true,
            osc52_clipboard: false,
            osc_notifications: false,
        },
        workspace: WorkspaceSettingsInput {
            sidebar_width: 20,
            tab_width: 9_000,
            session_mask_character: "  #  ",
            collapsed_group_label_chars: 9,
        },
        shortcuts: ShortcutSettings {
            open_settings: "Ctrl+,".into(),
            new_session: "Ctrl+N".into(),
            import_sessions: "Ctrl+Shift+I".into(),
            export_selected: "Ctrl+Shift+E".into(),
            toggle_sidebar: "Ctrl+Shift+B".into(),
            copy_selection: "Ctrl+Shift+C".into(),
            paste: "Ctrl+Shift+V".into(),
            open_sftp: "Ctrl+Shift+F".into(),
            open_forwarding_manager: "Alt+Shift+F".into(),
        },
        credential_storage: "encrypted-vault",
        ui_language: "simplified-chinese",
        sftp_per_tab_transfers: 2,
        sftp_global_uploads: 8,
        sftp_rate_limit_mib_per_second: 0,
        sftp_local_open_max_file_mib: 999_999,
        sftp_remote_edit_max_file_mib: 4,
    });

    assert_eq!(settings.ui_language, UiLanguage::from_setting("zh-CN"));
    assert_eq!(
        settings.appearance.renderer_preference,
        RendererPreference::Software
    );

    assert_eq!(
        settings.appearance.application_font_family,
        "Maple Mono NF CN"
    );
    assert_eq!(
        settings.appearance.terminal_font_family,
        DEFAULT_TERMINAL_FONT_FAMILY
    );
    assert_eq!(
        settings.appearance.terminal_font_size,
        MAX_TERMINAL_FONT_SIZE
    );
    assert_eq!(
        settings.appearance.terminal_line_height_percent,
        MIN_TERMINAL_LINE_HEIGHT
    );
    assert_eq!(
        settings.appearance.terminal_color_scheme,
        TerminalColorScheme::SolarizedDark
    );
    assert_eq!(
        settings.appearance.terminal_text_brightness_percent,
        MIN_TERMINAL_TEXT_BRIGHTNESS_PERCENT
    );
    assert!(settings.appearance.terminal_semantic_highlighting);
    assert!(!settings.appearance.terminal_compact_rendering);
    assert!(settings.appearance.terminal_row_render_cache);
    assert!(!settings.appearance.bright_bold_text);
    assert!(settings.appearance.right_click_copy_or_paste);
    assert!(settings.appearance.copy_selection_on_select);
    assert_eq!(settings.appearance.terminal_semantic_colors.link, "#17A8CD");
    assert_eq!(settings.terminal.scrollback_lines, MIN_SCROLLBACK_LINES);
    assert_eq!(settings.terminal.default_columns, MIN_TERMINAL_COLUMNS);
    assert_eq!(settings.terminal.default_rows, MAX_TERMINAL_ROWS);
    assert_eq!(settings.terminal.local_shell, "zsh");
    assert!(settings.terminal.option_as_meta);
    assert!(settings.terminal.alternate_scroll_to_home);
    assert_eq!(
        settings.terminal.known_shells,
        [SYSTEM_DEFAULT_SHELL, "zsh"]
    );
    assert_eq!(settings.workspace.sidebar_width, MIN_SIDEBAR_WIDTH);
    assert_eq!(settings.workspace.tab_width, MAX_TAB_WIDTH);
    assert_eq!(settings.workspace.session_mask_character, "#");
    assert_eq!(
        settings.workspace.collapsed_group_label_chars,
        MAX_COLLAPSED_GROUP_LABEL_CHARS
    );
    assert_eq!(settings.shortcuts.open_settings, "Ctrl+,");
    assert_eq!(
        settings.sftp_transfers.local_open_max_file_mib,
        MAX_SFTP_LOCAL_OPEN_MAX_FILE_MIB
    );
}

#[test]
fn sftp_terminal_link_settings_round_trip_and_default_for_older_configs() {
    let mut settings: AppSettings = serde_json::from_str("{}").expect("legacy settings");
    assert_eq!(settings.sftp_link_open.directory(), "");
    assert_eq!(settings.sftp_link_open.retention_days(), 7);
    assert!(SftpLinkOpenSettings::new("relative/folder", 14).is_err());

    let directory = std::env::temp_dir().join("terminal-link-cache");
    let path = directory.to_str().expect("Unicode test path");
    settings.sftp_link_open = SftpLinkOpenSettings::new(path, 14).expect("valid cache settings");
    let encoded = serde_json::to_string(&settings).expect("serialize settings");
    let decoded: AppSettings = serde_json::from_str(&encoded).expect("restore settings");
    assert_eq!(decoded.sftp_link_open, settings.sftp_link_open);
}

#[test]
fn sftp_transfer_settings_clamp_concurrency_and_preserve_independent_limits() {
    let settings = SftpTransferSettings::normalized(-5, 999, 0, -1, 4);
    assert_eq!(settings.per_tab_transfers, MIN_SFTP_PER_TAB_TRANSFERS);
    assert_eq!(settings.global_uploads, MAX_SFTP_GLOBAL_UPLOADS);
    assert_eq!(settings.policy(None).rate_bytes_per_second(), None);
    assert_eq!(settings.local_open_max_file_mib, 1);

    let unlimited_cache = SftpTransferSettings::normalized(2, 8, 0, 0, 4);
    assert_eq!(unlimited_cache.local_open_max_file_mib, 0);
    assert_eq!(unlimited_cache.local_open_max_file_bytes(), u64::MAX);

    let legacy: AppSettings = serde_json::from_str(
        r#"{"sftp_transfers":{"per_tab_transfers":3,"global_uploads":7,"max_file_gib":20}}"#,
    )
    .expect("legacy SFTP settings should ignore the removed size limit");
    assert_eq!(legacy.sftp_transfers.per_tab_transfers, 3);
    assert_eq!(legacy.sftp_transfers.global_uploads, 7);
    assert_eq!(legacy.sftp_transfers.rate_limit_mib_per_second, 0);
    assert_eq!(
        legacy.sftp_transfers.local_open_max_file_mib,
        DEFAULT_SFTP_LOCAL_OPEN_MAX_FILE_MIB
    );

    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    let override_policy = SftpTransferPolicy::normalized(4, 12);
    ssh_mut(&mut profile).sftp_transfer_policy = Some(override_policy);
    profile.validate().expect("valid SFTP override");
    let persisted = serde_json::to_string(&profile).expect("serialize profile");
    let restored: SessionProfile = serde_json::from_str(&persisted).expect("deserialize profile");
    assert_eq!(ssh(&restored).sftp_transfer_policy, Some(override_policy));
    assert_eq!(
        legacy
            .sftp_transfers
            .policy(ssh(&restored).sftp_transfer_policy),
        override_policy
    );
    assert_eq!(
        override_policy.rate_bytes_per_second(),
        Some(12 * 1024 * 1024)
    );

    let mut old_policy_json = serde_json::to_value(override_policy).expect("serialize policy");
    old_policy_json["max_file_gib"] = serde_json::json!(20);
    let old_policy: SftpTransferPolicy =
        serde_json::from_value(old_policy_json).expect("legacy policy size field is ignored");
    assert_eq!(old_policy, override_policy);

    ssh_mut(&mut profile).sftp_transfer_policy = Some(SftpTransferPolicy {
        per_tab_transfers: 0,
        ..override_policy
    });
    assert!(profile.validate().is_err());
}

#[test]
fn schema_37_disables_legacy_transfer_filters_by_default() {
    let mut old_store = SessionStore::default();
    old_store.settings.sftp_transfer_filters.enabled = true;
    old_store
        .settings
        .sftp_transfer_filters
        .use_platform_defaults = true;
    let mut wire = serde_json::to_value(old_store).expect("serialize old settings");
    wire["version"] = serde_json::json!(36);
    let migrated: SessionStore =
        serde_json::from_value(wire).expect("old filter defaults should migrate");
    assert!(!migrated.settings.sftp_transfer_filters.enabled);
}

#[test]
fn ui_language_defaults_to_system_and_serializes_stable_values() {
    let legacy: SessionStore = serde_json::from_str(r#"{"version":20,"settings":{}}"#)
        .expect("version twenty settings should migrate");
    assert_eq!(legacy.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(legacy.settings.ui_language, UiLanguage::SYSTEM);

    let invalid: AppSettings = serde_json::from_str(r#"{"ui_language":"unsupported"}"#)
        .expect("unknown language should normalize");
    assert_eq!(invalid.ui_language, UiLanguage::SYSTEM);

    assert_eq!(UiLanguage::from_selector_index(0), UiLanguage::SYSTEM);
    assert_eq!(
        UiLanguage::from_selector_index(1),
        UiLanguage::from_setting("en")
    );
    assert_eq!(UiLanguage::from_selector_index(99), UiLanguage::SYSTEM);

    assert_eq!(
        serde_json::to_value(UiLanguage::SYSTEM).expect("system language should serialize"),
        "system"
    );
    assert_eq!(
        serde_json::to_value(UiLanguage::from_setting("zh-CN"))
            .expect("Chinese language should serialize"),
        "zh-CN"
    );
    assert_eq!(
        serde_json::to_value(UiLanguage::from_setting("ja"))
            .expect("Japanese language should serialize"),
        "ja"
    );
}

#[test]
fn japanese_ui_language_round_trips_and_accepts_locale_aliases() {
    for alias in ["japanese", "ja", "ja-JP", " JAPANESE "] {
        assert_eq!(
            UiLanguage::from_setting(alias),
            UiLanguage::from_setting("ja")
        );
    }
    let source = r#"{"version":36,"settings":{"ui_language":"japanese"}}"#;
    let store: SessionStore = serde_json::from_str(source).expect("Japanese settings should load");
    assert_eq!(store.settings.ui_language, UiLanguage::from_setting("ja"));
    let saved = serde_json::to_string(&store).expect("Japanese settings should serialize");
    let restored: SessionStore =
        serde_json::from_str(&saved).expect("Japanese settings round trip");
    assert_eq!(
        restored.settings.ui_language,
        UiLanguage::from_setting("ja")
    );
    assert_eq!(restored.version, CURRENT_SCHEMA_VERSION);
}

#[test]
fn renderer_preference_defaults_and_serializes_stable_values() {
    let legacy: SessionStore = serde_json::from_str(r#"{"version":23,"settings":{}}"#)
        .expect("version twenty-three settings should migrate");
    assert_eq!(legacy.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(
        legacy.settings.appearance.renderer_preference,
        RendererPreference::Automatic
    );

    let invalid: AppearanceSettings =
        serde_json::from_str(r#"{"renderer_preference":"unsupported"}"#)
            .expect("unknown renderer preference should normalize");
    assert_eq!(invalid.renderer_preference, RendererPreference::Automatic);
    assert_eq!(
        serde_json::to_value(RendererPreference::Automatic)
            .expect("automatic renderer preference should serialize"),
        "automatic"
    );
    assert_eq!(
        serde_json::to_value(RendererPreference::Gpu)
            .expect("GPU renderer preference should serialize"),
        "gpu"
    );
    assert_eq!(
        serde_json::to_value(RendererPreference::Software)
            .expect("software renderer preference should serialize"),
        "software"
    );
}

#[test]
fn terminal_drawing_preference_defaults_and_serializes_stable_values() {
    let legacy: AppearanceSettings =
        serde_json::from_str("{}").expect("legacy appearance should load");
    assert_eq!(
        legacy.terminal_drawing_preference,
        TerminalDrawingPreference::ItemTree
    );

    let invalid: AppearanceSettings =
        serde_json::from_str(r#"{"terminal_drawing_preference":"unsupported"}"#)
            .expect("unknown drawing preference should normalize");
    assert_eq!(
        invalid.terminal_drawing_preference,
        TerminalDrawingPreference::ItemTree
    );

    let canvas: AppearanceSettings =
        serde_json::from_str(r#"{"terminal_drawing_preference":"canvas"}"#)
            .expect("reserved canvas preference should load");
    assert_eq!(
        canvas.terminal_drawing_preference,
        TerminalDrawingPreference::Canvas
    );
    assert_eq!(
        serde_json::to_value(TerminalDrawingPreference::Canvas)
            .expect("canvas preference should serialize"),
        "canvas"
    );

    let settings = AppearanceSettings::normalized(AppearanceSettingsInput {
        renderer_preference: "automatic",
        terminal_drawing_preference: "canvas",
        software_presentation: "damage-backing-store",
        application_font_family: "",
        terminal_font_family: "",
        terminal_font_size: 14,
        terminal_line_height_percent: 120,
        terminal_software_block_rows: 4,
        color_scheme: "dark",
        text_brightness: 1.0,
        semantic_highlighting: false,
        terminal_compact_rendering: false,
        terminal_row_render_cache: false,
        terminal_cursor_blink: true,
        system_icons_follow_theme: false,
        focused_terminal_refresh_fps: 60,
        unfocused_terminal_refresh_fps: 4,
        terminal_semantic_colors: TerminalSemanticColorsInput {
            link: "",
            success: "",
            info: "",
            warning: "",
            error: "",
        },
        bright_bold_text: false,
        right_click_copy_or_paste: false,
        copy_selection_on_select: false,
        terminal_mouse_local_selection_priority: false,
    });
    assert_eq!(
        settings.terminal_drawing_preference,
        TerminalDrawingPreference::Canvas
    );
}

#[test]
fn software_presentation_defaults_to_damage_backing_store_and_serializes_stable_values() {
    let legacy: AppearanceSettings =
        serde_json::from_str("{}").expect("legacy appearance should load");
    assert_eq!(
        legacy.software_presentation,
        SoftwarePresentationMode::DamageBackingStore
    );

    let invalid: AppearanceSettings =
        serde_json::from_str(r#"{"software_presentation":"unsupported"}"#)
            .expect("unknown software presentation should normalize");
    assert_eq!(
        invalid.software_presentation,
        SoftwarePresentationMode::DamageBackingStore
    );
    let fallback: AppearanceSettings =
        serde_json::from_str(r#"{"software_presentation":"layer-images"}"#)
            .expect("explicit layer-image fallback should load");
    assert_eq!(
        fallback.software_presentation,
        SoftwarePresentationMode::LayerImages
    );
    assert_eq!(
        serde_json::to_value(SoftwarePresentationMode::LayerImages)
            .expect("layer-image presentation should serialize"),
        "layer-images"
    );
    assert_eq!(
        serde_json::to_value(SoftwarePresentationMode::DamageBackingStore)
            .expect("damage backing-store presentation should serialize"),
        "damage-backing-store"
    );
}

#[test]
fn retired_terminal_partition_strategy_is_ignored_when_loading_appearance() {
    let appearance: AppearanceSettings = serde_json::from_str(
        r#"{"terminal_partition_strategy":"tile-16","renderer_preference":"software"}"#,
    )
    .expect("retired partition field should be ignored");
    assert_eq!(appearance.renderer_preference, RendererPreference::Software);
    assert!(appearance.terminal_compact_rendering);
    let serialized = serde_json::to_value(appearance).expect("appearance should serialize");
    assert!(serialized.get("terminal_partition_strategy").is_none());
}

#[test]
fn system_icons_default_to_source_colors_in_new_and_legacy_settings() {
    assert!(!AppearanceSettings::default().system_icons_follow_theme);
    let legacy: SessionStore = serde_json::from_str(
        r#"{"version":33,"settings":{"appearance":{"theme":{"mode":"dark"}}}}"#,
    )
    .expect("legacy settings should migrate");
    assert_eq!(legacy.version, CURRENT_SCHEMA_VERSION);
    assert!(!legacy.settings.appearance.system_icons_follow_theme);
}

#[test]
fn system_icon_selection_and_detection_survive_private_store_round_trip() {
    let directory = std::env::temp_dir().join(format!("axssh-system-icons-{}", Uuid::new_v4()));
    let config = ConfigStore::new(directory.join("sessions.json"));
    let mut sessions = SessionStore::default();
    let mut profile = SessionProfile::new("Server", "server.example", "alice");
    profile.system_icon_override = Some("ubuntu".into());
    profile.detected_system = SystemDetection::new(&profile, "Debian 12", "debian").map(Box::new);
    sessions.upsert(profile.clone());
    sessions.settings.appearance.local_shell_icon_override = Some("Mac OS".into());
    sessions.settings.appearance.normalize_in_place();
    assert_eq!(
        sessions
            .settings
            .appearance
            .local_shell_icon_override
            .as_deref(),
        Some("macos")
    );
    config.save(&sessions).unwrap();
    let loaded = config.load().unwrap();
    assert_eq!(loaded.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(loaded.sessions[0], profile);
    assert_eq!(
        loaded
            .settings
            .appearance
            .local_shell_icon_override
            .as_deref(),
        Some("macos")
    );
    let legacy: SessionStore = serde_json::from_str(r#"{"version":34,"sessions":[]}"#).unwrap();
    assert_eq!(legacy.version, CURRENT_SCHEMA_VERSION);
    assert!(
        legacy
            .settings
            .appearance
            .local_shell_icon_override
            .is_none()
    );
    for invalid in [
        serde_json::json!("unknown"),
        serde_json::json!({"path":"x"}),
    ] {
        let mut encoded = serde_json::to_value(&sessions).unwrap();
        encoded["settings"]["appearance"]["local_shell_icon_override"] = invalid;
        let loaded: SessionStore = serde_json::from_value(encoded).unwrap();
        assert!(
            loaded
                .settings
                .appearance
                .local_shell_icon_override
                .is_none()
        );
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn system_icons_theme_preference_survives_normalization_and_private_store_round_trip() {
    let root = std::env::temp_dir().join(format!("axssh-icon-theme-{}", Uuid::new_v4()));
    let config = ConfigStore::new(root.join("sessions.json"));
    for enabled in [false, true] {
        let mut sessions = SessionStore::default();
        sessions.settings.appearance.system_icons_follow_theme = enabled;
        sessions.settings.normalize_in_place();
        assert_eq!(
            sessions.settings.appearance.system_icons_follow_theme,
            enabled
        );
        config.save(&sessions).expect("icon preference should save");
        let loaded = config.load().expect("icon preference should load");
        assert_eq!(
            loaded.settings.appearance.system_icons_follow_theme,
            enabled
        );
        let encoded = serde_json::to_value(&loaded).expect("settings should serialize");
        assert_eq!(
            encoded["settings"]["appearance"]["system_icons_follow_theme"],
            enabled
        );
    }
    fs::remove_dir_all(root).expect("icon settings fixture should be removed");
}

#[test]
fn ui_language_resolves_only_bundled_system_locales() {
    assert_eq!(UiLanguage::SYSTEM.resolved_locale(Some("zh-CN")), "zh-CN");
    assert_eq!(UiLanguage::SYSTEM.resolved_locale(Some("zh_Hans")), "zh-CN");
    assert_eq!(UiLanguage::SYSTEM.resolved_locale(Some("en-US")), "en");
    for locale in [
        "ja",
        "ja-JP",
        "ja_JP.UTF-8",
        "JA_jp@calendar=japanese",
        " ja-JP ",
    ] {
        assert_eq!(UiLanguage::SYSTEM.resolved_locale(Some(locale)), "ja");
    }
    for locale in ["it-IT", "pl_PL.UTF-8", "C", "", "javanese", "japanese"] {
        assert_eq!(UiLanguage::SYSTEM.resolved_locale(Some(locale)), "en");
    }
    assert_eq!(
        UiLanguage::from_setting("ja").resolved_locale(Some("en-US")),
        "ja"
    );
    assert_eq!(UiLanguage::SYSTEM.resolved_locale(None), "en");
    assert_eq!(
        UiLanguage::from_setting("en").resolved_locale(Some("zh-CN")),
        "en"
    );
    assert_eq!(
        UiLanguage::from_setting("zh-CN").resolved_locale(None),
        "zh-CN"
    );
}

#[test]
fn alternate_scroll_to_home_defaults_disabled_and_round_trips() {
    assert!(!TerminalSettings::default().alternate_scroll_to_home);
    let mut store: SessionStore =
        serde_json::from_str(r#"{"version":12,"settings":{"terminal":{"scrollback_lines":4000}}}"#)
            .expect("old settings should deserialize");
    assert!(!store.settings.terminal.alternate_scroll_to_home);
    for enabled in [true, false] {
        store.settings.terminal.alternate_scroll_to_home = enabled;
        let json = serde_json::to_string(&store).expect("settings should serialize");
        let restored: SessionStore =
            serde_json::from_str(&json).expect("settings should deserialize and normalize");
        assert_eq!(restored.settings.terminal.alternate_scroll_to_home, enabled);
    }
}

#[test]
fn legacy_terminal_option_meta_defaults_disabled_and_round_trips() {
    let json = r#"{
            "version": 12,
            "settings": {
                "terminal": {
                    "scrollback_lines": 4000
                }
            }
        }"#;
    let store: SessionStore =
        serde_json::from_str(json).expect("legacy terminal settings should deserialize");

    assert_eq!(store.version, CURRENT_SCHEMA_VERSION);
    assert!(!store.settings.terminal.option_as_meta);
    assert_eq!(
        store.settings.workspace.collapsed_group_label_chars,
        DEFAULT_COLLAPSED_GROUP_LABEL_CHARS
    );
    let serialized = serde_json::to_value(store).expect("settings should serialize");
    assert_eq!(serialized["settings"]["terminal"]["option_as_meta"], false);
    assert_eq!(
        serialized["settings"]["workspace"]["collapsed_group_label_chars"],
        DEFAULT_COLLAPSED_GROUP_LABEL_CHARS
    );
}

#[test]
fn workspace_mask_character_is_one_visible_character() {
    assert_eq!(normalized_workspace("#", 2).session_mask_character, "#");
    assert_eq!(normalized_workspace("  $  ", 2).session_mask_character, "$");
    assert_eq!(
        normalized_workspace("", 2).session_mask_character,
        DEFAULT_SESSION_MASK_CHARACTER
    );
    assert_eq!(
        normalized_workspace("**", 2).session_mask_character,
        DEFAULT_SESSION_MASK_CHARACTER
    );
}

#[test]
fn collapsed_group_label_chars_support_full_or_clamped_compact_labels() {
    assert_eq!(normalized_workspace("*", 0).collapsed_group_label_chars, 0);
    assert_eq!(normalized_workspace("*", 2).collapsed_group_label_chars, 2);
    assert_eq!(
        normalized_workspace("*", 9).collapsed_group_label_chars,
        MAX_COLLAPSED_GROUP_LABEL_CHARS
    );
}

#[test]
fn shortcut_settings_validate_modifiers_and_conflicts() {
    let defaults = ShortcutSettings::default();
    assert!(defaults.validate().is_ok());
    assert_eq!(
        defaults.new_session,
        if cfg!(target_os = "macos") {
            "Cmd+N"
        } else {
            "Ctrl+N"
        }
    );
    assert_eq!(defaults.open_sftp, "Ctrl+M");
    assert_eq!(
        defaults.import_sessions,
        if cfg!(target_os = "macos") {
            "Cmd+Shift+I"
        } else {
            "Ctrl+Shift+I"
        }
    );
    assert_eq!(
        defaults.export_selected,
        if cfg!(target_os = "macos") {
            "Cmd+Shift+E"
        } else {
            "Ctrl+Shift+E"
        }
    );
    assert_eq!(
        defaults.toggle_sidebar,
        if cfg!(target_os = "macos") {
            "Cmd+S"
        } else {
            "Ctrl+S"
        }
    );
    assert_eq!(
        defaults.copy_selection,
        if cfg!(target_os = "macos") {
            "Cmd+C"
        } else {
            "Ctrl+Shift+C"
        }
    );
    assert_eq!(
        defaults.paste,
        if cfg!(target_os = "macos") {
            "Cmd+V"
        } else {
            "Ctrl+Shift+V"
        }
    );
    let conflicting = ShortcutSettings {
        open_settings: "Ctrl+,".into(),
        new_session: "Ctrl+N".into(),
        import_sessions: "Ctrl+Shift+I".into(),
        export_selected: "Ctrl+Shift+E".into(),
        toggle_sidebar: "Ctrl+,".into(),
        copy_selection: "Ctrl+Shift+C".into(),
        paste: "Ctrl+Shift+V".into(),
        open_sftp: "Ctrl+Shift+F".into(),
        open_forwarding_manager: "Alt+Shift+F".into(),
    };
    assert!(conflicting.validate().is_err());

    assert_eq!(
        ShortcutSettings::normalized(ShortcutSettings {
            open_settings: "B".into(),
            new_session: "Ctrl+N".into(),
            import_sessions: "Ctrl+Shift+I".into(),
            export_selected: "Ctrl+Shift+E".into(),
            toggle_sidebar: "Ctrl+Shift+B".into(),
            copy_selection: "Ctrl+Shift+C".into(),
            paste: "Ctrl+Shift+V".into(),
            open_sftp: "Ctrl+Shift+F".into(),
            open_forwarding_manager: "Alt+Shift+F".into(),
        }),
        ShortcutSettings::default()
    );
}

#[test]
fn forwarding_manager_shortcut_migrates_without_overwriting_existing_bindings() {
    let default = if cfg!(target_os = "macos") {
        "Cmd+Shift+F"
    } else {
        "Ctrl+Shift+F"
    };
    let mut legacy = serde_json::json!({ "settings": { "shortcuts": { "new_session": "Alt+N" } } });
    let migrated: SessionStore = serde_json::from_value(legacy.clone()).expect("legacy settings");
    assert_eq!(migrated.settings.shortcuts.open_forwarding_manager, default);
    let equivalent = if cfg!(target_os = "macos") {
        "Shift+Meta+f"
    } else {
        "Shift+Ctrl+f"
    };
    legacy["settings"]["shortcuts"]["open_sftp"] = equivalent.into();
    let migrated: SessionStore =
        serde_json::from_value(legacy).expect("legacy settings using the default chord");
    let mut shortcuts = migrated.settings.shortcuts;
    assert_eq!(shortcuts.new_session, "Alt+N");
    assert_eq!(shortcuts.open_sftp, equivalent);
    assert!(shortcuts.open_forwarding_manager.is_empty());
    shortcuts.open_forwarding_manager = default.into();
    assert!(shortcuts.validate().is_err());
    shortcuts.open_forwarding_manager = "Alt+Shift+F".into();
    assert!(shortcuts.validate().is_ok());
    let reloaded: ShortcutSettings = serde_json::from_value(
        serde_json::to_value(&shortcuts).expect("serialize customized shortcut"),
    )
    .expect("load customized shortcut");
    assert_eq!(reloaded, shortcuts);
}

#[test]
fn previous_sidebar_default_migrates_without_overwriting_custom_values() {
    let previous = previous_toggle_sidebar_shortcut();
    let copy = default_copy_selection_shortcut();
    let paste = default_paste_shortcut();
    let json = format!(
        r#"{{
                "version": 5,
                "settings": {{
                    "shortcuts": {{
                        "open_settings": "Ctrl+,",
                        "toggle_sidebar": "{previous}",
                        "copy_selection": "{copy}",
                        "paste": "{paste}"
                    }}
                }}
            }}"#
    );
    let migrated: SessionStore =
        serde_json::from_str(&json).expect("previous shortcuts should migrate");
    assert_eq!(
        migrated.settings.shortcuts.toggle_sidebar,
        default_toggle_sidebar_shortcut()
    );
    assert_eq!(migrated.settings.shortcuts.copy_selection, copy);
    assert_eq!(migrated.settings.shortcuts.paste, paste);

    let custom = json.replace(&previous, "Alt+S");
    let migrated: SessionStore =
        serde_json::from_str(&custom).expect("custom shortcut should load");
    assert_eq!(migrated.settings.shortcuts.toggle_sidebar, "Alt+S");
}

#[test]
fn previous_workspace_width_migrates_without_overwriting_custom_values() {
    let json = r#"{
            "version": 6,
            "settings": {
                "workspace": {
                    "sidebar_width": 260,
                    "tab_width": 172
                }
            }
        }"#;
    let migrated: SessionStore =
        serde_json::from_str(json).expect("previous workspace width should migrate");
    assert_eq!(migrated.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(
        migrated.settings.workspace.sidebar_width,
        DEFAULT_SIDEBAR_WIDTH
    );

    let custom = json.replace("\"sidebar_width\": 260", "\"sidebar_width\": 300");
    let migrated: SessionStore =
        serde_json::from_str(&custom).expect("custom workspace width should load");
    assert_eq!(migrated.settings.workspace.sidebar_width, 300);
}

#[test]
fn terminal_shell_cache_is_normalized_and_only_adds_discoveries() {
    let known_shells = ["zsh".into(), "ZSH".into(), "bad\nshell".into()];
    let mut settings = TerminalSettings::normalized(TerminalSettingsInput {
        scrollback_lines: 2_000,
        default_columns: 120,
        default_rows: 36,
        local_shell: " zsh ",
        known_shells: &known_shells,
        option_as_meta: true,
        alternate_scroll_to_home: true,
        osc52_clipboard: false,
        osc_notifications: false,
    });
    assert_eq!(settings.local_shell, "zsh");
    assert_eq!(settings.known_shells, [SYSTEM_DEFAULT_SHELL, "zsh"]);
    assert!(settings.option_as_meta);
    assert!(!settings.merge_known_shells(["ZSH".into()]));
    assert!(settings.merge_known_shells(["bash".into()]));
    assert_eq!(settings.known_shells, [SYSTEM_DEFAULT_SHELL, "zsh", "bash"]);
}

#[test]
fn profile_json_contains_no_secret_fields() {
    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    let ssh = ssh_mut(&mut profile);
    ssh.credential_storage = Some(CredentialStorage::EncryptedVault);
    ssh.credential_vault_key_saved = true;
    let value = serde_json::to_value(profile).expect("profile should serialize");
    let object = value.as_object().expect("profile should be an object");

    assert!(!object.contains_key("password"));
    assert!(!object.contains_key("passphrase"));
    assert!(!object.contains_key("secret"));
    assert_eq!(object["connection"]["protocol"], "ssh");
    assert_eq!(
        object["connection"]["config"]["credential_storage"],
        "encrypted-vault"
    );
    assert_eq!(
        object["connection"]["config"]["credential_vault_key_saved"],
        true
    );
    assert!(!object.contains_key("credential_stored"));
}

#[test]
fn legacy_vault_unlock_marker_alias_loads_and_uses_the_new_name() {
    let id = Uuid::new_v4();
    let json = format!(
        r#"{{"sessions":[{{"id":"{id}","name":"legacy","connection":{{"protocol":"ssh","config":{{"host":"host.example","port":22,"username":"alice","auth":"Password","credential_storage":"encrypted-vault","credential_vault_key_in_keyring":true}}}}}}]}}"#
    );

    let store: SessionStore =
        serde_json::from_str(&json).expect("legacy unlock marker should deserialize");
    assert!(ssh(&store.sessions[0]).credential_vault_key_saved);
    let encoded = serde_json::to_string(&store).expect("migrated profile should serialize");
    assert!(encoded.contains("credential_vault_key_saved"));
    assert!(!encoded.contains("credential_vault_key_in_keyring"));
}

#[test]
fn application_default_uses_the_encrypted_vault() {
    assert_eq!(
        AppSettings::default().credential_storage,
        CredentialStorage::EncryptedVault
    );
    assert_eq!(
        CredentialStorage::from_setting("unrecognized-storage"),
        CredentialStorage::EncryptedVault
    );
}

#[test]
fn generated_vault_unlock_marker_requires_an_encrypted_password_profile() {
    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    let ssh = ssh_mut(&mut profile);
    ssh.credential_vault_key_saved = true;
    assert!(profile.validate().is_err());
}

#[test]
fn group_names_are_trimmed_and_bounded() {
    assert_eq!(normalize_group_name("  Production  "), "Production");
    assert_eq!(normalize_group_name(" ungrouped "), "");
    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    profile.group_name = "x".repeat(65);
    assert!(profile.validate().is_err());
}

#[test]
fn legacy_profile_groups_are_promoted_to_persistent_groups() {
    let id = Uuid::new_v4();
    let json = format!(
        r#"{{"version":9,"sessions":[{{"id":"{id}","name":"legacy","group_name":" Production ","host":"host.example","port":22,"username":"alice","auth":"Password"}}]}}"#
    );

    let store: SessionStore =
        serde_json::from_str(&json).expect("legacy profile should deserialize");

    assert_eq!(store.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(store.groups, ["Production"]);
    assert_eq!(store.sessions[0].group_name, "Production");
}

#[test]
fn group_operations_preserve_profiles_without_implicit_deletion() {
    let mut store = SessionStore::default();
    assert!(
        store
            .add_group("Production")
            .expect("group should be added")
    );
    assert!(!store.add_group(" Production ").expect("duplicate is valid"));
    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    profile.group_name = "Production".into();
    store.upsert(profile.clone());

    assert!(
        store
            .rename_group("Production", "Critical")
            .expect("group should be renamed")
    );
    assert_eq!(store.groups, ["Critical"]);
    assert_eq!(store.sessions[0].group_name, "Critical");
    assert!(store.remove_group("Critical"));
    assert!(store.groups.is_empty());
    assert_eq!(
        store.sessions,
        [SessionProfile {
            group_name: String::new(),
            ..profile
        }]
    );
    assert!(store.add_group("Ungrouped").is_err());
}

#[test]
fn private_key_profiles_require_a_path_and_never_store_password_references() {
    let mut profile = SessionProfile::new("demo", "host.example", "alice");
    ssh_mut(&mut profile).auth = AuthMethod::PrivateKey {
        path: PathBuf::new(),
    };
    assert!(profile.validate().is_err());

    ssh_mut(&mut profile).auth = AuthMethod::PrivateKey {
        path: PathBuf::from("/tmp/id_ed25519"),
    };
    ssh_mut(&mut profile).credential_storage = Some(CredentialStorage::SystemKeyring);
    assert!(profile.validate().is_err());

    ssh_mut(&mut profile).credential_storage = None;
    assert!(profile.validate().is_ok());
}

#[test]
fn ssh_agent_profiles_round_trip_without_runtime_or_credential_state() {
    let mut profile = SessionProfile::new("agent", "host.example", "alice");
    ssh_mut(&mut profile).auth = AuthMethod::SshAgent;
    assert!(profile.validate().is_ok());

    let encoded = serde_json::to_string(&profile).expect("agent profile should serialize");
    assert!(encoded.contains("SshAgent"));
    assert!(!encoded.contains("SSH_AUTH_SOCK"));
    assert!(!encoded.contains("credential_storage"));
    let decoded: SessionProfile =
        serde_json::from_str(&encoded).expect("agent profile should deserialize");
    assert_eq!(decoded, profile);

    ssh_mut(&mut profile).credential_storage = Some(CredentialStorage::SystemKeyring);
    assert!(profile.validate().is_err());
}

#[test]
fn persisted_private_key_profile_rejects_a_password_reference() {
    let id = Uuid::new_v4();
    let json = format!(
        r#"{{"id":"{id}","name":"demo","host":"host.example","port":22,"username":"alice","auth":{{"PrivateKey":{{"path":"/tmp/id_ed25519"}}}},"credential_storage":"system-keyring"}}"#
    );

    assert!(serde_json::from_str::<SessionProfile>(&json).is_err());
}

#[test]
fn legacy_ssh_profile_migrates_to_explicit_protocol_config() {
    let id = Uuid::new_v4();
    let json = format!(
        r#"{{"id":"{id}","name":"legacy","host":"host.example","port":22,"username":"alice","auth":"Password"}}"#
    );
    let profile: SessionProfile =
        serde_json::from_str(&json).expect("legacy SSH profile should migrate");

    assert_eq!(profile.protocol(), SessionProtocol::Ssh);
    assert_eq!(ssh(&profile).x11_forwarding, X11ForwardingMode::Trusted);
    assert_eq!(ssh(&profile).sftp_remote_path, "~");
    assert!(ssh(&profile).sftp_local_path.is_empty());
    let serialized = serde_json::to_value(profile).expect("profile should serialize");
    assert_eq!(serialized["connection"]["protocol"], "ssh");
    assert!(serialized.get("host").is_none());
}

#[test]
fn sftp_default_paths_round_trip_without_secrets() {
    let mut profile = SessionProfile::new("files", "host.example", "alice");
    ssh_mut(&mut profile).sftp_remote_path = "/srv/releases".into();
    ssh_mut(&mut profile).sftp_local_path = "/Users/alice/Downloads".into();

    profile.validate().expect("SFTP paths should be valid");
    let encoded = serde_json::to_string(&profile).expect("profile should serialize");
    assert!(encoded.contains("sftp_remote_path"));
    assert!(encoded.contains("sftp_local_path"));
    assert!(!encoded.contains("password"));
    let decoded: SessionProfile =
        serde_json::from_str(&encoded).expect("profile should deserialize");
    assert_eq!(decoded, profile);
}

#[test]
fn x11_forwarding_mode_migrates_legacy_toggles_and_round_trips_without_a_secret() {
    let mut profile = SessionProfile::new("x11", "host.example", "alice");
    assert_eq!(ssh(&profile).x11_forwarding, X11ForwardingMode::Trusted);
    let mut legacy_value = serde_json::to_value(&profile).expect("profile should serialize");
    legacy_value["connection"]["config"]
        .as_object_mut()
        .expect("SSH config should serialize as an object")
        .remove("x11_forwarding");
    let legacy_profile: SessionProfile =
        serde_json::from_value(legacy_value).expect("old SSH config should default X11 on");
    assert_eq!(
        ssh(&legacy_profile).x11_forwarding,
        X11ForwardingMode::Trusted
    );
    let mut legacy_enabled = serde_json::to_value(&profile).expect("profile should serialize");
    legacy_enabled["connection"]["config"]["x11_forwarding"] = serde_json::Value::Bool(true);
    let legacy_enabled: SessionProfile =
        serde_json::from_value(legacy_enabled).expect("legacy enabled X11 should migrate");
    assert_eq!(
        ssh(&legacy_enabled).x11_forwarding,
        X11ForwardingMode::Trusted
    );
    ssh_mut(&mut profile).x11_forwarding = X11ForwardingMode::Untrusted;
    let encoded = serde_json::to_string(&profile).expect("SSH profile should serialize");
    assert!(encoded.contains("x11_forwarding"));
    let decoded: SessionProfile =
        serde_json::from_str(&encoded).expect("SSH profile should deserialize");
    assert_eq!(ssh(&decoded).x11_forwarding, X11ForwardingMode::Untrusted);
    assert!(!encoded.contains("MAGIC-COOKIE"));

    let mut legacy_disabled = serde_json::to_value(&profile).expect("profile should serialize");
    legacy_disabled["connection"]["config"]["x11_forwarding"] = serde_json::Value::Bool(false);
    let legacy_disabled: SessionProfile =
        serde_json::from_value(legacy_disabled).expect("legacy disabled X11 should migrate");
    assert_eq!(ssh(&legacy_disabled).x11_forwarding, X11ForwardingMode::Off);
}

#[test]
fn x11_settings_normalize_and_round_trip_without_secret_material() {
    let settings = X11Settings::normalized(
        "MacXServer",
        "  /Applications/MacXServer.app  ",
        "",
        "",
        true,
        true,
    );
    assert_eq!(settings.provider, X11ServerProvider::MacXServer);
    assert_eq!(settings.app_path, "/Applications/MacXServer.app");
    assert!(settings.launch_on_connect);
    assert!(settings.allow_no_auth);

    let encoded = serde_json::to_string(&settings).expect("X11 settings should serialize");
    assert!(!encoded.contains("MAGIC-COOKIE"));
    let decoded: X11Settings =
        serde_json::from_str(&encoded).expect("X11 settings should deserialize");
    assert_eq!(decoded, settings);

    let defaults: X11Settings = serde_json::from_str("{}").expect("defaults should load");
    assert_eq!(defaults, X11Settings::default());
}

#[test]
fn x11_windows_paths_survive_persistence_and_default_for_older_settings() {
    let settings = X11Settings::normalized(
        "xming",
        "/previous/custom",
        "  D:/X servers/Xming.exe  ",
        "  D:/X settings/work.xlaunch  ",
        true,
        false,
    );
    assert_eq!(settings.windows_app_path, "D:/X servers/Xming.exe");
    assert_eq!(settings.xlaunch_config_path, "D:/X settings/work.xlaunch");
    let mut store = SessionStore::default();
    store.settings.x11 = settings.clone();
    let root = std::env::temp_dir().join(format!("axssh-x11-settings-{}", Uuid::new_v4()));
    let config = ConfigStore::new(root.join("sessions.json"));
    config.save(&store).expect("X11 paths should persist");
    assert_eq!(config.load().unwrap().settings.x11, settings);
    std::fs::remove_dir_all(root).unwrap();
    let old: X11Settings =
        serde_json::from_str(r#"{"provider":"xming","app_path":"/previous/custom"}"#).unwrap();
    assert!(old.windows_app_path.is_empty());
    assert!(old.xlaunch_config_path.is_empty());
    let invalid = X11Settings::normalized("xming", "", "bad\npath", "bad\0path", true, false);
    assert!(invalid.windows_app_path.is_empty());
    assert!(invalid.xlaunch_config_path.is_empty());
}

#[test]
fn telnet_and_serial_profiles_round_trip_without_ssh_security_fields() {
    let telnet = SessionProfile::new_telnet("console", "router.example");
    let mut serial = SessionProfile::new_serial("switch", "/dev/cu.usbserial-01");
    if let ConnectionProfile::Serial(config) = &mut serial.connection {
        config.usb_vendor_id = Some(0x0403);
        config.usb_product_id = Some(0x6001);
        config.usb_serial_number = Some("FT123".into());
    }

    for profile in [telnet, serial] {
        profile.validate().expect("profile should be valid");
        let encoded = serde_json::to_string(&profile).expect("profile should serialize");
        assert!(!encoded.contains("credential_storage"));
        assert!(!encoded.contains("host_key_fingerprint"));
        let decoded: SessionProfile =
            serde_json::from_str(&encoded).expect("profile should deserialize");
        assert_eq!(decoded, profile);
    }
}

#[test]
fn sftp_remote_edit_limit_migrates_and_survives_private_store_round_trip() {
    let mut legacy: SessionStore = serde_json::from_str(
        r#"{"version":35,"settings":{"sftp_transfers":{"local_open_max_file_mib":512}}}"#,
    )
    .unwrap();
    assert_eq!(legacy.version, CURRENT_SCHEMA_VERSION);
    assert_eq!(legacy.settings.sftp_transfers.remote_edit_max_file_mib, 4);
    assert_eq!(
        legacy.settings.sftp_transfers.remote_edit_max_file_bytes(),
        4 * 1024 * 1024
    );
    let directory = std::env::temp_dir().join(format!("axssh-edit-limit-{}", Uuid::new_v4()));
    let config = ConfigStore::new(directory.join("sessions.json"));
    legacy.settings.sftp_transfers.remote_edit_max_file_mib = 12;
    config.save(&legacy).unwrap();
    let loaded = config.load().unwrap();
    assert_eq!(loaded.settings.sftp_transfers.remote_edit_max_file_mib, 12);
    assert_eq!(
        loaded.settings.sftp_transfers.remote_edit_max_file_bytes(),
        12 * 1024 * 1024
    );
    assert_eq!(loaded.settings.sftp_transfers.local_open_max_file_mib, 512);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn sftp_remote_edit_limit_normalizes_ui_and_persisted_out_of_range_values() {
    for (input, expected) in [(-1, 1), (0, 1), (4, 4), (12, 12), (999_999, 64)] {
        let settings = SftpTransferSettings::normalized(2, 8, 0, 512, input);
        assert_eq!(settings.remote_edit_max_file_mib, expected);
        assert_eq!(
            settings.remote_edit_max_file_bytes(),
            u64::from(expected) * 1024 * 1024
        );
    }
    for (value, expected) in [(0, 1), (u32::MAX, 64)] {
        let mut settings: AppSettings = serde_json::from_value(serde_json::json!({
            "sftp_transfers": {"remote_edit_max_file_mib": value}
        }))
        .unwrap();
        // Even before normalization, consumers receive a bounded byte limit.
        assert_eq!(
            settings.sftp_transfers.remote_edit_max_file_bytes(),
            u64::from(expected) * 1024 * 1024
        );
        settings.normalize_in_place();
        assert_eq!(settings.sftp_transfers.remote_edit_max_file_mib, expected);
    }
}
