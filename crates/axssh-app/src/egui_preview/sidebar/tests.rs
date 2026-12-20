use super::*;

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
        link(81, 2, first, Kind::Ssh),
        link(82, 3, first, Kind::Sftp),
        link(83, 4, second, Kind::Ssh),
    ];
    let production = sidebar.groups[0].matching_servers("", &links);
    let staging = sidebar.groups[1].matching_servers("", &links);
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
        link(83, 3, second, Kind::Ssh),
    ];
    let production = sidebar.groups[0].matching_servers("", &links_after_close);
    assert_eq!(production[0].children[0].number, 2);
    assert_eq!(production[0].children[0].id, 82);
}

#[test]
fn search_includes_group_and_addresses_and_limits_a_tab_only_match() {
    let (sidebar, first, _) = sidebar_with_profiles();
    let production = &sidebar.groups[0];
    assert_eq!(production.matching_servers("production", &[]).len(), 1);
    assert_eq!(
        production.matching_servers("192.168.1.202", &[])[0]
            .server
            .profile
            .id,
        first
    );
    assert_eq!(
        production.matching_servers("192.*.1.202", &[])[0]
            .server
            .endpoint,
        "al*ce@192.*.1.202:22"
    );
    assert!(
        sidebar.groups[1]
            .matching_servers("192.*.1.202", &[])
            .is_empty()
    );

    let links = [
        Link {
            id: 1,
            number: 1,
            profile_id: first,
            title: "Database",
            kind: Kind::Ssh,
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
        let rows = production.matching_servers(query, &links);
        assert_eq!(rows[0].children.len(), 1);
        assert_eq!(rows[0].children[0].id, 3);
    }
    assert_eq!(
        production.matching_servers("database", &links)[0]
            .children
            .len(),
        2
    );
}

#[test]
fn clearing_search_restores_disclosure_in_either_mode() {
    let (mut sidebar, first, _) = sidebar_with_profiles();
    sidebar.disclosure.toggle_group("Production");
    sidebar.disclosure.toggle_server(first);
    sidebar.filter = "data".into();
    assert!(sidebar.search_disclosure.group_open("Production"));
    assert!(sidebar.search_disclosure.server_open(first));
    sidebar.search_disclosure.toggle_server(first);

    sidebar.compact = true;
    sidebar.clear_search();
    assert!(sidebar.compact());
    assert!(!sidebar.disclosure.group_open("Production"));
    assert!(!sidebar.disclosure.server_open(first));
    assert!(sidebar.search_disclosure.server_open(first));
}

#[test]
fn sidebar_tab_buttons_fit_and_route_actions_in_both_modes() {
    for compact in [false, true] {
        let context = egui::Context::default();
        context.enable_accesskit();
        let name = "Database with a long server name for testing elision";
        let profile = SessionProfile::new(name, "db.example.com", "alice");
        let profile_id = profile.id;
        let mut sidebar = Sidebar::new(&SessionStore {
            sessions: vec![profile],
            ..Default::default()
        });
        sidebar.compact = compact;
        let width = if compact {
            RAIL_WIDTH
        } else {
            f32::from(axssh_config::config::MIN_SIDEBAR_WIDTH)
        };
        let margin = if compact { 5 } else { 8 };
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
                    action = egui::Panel::left("test-sidebar")
                        .exact_size(width)
                        .frame(egui::Frame::new().inner_margin(margin))
                        .show(ui, |ui| sidebar.show(ui, &links, false))
                        .inner;
                },
            );
            output.textures_delta.clear();
            (action, output.platform_output.accesskit_update.unwrap())
        };
        let (_, accessibility) = frame(Vec::new());
        let bounds = |label: &str| {
            accessibility
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap_or_else(|| panic!("missing {label} in compact={compact}"))
                .1
                .bounds()
                .unwrap()
        };
        let select = bounds(&format!("Switch to tab 3 {title}"));
        let close = bounds(&format!("Close tab 3 {title}"));
        let connect = bounds(&format!("Connect to {name}"));
        let sftp = bounds(&format!("Open SFTP for {name}"));
        let right_edge = f64::from(width - f32::from(margin));
        assert!(select.x1 <= close.x0, "sidebar buttons overlap");
        assert!(close.x1 <= right_edge, "close button is clipped");
        assert!(connect.x1 <= sftp.x0, "server buttons overlap");
        assert!(sftp.x1 <= right_edge, "SFTP button is clipped");

        let mut click = |pos| {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            frame(vec![button(false)]).0
        };
        let center = |rect: egui::accesskit::Rect| {
            egui::pos2(
                ((rect.x0 + rect.x1) / 2.0) as f32,
                ((rect.y0 + rect.y1) / 2.0) as f32,
            )
        };
        assert!(matches!(click(center(select)), Some(Action::Activate(82))));
        assert!(matches!(click(center(close)), Some(Action::Close(82))));
    }
}

#[cfg(unix)]
#[tokio::test]
async fn closing_a_tab_by_id_preserves_the_other_active_tab() {
    use std::sync::Arc;
    use std::time::Duration;

    use axssh_config::config::AppSettings;
    use tokio::runtime::Handle;
    use tokio::sync::Semaphore;

    use super::super::{MAX_TABS, Workspace};

    let mut settings = AppSettings::default();
    settings.terminal.local_shell = "/bin/sh".into();
    let permits = Arc::new(Semaphore::new(MAX_TABS as usize));
    let (sidebar, _, _) = sidebar_with_profiles();
    let mut workspace = Workspace {
        settings,
        sidebar,
        runtime: Handle::current(),
        permits: permits.clone(),
        credential_access: Arc::new(Semaphore::new(1)),
        views: Vec::new(),
        active: None,
        reveal_active_tab: false,
        next_id: 1,
    };
    let context = egui::Context::default();
    for _ in 0..3 {
        workspace.open_local(&context);
    }
    workspace.select(2);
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
    let _all_stopped =
        tokio::time::timeout(Duration::from_secs(10), permits.acquire_many(MAX_TABS))
            .await
            .unwrap()
            .unwrap();
}
