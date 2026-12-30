use super::*;

#[test]
fn local_shell_card_wraps_the_full_description_in_a_narrow_sidebar() {
    use super::super::{configure_style, i18n::Localizer};
    use axssh_config::config::AppSettings;
    use std::sync::Arc;

    let ctx = egui::Context::default();
    let settings = AppSettings::default();
    configure_style(&ctx, &settings);
    let locale = Arc::new(Localizer::new("de").unwrap());
    Arc::clone(&locale).install(&ctx);
    let colors = Colors::new(&settings.appearance.theme.light_palette());
    let icons = Icons::new(false);
    let description = locale.text("sidebar-local-description");
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(
                f32::from(MIN_SIDEBAR_WIDTH) - 2.0 * f32::from(SIDE_PADDING),
                180.0,
            ),
        )),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&input.viewport_id)
        .unwrap()
        .native_pixels_per_point = Some(1.25);
    let mut output = ctx.run_ui(input, |ui| {
        rows::local_shell(ui, &colors, &icons, None, false, true);
    });
    output.textures_delta.clear();
    let (text, clip) = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == description => {
                Some((text, shape.clip_rect))
            }
            _ => None,
        })
        .unwrap();
    assert!(text.galley.rows.len() > 1);
    assert!(!text.galley.elided);
    assert!(clip.contains_rect(text.visual_bounding_rect()));
}

fn sidebar_with_profiles() -> (Sidebar, Uuid, Uuid) {
    let mut first = SessionProfile::new("Database", "192.168.1.202", "alice");
    first.group_name = "Production".into();
    let mut second = SessionProfile::new("Database", "staging.example.com", "bob");
    second.group_name = "Staging".into();
    let ids = (first.id, second.id);
    let sidebar = Sidebar::new(&SessionStore {
        groups: vec!["Production".into(), "Staging".into()],
        sessions: vec![first, second],
        ..SessionStore::default()
    });
    (sidebar, ids.0, ids.1)
}

#[test]
fn export_uses_the_selected_saved_row() {
    let (mut sidebar, first, second) = sidebar_with_profiles();
    sidebar.active_profile = Some(first);
    assert!(!sidebar.can_export_selection());

    sidebar.selection = Some(Selection::Server(second));
    assert!(sidebar.can_export_selection());
    assert_eq!(
        sidebar.export_selection(),
        Some(Management::CopyServer(second))
    );

    sidebar.selection = Some(Selection::Group("Production".into()));
    assert_eq!(
        sidebar.export_selection(),
        Some(Management::CopyGroup("Production".into()))
    );
    let replacement = Sidebar::new(&SessionStore {
        groups: vec!["Empty".into()],
        sessions: vec![SessionProfile::new(
            "Ungrouped server",
            "db.example.com",
            "alice",
        )],
        ..SessionStore::default()
    });
    sidebar.replace_profiles(replacement, &egui::Context::default());
    assert!(!sidebar.can_export_selection());

    sidebar.selection = Some(Selection::Group("Empty".into()));
    assert_eq!(
        sidebar.export_selection(),
        Some(Management::CopyGroup("Empty".into()))
    );
    sidebar.selection = Some(Selection::Group(String::new()));
    assert_eq!(sidebar.export_selection(), None);
    sidebar.selection = Some(Selection::Server(second));
    assert_eq!(sidebar.export_selection(), None);
}

#[test]
fn duplicate_names_route_links_by_profile_and_keep_tab_ids() {
    let (sidebar, first, second) = sidebar_with_profiles();
    let link = |id, number, profile_id, kind| Link {
        id,
        profile_id,
        number,
        title: "Database",
        kind,
        state: State::Connected,
        active: id == 82,
    };
    let links = [
        link(81, 2, first, Kind::Terminal),
        link(82, 3, first, Kind::Sftp),
        link(83, 4, second, Kind::Terminal),
    ];
    let production = sidebar.groups[0].matching_servers("", true, &links);
    let staging = sidebar.groups[1].matching_servers("", true, &links);
    assert_eq!(
        production[0]
            .children
            .iter()
            .map(|link| link.id)
            .collect::<Vec<_>>(),
        [81, 82]
    );
    assert_eq!(staging[0].children[0].id, 83);
    assert!(production[0].children[1].active);
    assert_eq!(
        sidebar.profile(second).unwrap().ssh().unwrap().host,
        "staging.example.com"
    );

    let links_after_close = [
        link(82, 2, first, Kind::Sftp),
        link(83, 3, second, Kind::Terminal),
    ];
    let production = sidebar.groups[0].matching_servers("", true, &links_after_close);
    assert_eq!(production[0].children[0].number, 2);
    assert_eq!(production[0].children[0].id, 82);
}

#[test]
fn search_includes_group_and_addresses_and_limits_a_tab_only_match() {
    let (sidebar, first, _) = sidebar_with_profiles();
    let production = &sidebar.groups[0];
    assert_eq!(
        production
            .matching_servers(
                "production",
                production.matches_query("production", "ungrouped"),
                &[]
            )
            .len(),
        1
    );
    assert_eq!(
        production.matching_servers("192.168.1.202", false, &[])[0]
            .server
            .profile
            .id,
        first
    );
    assert_eq!(
        production.matching_servers("192.*.1.202", false, &[])[0]
            .server
            .endpoint,
        "al*ce@192.*.1.202:22"
    );
    assert!(
        sidebar.groups[1]
            .matching_servers("192.*.1.202", false, &[])
            .is_empty()
    );

    let links = [
        Link {
            id: 1,
            number: 1,
            profile_id: first,
            title: "Database",
            kind: Kind::Terminal,
            state: State::Connected,
            active: false,
        },
        Link {
            id: 3,
            number: 2,
            profile_id: first,
            title: "Database · SFTP",
            kind: Kind::Sftp,
            state: State::Connected,
            active: true,
        },
    ];
    for query in ["sftp", "#2"] {
        let rows = production.matching_servers(query, false, &links);
        assert_eq!(rows[0].children.len(), 1);
        assert_eq!(rows[0].children[0].id, 3);
    }
    assert_eq!(
        production.matching_servers("database", false, &links)[0]
            .children
            .len(),
        2
    );
}

#[test]
fn ungrouped_search_accepts_the_active_language_and_english() {
    let profile = SessionProfile::new("Database", "db.example.com", "alice");
    let id = profile.id;
    let sidebar = Sidebar::new(&SessionStore {
        sessions: vec![profile],
        ..SessionStore::default()
    });
    let locale = super::super::i18n::Localizer::new("zh-CN").unwrap();
    let ungrouped = locale.text("sidebar-ungrouped").to_lowercase();
    let group = &sidebar.groups[0];
    for query in [ungrouped.as_str(), "ungrouped"] {
        assert!(group.matches_query(query, &ungrouped));
        assert_eq!(
            sidebar
                .connection_options(query, &ungrouped)
                .next()
                .unwrap()
                .id,
            id
        );
    }
}

#[test]
fn clearing_search_restores_the_previous_disclosure() {
    let (mut sidebar, first, _) = sidebar_with_profiles();
    sidebar
        .state
        .disclosure
        .collapsed_groups
        .insert("Production".into());
    sidebar.state.disclosure.collapsed_servers.insert(first);
    sidebar.filter = "data".into();
    assert!(
        !sidebar
            .search_disclosure
            .collapsed_groups
            .contains("Production")
    );
    assert!(!sidebar.search_disclosure.collapsed_servers.contains(&first));
    sidebar.search_disclosure.collapsed_servers.insert(first);

    let context = egui::Context::default();
    context.enable_accesskit();
    let settings = axssh_config::config::AppSettings::default();
    crate::app::configure_style(&context, &settings);
    let palette = settings.appearance.theme.dark_palette();
    let mut frame = |events| {
        let mut output = context.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                sidebar
                    .panel(ui, &palette, settings.workspace.sidebar_width)
                    .show(ui, |ui| {
                        sidebar.show(ui, &[], &palette, true);
                    });
            },
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    };
    let tree = frame(Vec::new());
    let (clear, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Clear search"))
        .unwrap();
    frame(vec![egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: *clear,
            data: None,
        },
    )]);

    assert!(sidebar.filter.is_empty());
    assert!(
        sidebar
            .state()
            .disclosure
            .collapsed_groups
            .contains("Production")
    );
    assert!(
        sidebar
            .state()
            .disclosure
            .collapsed_servers
            .contains(&first)
    );
    assert!(!sidebar.search_disclosure.collapsed_servers.contains(&first));
}

#[test]
fn pointer_motion_keeps_sidebar_width_until_the_divider_is_dragged() {
    let (mut sidebar, _, _) = sidebar_with_profiles();
    let context = egui::Context::default();
    let settings = axssh_config::config::AppSettings::default();
    crate::app::configure_style(&context, &settings);
    let palette = settings.appearance.theme.dark_palette();
    let initial = settings.workspace.sidebar_width;
    let mut frame = |events| {
        let mut width = 0.0;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1180.0, 740.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                width = sidebar
                    .panel(ui, &palette, initial)
                    .show(ui, |ui| sidebar.show(ui, &[], &palette, true))
                    .response
                    .rect
                    .width();
            },
        );
        output.textures_delta.clear();
        width
    };

    let expected = f32::from(initial);
    let divider = egui::pos2(expected, 360.0);
    for pointer in [egui::pos2(20.0, 80.0), divider, egui::pos2(620.0, 180.0)] {
        let width = frame(vec![egui::Event::PointerMoved(pointer)]);
        assert_eq!(width, expected, "pointer at {pointer:?}");
    }

    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let target = divider + egui::vec2(54.0, 0.0);
    frame(vec![egui::Event::PointerMoved(divider)]);
    frame(vec![button(divider, true)]);
    assert_eq!(frame(vec![egui::Event::PointerMoved(target)]), target.x);
    assert_eq!(frame(vec![button(target, false)]), target.x);
    assert_eq!(frame(vec![]), target.x);
}

#[test]
fn sidebar_tab_buttons_fit_and_route_actions_in_both_modes() {
    for compact in [false, true] {
        let context = egui::Context::default();
        context.enable_accesskit();
        let settings = axssh_config::config::AppSettings::default();
        crate::app::configure_style(&context, &settings);
        let palette = settings.appearance.theme.dark_palette();
        context.style_mut_of(context.theme(), |style| {
            style.interaction.show_tooltips_only_when_still = false;
            style.interaction.tooltip_delay = 0.0;
        });
        let name = "Database with a long server name for testing elision";
        let profile = SessionProfile::new(name, "db.example.com", "alice");
        let profile_id = profile.id;
        let mut sidebar = Sidebar::new(&SessionStore {
            sessions: vec![profile],
            ..Default::default()
        });
        sidebar.state.compact = compact;
        let width = if compact {
            RAIL_WIDTH
        } else {
            f32::from(axssh_config::config::MIN_SIDEBAR_WIDTH)
        };
        let margin = if compact { 0 } else { SIDE_PADDING };
        let title = format!("{name} · SFTP");
        let links = [Link {
            id: 82,
            profile_id,
            number: 3,
            title: &title,
            kind: Kind::Sftp,
            state: State::Connected,
            active: false,
        }];
        let mut time = 0.0;
        let mut frame = |events| {
            time += 0.2;
            let mut action = None;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(520.0, 360.0),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    action = egui::Panel::left("test-sidebar")
                        .exact_size(width)
                        .frame(egui::Frame::new().inner_margin(margin))
                        .show(ui, |ui| sidebar.show(ui, &links, &palette, true))
                        .inner;
                },
            );
            output.textures_delta.clear();
            (action, output.platform_output.accesskit_update.unwrap())
        };
        let (_, accessibility) = frame(Vec::new());
        let bounds = |accessibility: &egui::accesskit::TreeUpdate, label: &str| {
            accessibility
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label) || node.value() == Some(label))
                .unwrap_or_else(|| panic!("missing {label} in compact={compact}"))
                .1
                .bounds()
                .unwrap()
        };
        let select = bounds(&accessibility, &format!("Switch to tab 3 {title}"));
        let connect = bounds(&accessibility, &format!("Connect to {name}"));
        let right_edge = f64::from(width - f32::from(margin));

        let button = |pos, button, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let click = |frame: &mut dyn FnMut(Vec<egui::Event>) -> _, pos, mouse| {
            let button = |pressed| button(pos, mouse, pressed);
            frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            frame(vec![button(false)])
        };
        let center = |rect: egui::accesskit::Rect| {
            egui::pos2(
                ((rect.x0 + rect.x1) / 2.0) as f32,
                ((rect.y0 + rect.y1) / 2.0) as f32,
            )
        };
        let primary = egui::PointerButton::Primary;
        let secondary = egui::PointerButton::Secondary;
        assert!(matches!(
            click(&mut frame, center(select), primary).0,
            Some(Action::Activate(82))
        ));

        let disclosure = bounds(&accessibility, &format!("Hide connections for {name}"));
        assert!(
            select.x1 <= right_edge && connect.x1 <= right_edge,
            "sidebar right edge {right_edge}, tab {select:?}, server {connect:?}",
        );
        assert_eq!(select.x0, connect.x0);
        assert_eq!(select.y0, connect.y1 + if compact { 2.0 } else { 0.0 });
        assert_eq!(disclosure.x1, connect.x0);
        if !compact {
            let group = bounds(&accessibility, "Collapse Ungrouped group");
            let shell = bounds(&accessibility, "Open local shell");
            assert_eq!(shell.y0, 41.0);
            assert!(shell.y1 - shell.y0 > 46.0);
            assert_eq!(group.y0 - shell.y1, 33.0);
            assert_eq!(group.y1 - group.y0, 28.0);
            assert_eq!(connect.x0 - group.x0, 43.0);
            assert_eq!(connect.y0 - group.y1, 1.0);
            assert_eq!(connect.y1 - connect.y0, 26.0);
            assert_eq!(select.y1 - select.y0, 28.0);
            assert!(matches!(
                click(&mut frame, center(shell), primary).0,
                Some(Action::LocalShell)
            ));
        }
        assert!(matches!(
            click(&mut frame, center(connect), primary).0,
            Some(Action::Connect(id, Kind::Terminal)) if id == profile_id
        ));

        frame(vec![egui::Event::PointerMoved(
            center(connect) + egui::vec2(1.0, 0.0),
        )]);
        let (_, tooltip) = frame(Vec::new());
        bounds(&tooltip, "SSH · alice@db.example.com:22");

        let (action, _) = click(&mut frame, center(connect), secondary);
        assert!(action.is_none());
        let (_, menu) = frame(Vec::new());
        let sftp = bounds(&menu, "Open SFTP");
        assert!(matches!(
            click(&mut frame, center(sftp), primary).0,
            Some(Action::Connect(id, Kind::Sftp)) if id == profile_id
        ));

        frame(Vec::new());
        let (tab_node, _) = accessibility
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(&format!("Switch to tab 3 {title}")))
            .unwrap();
        frame(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Focus,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: *tab_node,
                data: None,
            },
        )]);
        let (action, _) = frame(vec![egui::Event::Key {
            key: egui::Key::F10,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        }]);
        assert!(action.is_none());
        let (_, menu) = frame(Vec::new());
        let close = bounds(&menu, "Close tab");
        assert!(matches!(
            click(&mut frame, center(close), primary).0,
            Some(Action::Close(82))
        ));
        frame(Vec::new());
        assert!(click(&mut frame, center(disclosure), primary).0.is_none());
        let (_, collapsed) = frame(Vec::new());
        bounds(&collapsed, &format!("Show connections for {name}"));
    }
}

#[cfg(unix)]
#[tokio::test]
async fn moving_and_closing_tabs_preserves_the_live_session_and_other_active_tab() {
    use std::sync::Arc;
    use std::time::Duration;

    use axssh_config::config::{AppSettings, ConfigStore};
    use tokio::runtime::Handle;
    use tokio::sync::Semaphore;

    use super::super::{SavedSessions, Workspace, workspace};

    let mut settings = AppSettings::default();
    settings.terminal.local_shell = "/bin/sh".into();
    let session_tasks = tokio::sync::watch::Sender::new(());
    let (sidebar, _, _) = sidebar_with_profiles();
    let context = egui::Context::default();
    let temp = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let runtime = Handle::current();
    let (checkpoint, writer) =
        workspace::Checkpoint::new(&runtime, workspace::checkpoint_config(&config));
    let mut workspace = Workspace {
        menu: Default::default(),
        about: super::super::settings::About::fixture(&context),
        viewport_input: Default::default(),
        #[cfg(all(debug_assertions, unix))]
        dev_screenshot: None,
        locale: super::super::i18n::Localizer::new("en").unwrap().into(),
        sftp_filters: tokio::sync::watch::Sender::new(
            settings.sftp_transfer_filters.effective_patterns().into(),
        ),
        terminal_refresh: tokio::sync::watch::Sender::new(
            super::super::session::RefreshPolicy::new(&settings.appearance, true),
        ),
        settings,
        config: config.clone(),
        sidebar,
        saved_sessions: SavedSessions::new(config),
        system_detection: Default::default(),
        runtime,
        session_tasks: session_tasks.clone(),
        credential_access: Arc::new(Semaphore::new(1)),
        views: Vec::new(),
        detached: Vec::new(),
        active: None,
        tab_bar: Default::default(),
        reveal_active_tab: false,
        next_id: 1,
        checkpoint,
        workspace_files: Default::default(),
    };
    context.set_embed_viewports(false);
    for _ in 0..3 {
        workspace.open_local(&context);
    }
    workspace.select(2);
    let super::super::TabView::Terminal(terminal) = &workspace.views[1].view else {
        panic!("expected a local shell");
    };
    let terminal = std::ptr::from_ref(terminal.root());
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        workspace.detach(ui.ctx(), 2, None);
        workspace.show_detached(ui.ctx());
    });
    output.textures_delta.clear();
    assert_eq!(workspace.active, Some(3));
    assert_eq!(
        workspace.views.iter().map(|tab| tab.id).collect::<Vec<_>>(),
        [1, 3]
    );
    let child = workspace.detached[0].id;
    assert!(output.viewport_output[&child].viewport_ui_cb.is_some());
    assert_eq!(session_tasks.receiver_count(), 3);

    let mut close_input = egui::RawInput::default();
    close_input.viewports.insert(
        child,
        egui::ViewportInfo {
            events: vec![egui::ViewportEvent::Close],
            ..Default::default()
        },
    );
    let mut output = context.run_ui(close_input, |ui| {
        workspace.restore_detached_tabs(ui.ctx());
        workspace.show_detached(ui.ctx());
    });
    output.textures_delta.clear();
    assert!(workspace.detached.is_empty());
    assert!(!output.viewport_output.contains_key(&child));
    assert_eq!(workspace.active, Some(2));
    assert_eq!(workspace.views[1].id, 2);
    let super::super::TabView::Terminal(restored) = &workspace.views[1].view else {
        panic!("expected the original local shell");
    };
    assert_eq!(std::ptr::from_ref(restored.root()), terminal);
    workspace.close(1);
    assert_eq!(workspace.active, Some(2));
    assert_eq!(
        workspace.views.iter().map(|tab| tab.id).collect::<Vec<_>>(),
        [2, 3]
    );

    // A delayed action from either tab list must not target the shifted row.
    workspace.select(1);
    workspace.close(1);
    assert_eq!(workspace.active, Some(2));
    assert_eq!(workspace.views.len(), 2);
    workspace.close(2);
    assert_eq!(workspace.active, Some(3));
    workspace.close(3);
    assert_eq!(workspace.active, None);
    tokio::time::timeout(Duration::from_secs(10), session_tasks.closed())
        .await
        .unwrap();
    drop(workspace);
    writer.await.unwrap().unwrap();
}

#[test]
fn right_click_targets_the_list_group_and_server_while_connections_are_disabled() {
    for compact in [false, true] {
        let context = egui::Context::default();
        context.enable_accesskit();
        let settings = axssh_config::config::AppSettings::default();
        crate::app::configure_style(&context, &settings);
        let palette = settings.appearance.theme.dark_palette();
        let mut profile = SessionProfile::new("Database", "db.example.com", "alice");
        profile.group_name = "Production".into();
        let id = profile.id;
        let mut sidebar = Sidebar::new(&SessionStore {
            groups: vec![profile.group_name.clone()],
            sessions: vec![profile],
            ..Default::default()
        });
        sidebar.state.compact = compact;
        let mut frame = |events| {
            let mut action = None;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(520.0, 360.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    action = sidebar
                        .panel(ui, &palette, settings.workspace.sidebar_width)
                        .show(ui, |ui| sidebar.show(ui, &[], &palette, false))
                        .inner;
                },
            );
            output.textures_delta.clear();
            (action, output.platform_output.accesskit_update.unwrap())
        };
        let pos = |tree: &egui::accesskit::TreeUpdate, text: &str| {
            let node = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(text))
                .unwrap_or_else(|| panic!("missing {text}, compact={compact}"));
            let rect = node.1.bounds().unwrap();
            egui::pos2(
                ((rect.x0 + rect.x1) / 2.0) as f32,
                ((rect.y0 + rect.y1) / 2.0) as f32,
            )
        };
        let click = |frame: &mut dyn FnMut(Vec<egui::Event>) -> _, pos, button| {
            let event = |pressed| egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(pos), event(true)]);
            frame(vec![event(false)])
        };
        let (_, tree) = frame(Vec::new());
        let cases = [
            (egui::pos2(30.0, 324.0), "New Group", Management::NewGroup),
            (
                pos(&tree, "Collapse Production group"),
                "Rename Group",
                Management::RenameGroup("Production".into()),
            ),
            (
                pos(&tree, "Actions for Database"),
                "Edit Server",
                Management::EditServer(id),
            ),
        ];
        for (target, label, expected) in cases {
            let (action, _) = click(&mut frame, target, egui::PointerButton::Secondary);
            assert!(action.is_none());
            let (_, menu) = frame(Vec::new());
            let (action, _) = click(&mut frame, pos(&menu, label), egui::PointerButton::Primary);
            assert!(matches!(action, Some(Action::Manage(actual)) if actual == expected));
            frame(Vec::new());
        }
    }
}
