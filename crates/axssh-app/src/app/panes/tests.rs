use axssh_config::config::AppSettings;
use eframe::egui::{Context, Event, Pos2, RawInput, pos2};

use super::*;
#[cfg(unix)]
use crate::app::Workspace;

#[test]
fn ssh_tool_dialogs_stay_with_their_pane_when_focus_changes() {
    for forwarding in [false, true] {
        check_ssh_tool_dialog_routing(forwarding);
    }
}

fn check_ssh_tool_dialog_routing(forwarding: bool) {
    use std::sync::Arc;

    use axssh_config::config::SessionProfile;
    use axssh_terminal::terminal::TerminalModel;
    use tokio::sync::Semaphore;

    use super::super::{configure_fonts, session, ssh_prompt::ConnectionPrompt};

    let context = Context::default();
    configure_fonts(&context);
    let appearance = AppSettings::default().appearance;
    let palette = appearance.theme.dark_palette();
    let profile = SessionProfile::new("Fixture", "example.invalid", "fixture");
    let (job, prompt) = session::ssh::prepare(profile, Arc::new(Semaphore::new(1))).unwrap();
    let frame = || session::Frame {
        revision: 1,
        attempt: 1,
        terminal: TerminalModel::new(80, 24, 0).snapshot(),
        links: Default::default(),
        end: None,
        notice: None,
        recovery: None,
        paste_failure: None,
        forwarding: Default::default(),
        title: None,
    };
    let (local, _, mut local_intents) = session::Session::fixture(frame());
    let (ssh, _, mut ssh_intents) = session::Session::fixture(frame());
    let mut panes = TerminalPanes::new(TerminalView::new(1, None, "Local".into(), local, None));
    assert!(panes.remote_command_target(None).is_none());
    panes.split(
        TerminalView::new(
            2,
            Some(job.profile_id()),
            "Remote".into(),
            ssh,
            Some(ConnectionPrompt::new(prompt)),
        ),
        Direction::Right,
    );
    let draw = |panes: &mut TerminalPanes| {
        let mut output = context.run_ui(RawInput::default(), |ui| {
            panes.show(ui, &appearance, &palette)
        });
        output.textures_delta.clear();
    };
    draw(&mut panes);
    let ssh_focus = context.memory(|memory| memory.focused());
    assert!(ssh_focus.is_some());
    assert_eq!(
        panes.remote_command_target(ssh_focus).map(TerminalView::id),
        Some(2)
    );
    panes.open_ssh_tool(ssh_focus, forwarding);
    assert!(panes.views[1].dialog_open());
    draw(&mut panes);
    let dialog_focus = context.memory(|memory| memory.focused());
    assert_ne!(dialog_focus, ssh_focus);
    assert!(panes.remote_command_target(dialog_focus).is_none());
    assert!(!panes.root().dialog_open());
    panes.close(2);
    assert!(!panes.dialog_open());
    assert!(panes.remote_command_target(None).is_none());
    while let Ok(intent) = local_intents.try_recv() {
        assert!(!matches!(
            intent,
            session::Intent::RemoteCommand(_) | session::Intent::Forwarding(_, _)
        ));
    }
    let mut listed = false;
    while let Ok(intent) = ssh_intents.try_recv() {
        match intent {
            session::Intent::Forwarding(super::super::forwarding::Request::List, _) => {
                assert!(forwarding && !listed);
                listed = true;
            }
            session::Intent::RemoteCommand(_) | session::Intent::Forwarding(_, _) => {
                panic!("opening a tool must not change the connection");
            }
            _ => {}
        }
    }
    assert_eq!(listed, forwarding);
}

#[test]
fn nested_split_resizes_and_collapses_without_replacing_other_panes() {
    let context = Context::default();
    let palette = AppSettings::default().appearance.theme.dark_palette();
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(805.0, 605.0));
    let mut layout = Layout::Pane(1);
    assert!(layout.split(1, 2, Direction::Right));
    assert!(layout.split(2, 3, Direction::Down));

    let frame = |layout: &mut Layout, events| {
        let mut panes = Vec::new();
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                panes.clear();
                layout.layout(ui, bounds, &palette, &mut panes);
            },
        );
        output.textures_delta.clear();
        panes
    };
    let initial = frame(&mut layout, vec![]);
    assert_eq!(
        initial,
        [
            (1, bounds.with_max_x(400.0)),
            (2, bounds.with_min_x(405.0).with_max_y(300.0)),
            (3, bounds.with_min_x(405.0).with_min_y(305.0)),
        ]
    );

    let press = pos2(402.5, 110.0);
    let end = pos2(482.5, 110.0);
    let event = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(
        &mut layout,
        vec![Event::PointerMoved(press), event(press, true)],
    );
    frame(&mut layout, vec![Event::PointerMoved(end)]);
    let resized = frame(&mut layout, vec![event(end, false)]);
    let divider_x = resized[0].1.right();
    assert!((divider_x - 480.0).abs() < 0.01);
    assert_eq!(resized[2].1.top(), 305.0);
    let saved = layout.snapshot(|id| Uuid::from_u128(id.into()));
    let mut restored = Layout::restore(&saved, &mut |id| u64::try_from(id.as_u128()).ok()).unwrap();
    for (expected, actual) in resized.iter().zip(frame(&mut restored, vec![])) {
        assert_eq!(expected.0, actual.0);
        assert!((expected.1.left() - actual.1.left()).abs() < 0.5);
        assert!((expected.1.width() - actual.1.width()).abs() < 0.5);
        assert_eq!(expected.1.top(), actual.1.top());
    }

    layout.remove(2);
    assert_eq!(
        frame(&mut layout, vec![]),
        [
            (1, bounds.with_max_x(divider_x)),
            (3, bounds.with_min_x(divider_x + 5.0)),
        ]
    );
    layout.remove(3);
    assert_eq!(frame(&mut layout, vec![]), [(1, bounds)]);
}

#[cfg(unix)]
fn workspace_fixture(
    context: &Context,
    config: axssh_config::config::ConfigStore,
) -> (Workspace, tokio::task::JoinHandle<anyhow::Result<()>>) {
    use std::sync::Arc;

    use tokio::sync::Semaphore;

    use super::super::{SavedSessions, i18n, sidebar, workspace};

    let mut settings = AppSettings::default();
    settings.terminal.local_shell = "/bin/sh".into();
    let runtime = tokio::runtime::Handle::current();
    let checkpoint_config = workspace::checkpoint_config(&config);
    let (checkpoint, writer) = workspace::Checkpoint::new(&runtime, checkpoint_config.clone());
    let mut sidebar = sidebar::Sidebar::new(&config.load().unwrap());
    sidebar.restore_state(workspace::load_sidebar_state(&checkpoint_config));
    let workspace = Workspace {
        menu: Default::default(),
        about: super::super::settings::About::fixture(context),
        viewport_input: Default::default(),
        #[cfg(all(debug_assertions, unix))]
        dev_screenshot: None,
        locale: i18n::Localizer::new("en").unwrap().into(),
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
        session_tasks: tokio::sync::watch::Sender::new(()),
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
    super::super::configure_style(context, &workspace.settings);
    (workspace, writer)
}

#[cfg(unix)]
#[tokio::test]
async fn restart_restores_sidebar_mode_and_disclosure() {
    use axssh_config::config::{
        ConfigStore, SessionProfile, SessionStore, SidebarDisclosure, SidebarState,
        write_private_file_atomically,
    };

    use super::super::workspace;

    let temp = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let mut profile = SessionProfile::new("Database", "db.example.com", "admin");
    profile.group_name = "Production".into();
    let profile_id = profile.id;
    config
        .save(&SessionStore {
            groups: vec!["Production".into(), "Staging".into()],
            sessions: vec![profile],
            ..Default::default()
        })
        .unwrap();
    let checkpoint = workspace::checkpoint_config(&config);
    let legacy_mode = checkpoint.path().with_file_name("sidebar-state");
    write_private_file_atomically(&legacy_mode, b"compact\n").unwrap();

    let collapsed = SidebarState {
        compact: true,
        disclosure: SidebarDisclosure {
            collapsed_groups: ["Production".into()].into(),
            collapsed_servers: [profile_id].into(),
        },
    };
    let context = Context::default();
    let (mut workspace, writer) = workspace_fixture(&context, config.clone());
    assert_eq!(
        *workspace.sidebar.state(),
        SidebarState {
            compact: true,
            ..Default::default()
        }
    );

    workspace.update_checkpoint(&context);
    let state_path = checkpoint.path().with_file_name("sidebar-state.json");
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while !state_path.exists() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    workspace.sidebar.restore_state(collapsed.clone());
    workspace.update_checkpoint(&context);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while workspace::load_sidebar_state(&checkpoint) != collapsed {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    drop(workspace);
    writer.await.unwrap().unwrap();

    let (mut restored, writer) = workspace_fixture(&context, config.clone());
    assert_eq!(*restored.sidebar.state(), collapsed);
    restored.sidebar.restore_state(SidebarState::default());
    drop(restored);
    writer.await.unwrap().unwrap();

    let (reopened, writer) = workspace_fixture(&context, config);
    assert_eq!(*reopened.sidebar.state(), SidebarState::default());
    drop(reopened);
    writer.await.unwrap().unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn opens_and_restores_more_than_eight_connections_to_one_server() {
    use std::time::Duration;

    use axssh_config::config::{ConfigStore, ConnectionProfile, SessionProfile, SessionStore};
    use tokio::{net::TcpListener, time::timeout};

    use super::super::{sidebar::Sidebar, workspace};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut profile = SessionProfile::new_telnet("Loopback", "127.0.0.1");
    let ConnectionProfile::Telnet(telnet) = &mut profile.connection else {
        panic!("expected a Telnet profile");
    };
    telnet.port = listener.local_addr().unwrap().port();
    let temp = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let checkpoint = workspace::checkpoint_config(&config);
    let context = Context::default();
    let mut store = SessionStore::default();
    store.upsert(profile.clone());
    config.save(&store).unwrap();

    let count = 10;
    let (mut workspace, writer) = workspace_fixture(&context, config.clone());
    workspace.sidebar = Sidebar::new(&store);
    for _ in 0..count {
        workspace.open_profile(&context, profile.clone());
    }
    assert_eq!(workspace.views.len(), count);
    let tasks = workspace.session_tasks.clone();
    let mut peers = Vec::new();
    for _ in 0..count {
        peers.push(
            timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap()
                .0,
        );
    }
    drop(workspace);
    timeout(Duration::from_secs(5), tasks.closed())
        .await
        .unwrap();
    writer.await.unwrap().unwrap();
    drop(peers);

    let snapshot = checkpoint.load_workspace().unwrap().unwrap();
    let (mut workspace, writer) = workspace_fixture(&context, config);
    workspace.sidebar = Sidebar::new(&store);
    workspace.restore_workspace(&context, snapshot);
    assert_eq!(workspace.views.len(), count);
    let tasks = workspace.session_tasks.clone();
    let mut peers = Vec::new();
    for _ in 0..count {
        peers.push(
            timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap()
                .0,
        );
    }
    drop(workspace);
    timeout(Duration::from_secs(5), tasks.closed())
        .await
        .unwrap();
    writer.await.unwrap().unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn switching_tabs_paints_the_selection_and_terminal_in_the_same_frame() {
    use axssh_config::config::{ConfigStore, SessionProfile, SessionStore};
    use axssh_terminal::terminal::TerminalModel;
    use eframe::App;

    use super::super::{Session, TabView, configure_fonts, session, sidebar::Sidebar};

    let temp = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let context = Context::default();
    context.enable_accesskit();
    configure_fonts(&context);
    let (mut workspace, writer) = workspace_fixture(&context, config);
    let profiles = ["First terminal", "Second terminal"]
        .map(|name| SessionProfile::new(name, "example.invalid", "fixture"));
    workspace.sidebar = Sidebar::new(&SessionStore {
        sessions: profiles.to_vec(),
        ..Default::default()
    });
    let snapshot = |revision, text: &str| {
        let mut terminal = TerminalModel::new(40, 3, 10);
        terminal.process(text.as_bytes());
        session::Frame {
            revision,
            attempt: 1,
            terminal: terminal.snapshot(),
            links: Default::default(),
            end: None,
            notice: None,
            recovery: None,
            paste_failure: None,
            forwarding: Default::default(),
            title: None,
        }
    };
    let mut sessions = Vec::new();
    for (index, profile) in profiles.iter().enumerate() {
        let (session, updates, input) = Session::fixture(snapshot(1, "INITIAL CONTENT"));
        let view = TerminalView::new(
            index as u64 + 1,
            Some(profile.id),
            profile.name.clone(),
            session,
            None,
        );
        workspace.add_tab(
            TabView::Terminal(TerminalPanes::new(view)),
            Some(profile.id),
            None,
        );
        sessions.push((updates, input));
    }
    workspace.select(1);
    let mut eframe = eframe::Frame::_new_kittest();
    let mut render = |events| {
        context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0))),
                events,
                ..Default::default()
            },
            |ui| workspace.ui(ui, &mut eframe),
        )
    };
    let node = |output: &egui::FullOutput, label: &str| {
        output
            .platform_output
            .accesskit_update
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label) && node.toggled().is_some())
            .map(|(id, node)| (*id, node.toggled()))
            .unwrap_or_else(|| panic!("missing {label}"))
    };
    let click = |target_node| {
        vec![Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node,
                data: None,
            },
        )]
    };
    let mut output = render(vec![]);
    output.textures_delta.clear();
    let second = node(&output, "Second terminal").0;
    let first_sidebar = node(&output, "Switch to tab 1 First terminal").0;
    for (target, index, content) in [(second, 1, "β"), (first_sidebar, 0, "α")] {
        // This fixture has no worker. Switching must use the published snapshot.
        sessions[index]
            .0
            .send_replace(Some(std::sync::Arc::new(snapshot(2, content))));
        let mut output = render(click(target));
        output.textures_delta.clear();
        for (tab, profile) in profiles.iter().enumerate() {
            let selected = Some(if tab == index {
                egui::accesskit::Toggled::True
            } else {
                egui::accesskit::Toggled::False
            });
            assert_eq!(node(&output, &profile.name).1, selected);
            let label = format!("Switch to tab {} {}", tab + 1, profile.name);
            assert_eq!(node(&output, &label).1, selected);
        }
        assert!(output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == content)
        }));
    }
    drop(workspace);
    writer.await.unwrap().unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn splitting_and_closing_a_pane_keeps_the_original_terminal_tab() {
    use std::time::Duration;

    use axssh_config::config::ConfigStore;

    use super::super::{TabView, menu::Command};

    let temp = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let context = Context::default();
    context.enable_accesskit();
    let (mut workspace, writer) = workspace_fixture(&context, config);
    let session_tasks = workspace.session_tasks.clone();
    let appearance = workspace.settings.appearance.clone();
    let palette = appearance.theme.dark_palette();
    workspace.open_local(&context);
    workspace.activate_menu_command(&context, None, Command::SplitRight);
    assert_eq!(workspace.views.len(), 1);
    assert_eq!(workspace.active, Some(1));
    assert_eq!(session_tasks.receiver_count(), 2);

    let mut output = context.run_ui(RawInput::default(), |ui| {
        workspace.activate_menu_command(ui.ctx(), None, Command::DetachTab);
        workspace.show_detached(ui.ctx());
    });
    output.textures_delta.clear();
    assert!(workspace.views.is_empty());
    let child = workspace.detached[0].id;
    let child_output = &output.viewport_output[&child];
    assert_eq!(child_output.builder.inner_size, Some(vec2(1180.0, 740.0)));
    #[cfg(target_os = "macos")]
    {
        assert_eq!(child_output.builder.fullsize_content_view, Some(true));
        assert_eq!(child_output.builder.titlebar_shown, Some(false));
        assert_eq!(child_output.builder.title_shown, Some(false));
    }
    assert!(
        child_output
            .commands
            .contains(&egui::ViewportCommand::Focus)
    );
    let draw_child = child_output.viewport_ui_cb.clone().unwrap();
    let child_frame = |focused, events| {
        let mut input = RawInput {
            viewport_id: child,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0))),
            focused,
            events,
            ..Default::default()
        };
        input.viewports.insert(
            child,
            egui::ViewportInfo {
                parent: Some(egui::ViewportId::ROOT),
                focused: Some(focused),
                ..Default::default()
            },
        );
        let mut focus = None;
        let mut output = context.run_ui(input, |ui| {
            draw_child(ui);
            focus = ui.memory(|memory| memory.focused());
        });
        output.textures_delta.clear();
        (focus, output.platform_output.accesskit_update)
    };
    assert_eq!(child_frame(false, vec![]).0, None);
    assert!(child_frame(true, vec![]).0.is_some());

    let binding = Command::Settings
        .shortcut(&workspace.settings.shortcuts)
        .unwrap();
    child_frame(
        true,
        vec![Event::Key {
            key: binding.logical_key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: binding.modifiers,
        }],
    );
    let output = context.run_ui(RawInput::default(), |ui| {
        workspace.open_settings_from_detached(ui.ctx());
        workspace.show_detached(ui.ctx());
    });
    assert!(matches!(workspace.views[0].view, TabView::Settings(_)));
    assert_eq!(workspace.active, Some(workspace.views[0].id));
    assert_eq!(workspace.detached[0].id, child);
    assert_eq!(
        output.viewport_output[&egui::ViewportId::ROOT].commands,
        [
            egui::ViewportCommand::Minimized(false),
            egui::ViewportCommand::Focus
        ]
    );
    workspace.close(workspace.views[0].id);

    let locale = super::super::i18n::Localizer::current(&context);
    let label = locale.text("tab-return");
    let return_button = child_frame(true, vec![])
        .1
        .expect("detached window accessibility tree")
        .nodes
        .into_iter()
        .find(|(_, node)| {
            node.role() == egui::accesskit::Role::Button && node.label() == Some(label.as_ref())
        })
        .and_then(|(_, node)| node.bounds())
        .expect("return button bounds");
    let button = pos2(
        ((return_button.x0 + return_button.x1) / 2.0) as f32,
        ((return_button.y0 + return_button.y1) / 2.0) as f32,
    );
    let press = |pressed| Event::PointerButton {
        pos: button,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    child_frame(true, vec![Event::PointerMoved(button), press(true)]);
    child_frame(true, vec![press(false)]);

    let mut output = context.run_ui(RawInput::default(), |ui| {
        workspace.restore_detached_tabs(ui.ctx());
        workspace.show_detached(ui.ctx());
    });
    output.textures_delta.clear();
    assert!(workspace.detached.is_empty());
    assert_eq!(workspace.active, Some(1));
    assert_eq!(session_tasks.receiver_count(), 2);
    assert_eq!(
        output.viewport_output[&egui::ViewportId::ROOT].commands,
        [
            egui::ViewportCommand::Minimized(false),
            egui::ViewportCommand::Focus
        ]
    );

    let TabView::Terminal(panes) = &mut workspace.views[0].view else {
        panic!("expected a terminal tab");
    };
    let frame = |panes: &mut TerminalPanes| {
        let mut output = context.run_ui(RawInput::default(), |ui| {
            panes.show(ui, &appearance, &palette)
        });
        output.textures_delta.clear();
        panes
            .target(context.memory(|memory| memory.focused()))
            .map(TerminalView::id)
    };
    assert_eq!(frame(panes), Some(2));
    panes.close(2);
    assert_eq!(frame(panes), Some(1));
    assert_eq!(panes.root().id(), 1);
    tokio::time::timeout(Duration::from_secs(5), async {
        while session_tasks.receiver_count() != 1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("only the closed pane should stop its worker");
    drop(workspace);
    writer.await.unwrap().unwrap();
    let saved = super::super::workspace::checkpoint_config(&ConfigStore::new(
        temp.path().join("sessions.json"),
    ))
    .load_workspace()
    .unwrap()
    .unwrap();
    assert_eq!(saved.tabs.len(), 1);
    assert_eq!(saved.active_tab_id, Some(saved.tabs[0].id));
}

#[cfg(unix)]
#[tokio::test]
async fn close_tab_shortcut_disconnects_a_detached_tab() {
    use std::time::Duration;

    use axssh_config::config::ConfigStore;

    use super::super::menu::Command;

    let temp = tempfile::tempdir().unwrap();
    let context = Context::default();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let (mut workspace, writer) = workspace_fixture(&context, config);
    let session_tasks = workspace.session_tasks.clone();
    workspace.open_local(&context);
    let mut output = context.run_ui(RawInput::default(), |ui| {
        workspace.activate_menu_command(ui.ctx(), None, Command::DetachTab);
        workspace.show_detached(ui.ctx());
    });
    output.textures_delta.clear();
    let child = workspace.detached[0].id;
    let draw_child = output.viewport_output[&child]
        .viewport_ui_cb
        .clone()
        .unwrap();
    let shortcut = Command::CloseTab
        .shortcut(&workspace.settings.shortcuts)
        .unwrap();
    let mut input = RawInput {
        viewport_id: child,
        events: vec![Event::Key {
            key: shortcut.logical_key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: shortcut.modifiers,
        }],
        ..Default::default()
    };
    input.viewports.insert(
        child,
        egui::ViewportInfo {
            parent: Some(egui::ViewportId::ROOT),
            focused: Some(true),
            ..Default::default()
        },
    );
    let mut output = context.run_ui(input, |ui| draw_child(ui));
    output.textures_delta.clear();
    workspace.restore_detached_tabs(&context);
    assert!(workspace.detached.is_empty());
    assert!(workspace.views.is_empty());
    assert_eq!(workspace.active, None);
    tokio::time::timeout(Duration::from_secs(5), session_tasks.closed())
        .await
        .expect("closing the detached tab should stop its worker");
    drop(workspace);
    writer.await.unwrap().unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn shell_exit_closes_its_pane_tab_or_detached_window() {
    use std::sync::Arc;

    use axssh_config::config::ConfigStore;
    use axssh_terminal::terminal::TerminalModel;
    use eframe::App;

    use super::super::{TabView, session};

    let dir = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(dir.path().join("sessions.json"));
    let context = Context::default();
    let (mut workspace, writer) = workspace_fixture(&context, config);
    let frame = |end| session::Frame {
        revision: 1,
        attempt: 1,
        terminal: TerminalModel::new(80, 24, 0).snapshot(),
        links: Default::default(),
        end,
        notice: None,
        recovery: None,
        paste_failure: None,
        forwarding: Default::default(),
        title: None,
    };
    let terminal = |id| {
        let (session, frames, _input) = session::Session::fixture(frame(None));
        (
            TerminalView::new(id, None, "Shell".into(), session, None),
            frames,
        )
    };
    let (root, root_frames) = terminal(1);
    let (split, split_frames) = terminal(2);
    let (other, other_frames) = terminal(3);
    let mut panes = TerminalPanes::new(root);
    panes.split(split, Direction::Right);
    workspace.add_tab(TabView::Terminal(panes), None, None);
    let first_tab = workspace.active.unwrap();
    workspace.add_tab(TabView::Terminal(TerminalPanes::new(other)), None, None);
    let second_tab = workspace.active.unwrap();

    let run = |workspace: &mut Workspace| {
        let mut output = context.run_ui(RawInput::default(), |ui| {
            workspace.logic(ui.ctx(), &mut eframe::Frame::_new_kittest());
            workspace.show_detached(ui.ctx());
        });
        output.textures_delta.clear();
        output
    };
    let exited = Some(session::End::ShellExited);
    root_frames.send_replace(Some(Arc::new(frame(exited))));
    split_frames.send_replace(Some(Arc::new(frame(Some(session::End::Disconnected)))));
    run(&mut workspace);
    let TabView::Terminal(panes) = &workspace.views[0].view else {
        panic!("expected surviving split");
    };
    assert_eq!(panes.views.len(), 1);
    assert_eq!(panes.root().id(), 2);
    assert!(matches!(panes.layout, Layout::Pane(2)));
    assert_eq!(workspace.active, Some(second_tab));

    workspace.detach(&context, first_tab, None);
    let window = workspace.detached[0].id;
    assert!(
        run(&mut workspace).viewport_output[&window]
            .viewport_ui_cb
            .is_some()
    );
    split_frames.send_replace(Some(Arc::new(frame(exited))));
    let output = run(&mut workspace);
    assert!(workspace.detached.is_empty());
    assert!(!output.viewport_output.contains_key(&window));
    assert_eq!(workspace.views.len(), 1);
    assert_eq!(workspace.active, Some(second_tab));

    other_frames.send_replace(Some(Arc::new(frame(exited))));
    let output = run(&mut workspace);
    assert!(workspace.views.is_empty());
    assert_eq!(workspace.active, None);
    assert!(
        !output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::Close)
    );
    drop(workspace);
    writer.await.unwrap().unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn checkpoint_reopens_ordered_tabs_and_detached_windows_with_saved_pane_focus() {
    use axssh_config::config::{ConfigStore, PaneNodeSnapshot, WindowPlacement};

    use super::super::{TabView, menu::Command, settings::Page, workspace};

    let temp = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let context = Context::default();
    let (mut workspace, writer) = workspace_fixture(&context, config.clone());
    workspace.open_settings(&context, Page::General);
    workspace.open_local(&context);
    workspace.activate_menu_command(&context, None, Command::SplitRight);
    let active = workspace.active.unwrap();
    let TabView::Terminal(panes) = &mut workspace.active_tab_mut().unwrap().view else {
        panic!("expected a terminal tab");
    };
    panes.focused = panes.root().id();
    let Layout::Split { ratio, .. } = &mut panes.layout else {
        panic!("expected a split");
    };
    *ratio = 0.64;

    workspace.open_local(&context);
    workspace.detach(&context, workspace.active.unwrap(), None);
    workspace.select(active);
    workspace.open_forwarding_manager(&context);
    let manager = workspace.active.unwrap();
    assert!(matches!(
        workspace.active_tab().unwrap().view,
        TabView::Forwarding(_)
    ));
    workspace.open_forwarding_manager(&context);
    assert_eq!(workspace.active, Some(manager));
    assert_eq!(workspace.views.len(), 3);
    drop(workspace);
    writer.await.unwrap().unwrap();

    let snapshot = workspace::load_checkpoint(&workspace::checkpoint_config(&config)).unwrap();
    assert_eq!(snapshot.windows.len(), 2);
    let main = &snapshot.windows[0];
    assert_eq!(main.focused_tab_id, main.active_tab_id);
    assert!(matches!(
        main.panes.as_slice(),
        [PaneNodeSnapshot::Split {
            ratio_milli: 640,
            ..
        }]
    ));
    let placement = WindowPlacement {
        width: 960,
        height: 620,
        position: None,
        maximized: true,
    };
    let mut snapshot = snapshot;
    snapshot.windows[1].placement = Some(placement);
    let context = Context::default();
    let (mut restored, writer) = workspace_fixture(&context, config);
    restored.restore_workspace(&context, snapshot);
    assert_eq!(restored.views.len(), 2);
    assert!(matches!(restored.views[0].view, TabView::Settings(_)));
    assert_eq!(restored.active, Some(restored.views[1].id));
    assert_eq!(restored.detached.len(), 1);
    assert_eq!(
        restored.detached[0].with_workspace_tab(|_, placement| placement),
        Some(Some(placement))
    );
    let appearance = restored.settings.appearance.clone();
    let palette = appearance.theme.dark_palette();
    let TabView::Terminal(panes) = &mut restored.views[1].view else {
        panic!("expected a terminal tab");
    };
    assert!(matches!(&panes.layout, Layout::Split { ratio, .. } if *ratio == 0.64));
    let mut output = context.run_ui(RawInput::default(), |ui| {
        panes.show(ui, &appearance, &palette)
    });
    output.textures_delta.clear();
    let focused = panes.target(context.memory(|memory| memory.focused()));
    assert_eq!(focused.map(TerminalView::id), Some(panes.root().id()));
    drop(restored);
    writer.await.unwrap().unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn server_editors_reuse_tabs_and_save_only_the_originating_draft() {
    use std::time::Duration;

    use axssh_config::config::{ConfigStore, SessionProfile, SessionStore};

    use super::super::{TabView, menu::Command, saved_sessions::EditorAction, sidebar::Management};

    let temp = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(temp.path().join("sessions.json"));
    let profile = SessionProfile::new("Database", "db.example.test", "alice");
    let mut store = SessionStore::default();
    store.upsert(profile.clone());
    config.save(&store).unwrap();
    let context = Context::default();
    let (mut workspace, writer) = workspace_fixture(&context, config.clone());
    workspace.sidebar = super::super::sidebar::Sidebar::new(&store);
    let running = workspace.session_tasks.receiver_count();

    workspace.activate_menu_command(&context, None, Command::NewServer);
    let new = workspace.active.unwrap();
    workspace.manage_saved_session(&context, Management::EditServer(profile.id));
    let edit = workspace.active.unwrap();
    assert_ne!(edit, new);
    workspace.manage_saved_session(&context, Management::EditServer(profile.id));
    assert_eq!(workspace.active, Some(edit));
    workspace.manage_saved_session(&context, Management::NewServer(String::new()));
    assert_eq!(workspace.active, Some(new));
    assert_eq!(workspace.views.len(), 2);
    assert!(
        workspace
            .views
            .iter()
            .all(|tab| { matches!(tab.view, TabView::ProfileEditor(_)) && !tab.can_detach() })
    );
    assert_eq!(workspace.session_tasks.receiver_count(), running);

    workspace.profile_editor_action(&context, new, EditorAction::Confirm { connect: false });
    assert!(!workspace.saved_sessions.editor_busy(new));
    workspace.profile_editor_action(&context, edit, EditorAction::Confirm { connect: false });
    assert!(workspace.saved_sessions.editor_busy(edit));
    workspace.close(edit);
    assert_eq!(workspace.views.len(), 2);

    tokio::time::timeout(Duration::from_secs(5), async {
        while workspace.saved_sessions.editor_busy(edit) {
            workspace.poll_saved_sessions(&context);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(workspace.views.len(), 1);
    assert_eq!(workspace.active, Some(new));
    assert_eq!(config.load().unwrap().sessions, vec![profile]);
    workspace.profile_editor_action(&context, new, EditorAction::Cancel);
    assert!(workspace.views.is_empty());
    drop(workspace);
    writer.await.unwrap().unwrap();
}
