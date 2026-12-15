use super::*;
use i_slint_core::accessibility::{AccessibilityAction, AccessibleStringProperty};
use i_slint_core::item_tree::ItemRc;
use i_slint_core::lengths::LogicalPoint;
use i_slint_core::window::WindowInner;
use slint::platform::Key;
use std::ops::ControlFlow;

fn action(harness: &LayoutTestHarness, label: &str) -> Option<ItemRc> {
    ItemRc::new_root(WindowInner::from_pub(harness.ui.window()).component()).visit_descendants(
        |item| {
            if item.is_visible()
                && item
                    .accessible_string_property(AccessibleStringProperty::Label)
                    .as_deref()
                    == Some(label)
            {
                return ControlFlow::Break(item.clone());
            }
            ControlFlow::Continue(())
        },
    )
}

fn click(harness: &LayoutTestHarness, label: &str) {
    let item = action(harness, label).unwrap_or_else(|| panic!("missing action: {label}"));
    let size = item.geometry().size;
    let point = item.map_to_window(LogicalPoint::new(size.width / 2.0, size.height / 2.0));
    harness.click(slint::LogicalPosition::new(point.x, point.y));
}

fn sessions() -> SessionStore {
    let mut production = SessionProfile::new("Production server", "prod.example", "fixture");
    production.group_name = "Production".into();
    SessionStore {
        sessions: vec![
            production,
            SessionProfile::new("Ungrouped server", "other.example", "fixture"),
        ],
        ..Default::default()
    }
}

#[test]
fn server_connection_arrow_and_row_have_distinct_actions_and_titles_are_searchable() {
    std::thread::spawn(|| {
        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        let mut store = sessions();
        store.sessions[1].group_name = "Production".into();
        store.sessions[1].name = "Zebra server".into();
        let profile = store.sessions[0].id.to_string();
        let other = store.sessions[1].id.to_string();
        let activated = Rc::new(std::cell::RefCell::new(Vec::new()));
        let received = activated.clone();
        ui.on_activate_tab(move |id| received.borrow_mut().push(id.to_string()));
        let connected = Rc::new(std::cell::RefCell::new(Vec::new()));
        let received = connected.clone();
        ui.on_connect_session(move |id| received.borrow_mut().push(id.to_string()));
        ui.set_sidebar_width(220);
        let tab = |server: &str, id: &str, title: &str| WorkspaceTabRow {
            profile_id: server.into(),
            id: id.into(),
            title: title.into(),
            kind: "terminal".into(),
            ..Default::default()
        };
        let tabs = vec![
            tab(&profile, "first", "Build log"),
            tab(&profile, "second", "Build log"),
            tab(&other, "third", "Database"),
        ];
        let update = |query: &str| {
            apply_session_group_rows(
                ui,
                session_group_rows_with_tabs(
                    &store,
                    query,
                    &HashMap::new(),
                    ui.get_workspace_tabs().iter(),
                ),
            );
            ui.set_session_filter(query.into());
            harness.settle();
        };
        workspace::apply_workspace_tab_rows(ui, tabs.clone());
        ui.show().unwrap();
        harness.window.set_size(slint::PhysicalSize::new(1180, 740));
        update("");
        click(&harness, "Expand Production group");

        let bounds = |label: &str| {
            let item = action(&harness, label).unwrap_or_else(|| panic!("missing {label}"));
            (
                item.map_to_window(LogicalPoint::new(0.0, 0.0)),
                item.geometry().size,
            )
        };
        let (arrow, arrow_size) = bounds("Open connections for Production server");
        let (server, server_size) = bounds("Connect to Production server");
        let (first, first_size) = bounds("#1  Build log");
        let (second, second_size) = bounds("#2  Build log");
        let (next_server, _) = bounds("Connect to Zebra server");
        assert_eq!(arrow.y, server.y);
        assert!(
            arrow.x + arrow_size.width <= server.x,
            "arrow {arrow:?} {arrow_size:?}, server {server:?} {server_size:?}"
        );
        assert!(server.y + server_size.height <= first.y);
        assert!(first.y + first_size.height <= second.y);
        assert!(second.y + second_size.height <= next_server.y);

        click(&harness, "Open connections for Production server");
        assert!(action(&harness, "#2  Build log").is_none());
        assert!(action(&harness, "#3  Database").is_some());
        assert!(bounds("Connect to Zebra server").0.y < next_server.y);
        assert!(connected.borrow().is_empty());
        harness.press_key(Key::Space);
        click(&harness, "#2  Build log");
        assert_eq!(*activated.borrow(), ["second"]);
        click(&harness, "Connect to Production server");
        assert_eq!(
            connected.borrow().as_slice(),
            std::slice::from_ref(&profile)
        );

        click(&harness, "Open connections for Zebra server");
        assert!(action(&harness, "#3  Database").is_none());
        update("dAtAbAsE");
        assert!(action(&harness, "Connect to Production server").is_none());
        assert!(action(&harness, "Connect to Zebra server").is_some());
        click(&harness, "#3  Database");
        assert_eq!(*activated.borrow(), ["second", "third"]);

        let mut renamed = tabs;
        renamed[2].title = "Database log".into();
        assert!(workspace::apply_workspace_tab_rows(ui, renamed));
        update("database");
        assert!(action(&harness, "#3  Database log").is_some());
        assert!(workspace::apply_workspace_tab_rows(ui, vec![]));
        update("database");
        assert!(action(&harness, "Connect to Zebra server").is_none());
        assert_eq!(*connected.borrow(), [profile]);
        ui.hide().unwrap();
    })
    .join()
    .unwrap();
}

#[test]
fn group_rename_accepts_typing_and_enter_without_clicking_the_input() {
    std::thread::spawn(|| {
        use slint::platform::WindowEvent;

        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        let submitted = Rc::new(std::cell::RefCell::new(Vec::new()));
        let requests = submitted.clone();
        ui.on_manage_session_action(move |action, target, value| {
            requests.borrow_mut().push((action, target, value));
        });
        ui.set_sessions(ModelRc::new(VecModel::from(session_group_rows(
            &sessions(),
            "",
            &HashMap::new(),
        ))));
        ui.show().unwrap();
        harness.window.set_size(slint::PhysicalSize::new(1180, 740));
        harness.settle();

        for (group_row, key) in [
            ("Expand Production group", Key::Escape),
            ("Collapse Production group", Key::Return),
        ] {
            click(&harness, group_row);
            harness.press_key(Key::Menu);
            let window = WindowInner::from_pub(ui.window());
            let popup = window
                .active_popups()
                .last()
                .expect("group context menu")
                .component
                .clone();
            let rename = ItemRc::new_root(popup)
                .visit_descendants(|item| {
                    if item.downcast::<i_slint_core::items::FocusScope>().is_some()
                        && item
                            .accessible_string_property(AccessibleStringProperty::Label)
                            .as_deref()
                            == Some("Rename Group")
                    {
                        return ControlFlow::Break(item.clone());
                    }
                    ControlFlow::Continue(())
                })
                .expect("rename group action");
            rename.accessible_action(&AccessibilityAction::Default);
            harness.settle();
            assert!(ui.get_modal_open());
            assert!(action(&harness, "Group name").is_some());
            ui.window().dispatch_event(WindowEvent::KeyPressed {
                text: "Production EU".into(),
            });
            ui.window().dispatch_event(WindowEvent::KeyReleased {
                text: "Production EU".into(),
            });
            harness.press_key(key);
            assert!(!ui.get_modal_open());
            if key == Key::Escape {
                assert!(submitted.borrow().is_empty());
            }
        }

        assert_eq!(
            submitted.borrow().as_slice(),
            &[(
                "rename-group".into(),
                "Production".into(),
                "Production EU".into()
            )]
        );
        ui.hide().unwrap();
    })
    .join()
    .expect("group rename keyboard focus");
}

#[test]
fn expanding_sidebar_focuses_search_from_button_and_shortcut() {
    std::thread::spawn(|| {
        use slint::platform::WindowEvent;

        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        let search = Rc::new(std::cell::RefCell::new(SharedString::default()));
        let query = search.clone();
        ui.on_session_filter_changed(move |text| *query.borrow_mut() = text);
        ui.set_apple_platform(cfg!(target_os = "macos"));
        apply_settings_to_component(ui, &AppSettings::default());
        ui.show().unwrap();
        harness.window.set_size(slint::PhysicalSize::new(1180, 740));
        harness.settle();

        for (by_shortcut, text, expected) in
            [(false, "prod", "prod"), (true, "uction", "production")]
        {
            click(&harness, "Collapse session sidebar");
            assert!(action(&harness, "Search connections").is_none());
            if by_shortcut {
                let window = ui.window();
                window.dispatch_event(WindowEvent::KeyPressed {
                    text: Key::Control.into(),
                });
                window.dispatch_event(WindowEvent::KeyPressed { text: "s".into() });
                window.dispatch_event(WindowEvent::KeyReleased { text: "s".into() });
                window.dispatch_event(WindowEvent::KeyReleased {
                    text: Key::Control.into(),
                });
            } else {
                click(&harness, "Expand session sidebar");
            }
            assert!(action(&harness, "Search connections").is_some());
            harness.press_key(Key::End);
            ui.window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.into() });
            ui.window()
                .dispatch_event(WindowEvent::KeyReleased { text: text.into() });
            assert_eq!(search.borrow().as_str(), expected);
        }
        ui.hide().unwrap();
    })
    .join()
    .expect("sidebar search keyboard focus");
}

#[test]
fn saved_connection_picker_focuses_search_and_filters_its_own_list() {
    std::thread::spawn(|| {
        use slint::platform::WindowEvent;

        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        let options = connection_option_rows(&sessions(), &HashMap::new());
        let production = options[0].id.clone();
        let production_label = format!("{}, {}", options[0].name, options[0].endpoint);
        let other_label = format!("{}, {}", options[1].name, options[1].endpoint);
        ui.set_connection_options(ModelRc::new(VecModel::from(options)));
        ui.on_filter_connection_options(filter_connection_options);
        let connected = Rc::new(std::cell::RefCell::new(None));
        let received = connected.clone();
        ui.on_connect_session(move |id| *received.borrow_mut() = Some(id));
        ui.show().unwrap();
        harness.window.set_size(slint::PhysicalSize::new(1180, 740));
        harness.settle();

        for (text, key) in [
            ("missing", Key::Escape),
            ("DUCTION", Key::Escape),
            ("PROD.EXAMPLE", Key::Return),
        ] {
            click(&harness, "Open saved connection");
            assert!(action(&harness, &production_label).is_some());
            assert!(action(&harness, &other_label).is_some());
            ui.window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.into() });
            ui.window()
                .dispatch_event(WindowEvent::KeyReleased { text: text.into() });
            harness.settle();
            assert_eq!(
                action(&harness, &production_label).is_some(),
                text != "missing"
            );
            assert!(action(&harness, &other_label).is_none());
            assert!(ui.get_session_filter().is_empty());

            harness.press_key(key);
            assert!(action(&harness, "Saved connections").is_none());
            if key == Key::Escape {
                assert!(connected.borrow().is_none());
            }
        }
        assert_eq!(*connected.borrow(), Some(production));
        ui.hide().unwrap();
    })
    .join()
    .expect("saved connection search keyboard focus");
}

#[test]
fn sidebar_modes_keep_each_groups_disclosure_through_clicks_keys_and_refreshes() {
    std::thread::spawn(|| {
        let harness = LayoutTestHarness::new();
        let sessions = sessions();
        harness
            .ui
            .set_sessions(ModelRc::new(VecModel::from(session_group_rows(
                &sessions,
                "",
                &HashMap::new(),
            ))));
        harness.ui.show().unwrap();
        harness.window.set_size(slint::PhysicalSize::new(1180, 740));
        harness.settle();

        assert!(action(&harness, "Expand Production group").is_some());
        click(&harness, "Collapse session sidebar");
        assert!(
            action(&harness, "Expand Production group").is_some(),
            "switching to the rail must keep the default collapsed group"
        );
        assert!(action(&harness, "Connect to Production server").is_none());
        click(&harness, "Expand Production group");
        assert!(action(&harness, "Connect to Production server").is_some());
        assert!(action(&harness, "Connect to Ungrouped server").is_none());

        click(&harness, "Expand session sidebar");
        assert!(action(&harness, "Collapse Production group").is_some());
        assert!(action(&harness, "Connect to Production server").is_some());
        click(&harness, "Collapse Production group");
        harness.press_key(Key::Return);
        assert!(action(&harness, "Connect to Production server").is_some());
        harness.press_key(Key::Space);
        assert!(action(&harness, "Connect to Production server").is_none());
        click(&harness, "Collapse session sidebar");
        assert!(action(&harness, "Expand Production group").is_some());
        click(&harness, "Expand Production group");
        harness.press_key(Key::Space);
        assert!(action(&harness, "Connect to Production server").is_none());
        harness.press_key(Key::Return);
        assert!(action(&harness, "Connect to Production server").is_some());
        click(&harness, "Expand Ungrouped group");

        let releases = HashMap::from([(sessions.sessions[0].id, "Ubuntu 24.04 LTS".into())]);
        assert!(update_session_group_model(
            &harness.ui.get_sessions(),
            &session_group_rows(&sessions, "", &releases),
        ));
        harness.settle();
        click(&harness, "Expand session sidebar");
        assert!(action(&harness, "Connect to Production server").is_some());
        assert!(action(&harness, "Connect to Ungrouped server").is_some());
        harness.ui.hide().unwrap();
    })
    .join()
    .expect("sidebar disclosure regression");
}

#[test]
fn searching_expands_groups_and_sidebar_switches_keep_manual_disclosure() {
    std::thread::spawn(|| {
        let harness = LayoutTestHarness::new();
        harness
            .ui
            .set_sessions(ModelRc::new(VecModel::from(session_group_rows(
                &sessions(),
                "",
                &HashMap::new(),
            ))));
        harness.ui.show().unwrap();
        harness.window.set_size(slint::PhysicalSize::new(1180, 740));
        harness.settle();
        harness.ui.set_session_filter("server".into());
        harness.settle();
        assert!(action(&harness, "Connect to Production server").is_some());
        assert!(action(&harness, "Connect to Ungrouped server").is_some());
        click(&harness, "Collapse Production group");
        click(&harness, "Collapse session sidebar");
        assert!(action(&harness, "Expand Production group").is_some());
        assert!(action(&harness, "Connect to Production server").is_none());
        assert!(action(&harness, "Connect to Ungrouped server").is_some());
        click(&harness, "Expand session sidebar");
        assert!(action(&harness, "Expand Production group").is_some());
        harness.ui.set_session_filter("prod".into());
        harness.settle();
        assert!(action(&harness, "Connect to Production server").is_some());
        harness.ui.hide().unwrap();
    })
    .join()
    .expect("search disclosure regression");
}
