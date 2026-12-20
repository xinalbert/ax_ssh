//! Drive generated callbacks into the production controller on an isolated UI thread.

use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, WindowAdapter};
use tokio::time::timeout;

mod credential_access;
mod terminal_fonts;
mod terminal_wheel;

type UiEvent = Box<dyn FnOnce() + Send>;

fn isolated(test_name: &str, operation: impl FnOnce() + Send + 'static) {
    let full_name = format!("app::behavior_tests::{test_name}");
    if std::env::var("AXSSH_CALLBACK_TEST_CHILD").ok().as_deref() == Some(test_name) {
        std::thread::spawn(operation)
            .join()
            .expect("isolated UI thread");
        return;
    }
    // Slint's process-wide event-loop proxy must not point at a different
    // concurrent test's UI thread. Child processes also retain LLVM profiles.
    let output = std::process::Command::new(std::env::current_exe().expect("test executable"))
        .env("AXSSH_CALLBACK_TEST_CHILD", test_name)
        .args([full_name.as_str(), "--exact", "--nocapture"])
        .output()
        .expect("isolated controller test process");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

struct UiProxy(std::sync::mpsc::SyncSender<UiEvent>);
impl EventLoopProxy for UiProxy {
    fn quit_event_loop(&self) -> std::result::Result<(), slint::EventLoopError> {
        Ok(())
    }
    fn invoke_from_event_loop(
        &self,
        event: UiEvent,
    ) -> std::result::Result<(), slint::EventLoopError> {
        self.0
            .try_send(event)
            .map_err(|_| slint::EventLoopError::EventLoopTerminated)
    }
}

struct HeadlessPlatform(
    Rc<MinimalSoftwareWindow>,
    std::sync::mpsc::SyncSender<UiEvent>,
);
impl Platform for HeadlessPlatform {
    fn create_window_adapter(
        &self,
    ) -> std::result::Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(UiProxy(self.1.clone())))
    }
}

struct Harness {
    ui: AppWindow,
    window: Rc<MinimalSoftwareWindow>,
    state: Arc<Mutex<AppState>>,
    router: WindowRouter,
    font_registry: Arc<Mutex<FontRegistry>>,
    _runtime: Runtime,
    profile: SessionProfile,
    directory: PathBuf,
    events: std::sync::mpsc::Receiver<UiEvent>,
}

impl Harness {
    fn new() -> Self {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        let (sender, events) = std::sync::mpsc::sync_channel(256);
        slint::platform::set_platform(Box::new(HeadlessPlatform(window.clone(), sender)))
            .expect("isolated headless platform");
        let ui = AppWindow::new().expect("generated component");
        let directory = std::env::temp_dir().join(format!("axssh-callbacks-{}", Uuid::new_v4()));
        std::fs::create_dir(&directory).expect("isolated controller files");
        let profile = SessionProfile::new("Fixture", "fixture.invalid", "fixture");
        let state = Arc::new(Mutex::new(AppState::new(
            ConfigStore::new(directory.join("config.json")),
            SessionStore {
                sessions: vec![profile.clone()],
                ..Default::default()
            },
        )));
        let router = WindowRouter::new(ui.as_weak());
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .max_blocking_threads(2)
            .enable_all()
            .build()
            .expect("bounded test runtime");
        let font_registry = Arc::new(Mutex::new(FontRegistry::new()));
        wire_callbacks(
            &ui,
            WindowCallbackContext {
                state: state.clone(),
                runtime: runtime.handle().clone(),
                font_registry: font_registry.clone(),
                log_directory: directory.join("logs"),
                window_router: router.clone(),
                window_id: MAIN_WINDOW_ID,
                detached_windows: Rc::new(RefCell::new(HashMap::new())),
            },
        );
        Self {
            ui,
            window,
            state,
            router,
            font_registry,
            _runtime: runtime,
            profile,
            directory,
            events,
        }
    }
    fn status(&self) -> SharedString {
        while let Ok(event) = self.events.try_recv() {
            event();
        }
        self.ui.get_status()
    }

    fn wait_for(&self, predicate: impl Fn(&AppState) -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            self.status();
            if predicate(&self.state.lock().expect("controller state")) {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "controller transition deadline"
            );
            std::thread::yield_now();
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.directory).expect("remove isolated controller files");
    }
}

#[test]
fn callbacks_manage_editor_tabs_respect_modal_guard_and_validate_identity() {
    isolated(
        "callbacks_manage_editor_tabs_respect_modal_guard_and_validate_identity",
        || {
            let harness = Harness::new();
            harness
                .ui
                .invoke_new_session_in_group("Fixture group".into());
            let editor = harness
                .state
                .lock()
                .expect("state")
                .active_tab_id()
                .expect("editor tab");
            assert_eq!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .active_editor_profile_id(),
                Some(None)
            );
            harness.ui.invoke_modal_state_changed(true);
            harness.ui.invoke_close_tab(editor.to_string().into());
            assert_eq!(
                harness.state.lock().expect("state").active_tab_id(),
                Some(editor)
            );
            harness.ui.invoke_modal_state_changed(false);
            harness
                .ui
                .invoke_edit_session(harness.profile.id.to_string().into());
            assert_eq!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .active_editor_profile_id(),
                Some(Some(harness.profile.id))
            );
            harness.ui.invoke_edit_session("bad UUID".into());
            assert!(harness.status().to_lowercase().contains("session"));
            harness
                .ui
                .invoke_copy_session(Uuid::new_v4().to_string().into());
            assert_eq!(harness.status(), "Session not found");
            harness.ui.invoke_copy_session("bad UUID".into());
            assert_eq!(harness.status(), "Session not found");
            harness.ui.invoke_cancel_session_dialog();
            assert!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .active_editor_profile_id()
                    .is_none()
            );
            // Preload the settings tab so selecting it does not enumerate system fonts.
            let settings = harness.state.lock().expect("state").open_settings_tab();
            harness.ui.invoke_open_settings();
            assert_eq!(
                harness.state.lock().expect("state").active_tab_id(),
                Some(settings)
            );
            harness.ui.invoke_new_session();
            let editor = harness
                .state
                .lock()
                .expect("state")
                .active_tab_id()
                .expect("new editor");
            harness.ui.invoke_activate_tab(settings.to_string().into());
            assert_eq!(
                harness.state.lock().expect("state").active_tab_id(),
                Some(settings)
            );
            harness.ui.invoke_cycle_tab(true);
            assert_eq!(
                harness.state.lock().expect("state").active_tab_id(),
                Some(editor)
            );
            harness.ui.invoke_move_tab(editor.to_string().into(), 0);
            assert_eq!(
                harness.state.lock().expect("state").tab_summaries()[0].id,
                editor
            );
            harness.ui.invoke_close_tab(editor.to_string().into());
            assert_eq!(
                harness.state.lock().expect("state").active_tab_id(),
                Some(settings)
            );
            assert!(
                std::fs::read_dir(&harness.directory)
                    .expect("isolated files")
                    .next()
                    .is_none()
            );
        },
    );
}

#[test]
fn callbacks_read_terminal_selection_and_reject_foreign_or_invalid_targets() {
    isolated(
        "callbacks_read_terminal_selection_and_reject_foreign_or_invalid_targets",
        || {
            let harness = Harness::new();
            let id = {
                let mut app = harness.state.lock().expect("state");
                let id = app.open_terminal_tab(&harness.profile);
                let terminal = app.terminal_mut(id).expect("terminal");
                terminal.terminal = Some(ax_ssh::terminal::TerminalModel::from_text(
                    "hello controller",
                    80,
                    24,
                    100,
                ));
                harness.router.activate_tab(MAIN_WINDOW_ID, id, &mut app);
                id.to_string()
            };
            assert_eq!(
                harness
                    .ui
                    .invoke_terminal_selection_text(id.clone().into(), 0, 0, 0, 4),
                "hello"
            );
            assert!(
                harness
                    .ui
                    .invoke_terminal_selection_text(Uuid::new_v4().to_string().into(), 0, 0, 0, 4)
                    .is_empty()
            );
            assert!(
                harness
                    .ui
                    .invoke_terminal_selection_text("invalid".into(), 0, 0, 0, 4)
                    .is_empty()
            );
            harness.ui.invoke_terminal_pane_focus(id.clone().into());
            harness.ui.invoke_scroll_terminal(id.clone().into(), 0);
            harness
                .ui
                .invoke_resize_terminal(id.clone().into(), -1, -1, 8.0, 16.0);
            harness.ui.invoke_activate_tab("invalid".into());
            assert_eq!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .active_tab_id()
                    .map(|id| id.to_string()),
                Some(id)
            );
            let actions = harness.ui.global::<MenuActions>().invoke_recent_items(
                ModelRc::new(VecModel::from(vec![SharedString::from("workspace.axssh")])),
                true,
                "Clear".into(),
            );
            assert_eq!(actions.row_count(), 3);
            assert_eq!(
                actions.row_data(0).expect("recent action").action_id,
                "open-recent-workspace"
            );
            assert_eq!(
                harness
                    .ui
                    .global::<MenuActions>()
                    .invoke_next_index(actions, 0, 1),
                2,
                "menu navigation skips separators"
            );
        },
    );
}

#[test]
fn callbacks_select_and_sort_sftp_rows_and_reject_stale_rename_and_workerless_navigation() {
    isolated(
        "callbacks_select_and_sort_sftp_rows_and_reject_stale_rename_and_workerless_navigation",
        || {
            let harness = Harness::new();
            let tab = {
                let mut app = harness.state.lock().expect("state");
                let id = app.open_sftp_tab(&harness.profile);
                let terminal = app.terminal_mut(id).expect("SFTP tab");
                terminal.connected = true;
                terminal.sftp.open = true;
                terminal.sftp.path = "/remote".into();
                terminal.sftp.entries = Arc::new(vec![
                    SftpEntry {
                        name: "b.txt".into(),
                        path: "/remote/b.txt".into(),
                        is_dir: false,
                        is_symlink: false,
                        size: 2,
                        modified: None,
                    },
                    SftpEntry {
                        name: "a.txt".into(),
                        path: "/remote/a.txt".into(),
                        is_dir: false,
                        is_symlink: false,
                        size: 1,
                        modified: None,
                    },
                ]);
                harness.router.activate_tab(MAIN_WINDOW_ID, id, &mut app);
                id
            };
            harness
                .ui
                .invoke_toggle_remote_sftp_selection("/remote/b.txt".into(), true);
            assert!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .terminal(tab)
                    .expect("SFTP")
                    .sftp
                    .selected
                    .contains("/remote/b.txt")
            );
            harness.ui.invoke_select_all_remote_sftp(true);
            assert_eq!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .terminal(tab)
                    .expect("SFTP")
                    .sftp
                    .selected
                    .len(),
                2
            );
            harness.ui.invoke_select_all_remote_sftp(false);
            assert!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .terminal(tab)
                    .expect("SFTP")
                    .sftp
                    .selected
                    .is_empty()
            );
            harness.ui.invoke_sort_remote_sftp("size".into());
            harness.ui.invoke_sort_remote_sftp("unknown-column".into());
            assert!(harness.status().contains("Cannot sort"));
            harness
                .ui
                .invoke_toggle_remote_sftp_selection("/not-visible".into(), true);
            assert!(harness.status().contains("no longer visible"));
            harness
                .ui
                .invoke_toggle_remote_sftp_selection("/remote/a.txt".into(), true);
            harness.ui.invoke_rename_remote_sftp(
                tab.to_string().into(),
                "/remote/a.txt".into(),
                "../escape".into(),
            );
            assert!(harness.status().contains("name is invalid"));
            harness.ui.invoke_rename_remote_sftp(
                Uuid::new_v4().to_string().into(),
                "/remote/a.txt".into(),
                "new.txt".into(),
            );
            assert!(harness.status().contains("Cannot rename"));
            harness.ui.invoke_rename_remote_sftp(
                tab.to_string().into(),
                "/remote/a.txt".into(),
                "new.txt".into(),
            );
            assert!(harness.status().contains("worker"));
            harness.ui.invoke_list_sftp_directory("/other".into());
            assert!(harness.status().contains("Cannot"));
            let app = harness.state.lock().expect("state");
            let sftp = &app.terminal(tab).expect("SFTP").sftp;
            assert!(!sftp.loading);
            assert_eq!(sftp.path, "/remote");
            assert!(sftp.entries.iter().any(|entry| entry.name == "a.txt"));
        },
    );
}

#[test]
fn terminal_callbacks_forward_keys_mouse_and_focus_during_synchronized_output() {
    isolated(
        "terminal_callbacks_forward_keys_mouse_and_focus_during_synchronized_output",
        || {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let harness = Harness::new();
            let listener = harness
                ._runtime
                .block_on(tokio::net::TcpListener::bind((
                    std::net::Ipv4Addr::LOCALHOST,
                    0,
                )))
                .expect("loopback terminal listener");
            let mut profile = SessionProfile::new_telnet("Loopback", "127.0.0.1");
            if let ConnectionProfile::Telnet(config) = &mut profile.connection {
                config.port = listener.local_addr().expect("listener address").port();
            }
            harness.state.lock().expect("state").sessions.sessions = vec![profile.clone()];
            let (begin_sync, sync_started) = oneshot::channel();
            let (queries_answered, protocol_replies_received) = oneshot::channel();
            let (received, bytes_received) = oneshot::channel();
            let (end_sync, sync_can_end) = oneshot::channel();
            let peer = harness._runtime.spawn(async move {
                let (mut stream, _) = listener.accept().await.expect("worker connects");
                let mut negotiation = [0; 9];
                stream
                    .read_exact(&mut negotiation)
                    .await
                    .expect("actual RFC 854 startup negotiation");
                assert_eq!(negotiation, [255, 251, 3, 255, 253, 3, 255, 251, 31]);
                sync_started.await.expect("start synchronized output");
                stream
                    .write_all(
                        b"\x1b[?2004h\x1b[?1004h\x1b[?1000;1006h\x1b[=31u\x1b[?2026hhello worker\r\n\x1b[6n\x1b[?2026$p",
                    )
                    .await
                    .expect("remote terminal modes and output");
                const EXPECTED_REPLIES: &[u8] = b"\x1b[2;1R\x1b[?2026;1$y";
                let mut replies = [0; EXPECTED_REPLIES.len()];
                stream
                    .read_exact(&mut replies)
                    .await
                    .expect("live protocol replies");
                assert_eq!(replies, EXPECTED_REPLIES);
                queries_answered.send(()).expect("protocol acknowledgement");
                let expected = b"\x1b[IK\x1b[200~x\ry\x1b[201~\x03\x1b[97;1;97u\x1b[97;1:2;97u\x1b[97;1:3u\x1b[0;1;20320u\x1b[<0;3;4M\x1b[<0;3;4m\x1b[O";
                let mut actual = Vec::new();
                while actual.len() < expected.len() {
                    let mut chunk = [0; 64];
                    match stream.read(&mut chunk).await {
                        Ok(0) => break,
                        Ok(count) => actual.extend_from_slice(&chunk[..count]),
                        Err(error) => panic!("callback input read failed: {error}"),
                    }
                }
                assert_eq!(actual, expected);
                received.send(()).expect("input acknowledgement");
                sync_can_end.await.expect("release synchronized frame");
                stream
                    .write_all(b"\x1b[?25;2026l")
                    .await
                    .expect("end synchronized output");
                let mut extra = [0];
                assert_eq!(
                    stream.read(&mut extra).await.expect("worker closes stream"),
                    0,
                    "foreign input and duplicate focus must not leak bytes"
                );
            });
            harness
                .ui
                .invoke_connect_session(profile.id.to_string().into());
            harness.router.set_window_active(MAIN_WINDOW_ID, true);
            harness.wait_for(|app| {
                app.active_tab_id()
                    .and_then(|id| app.terminal(id))
                    .is_some_and(|terminal| terminal.connected)
            });
            let tab = harness
                .state
                .lock()
                .expect("state")
                .active_tab_id()
                .expect("connected tab");
            let id: SharedString = tab.to_string().into();
            assert!(
                !harness.router.workspace_actions_locked(
                    MAIN_WINDOW_ID,
                    &harness.state.lock().expect("state")
                ),
                "input fixture must have an unlocked workspace"
            );
            let before = {
                let mut app = harness.state.lock().expect("state");
                let terminal = app.terminal_mut(tab).expect("terminal");
                // Keep Mode 2026 active until the peer explicitly ends it, even
                // when scheduling or UI work takes longer than its real timeout.
                terminal
                    .terminal
                    .as_mut()
                    .expect("model")
                    .freeze_synchronized_output_clock_for_test();
                terminal
                    .terminal_snapshot_for_ui()
                    .expect("initial terminal frame")
            };
            begin_sync.send(()).expect("release synchronized output");
            harness
                ._runtime
                .block_on(async {
                    timeout(Duration::from_secs(5), protocol_replies_received).await
                })
                .expect("terminal query reply deadline")
                .expect("terminal query replies acknowledged");
            harness.status();
            let held = harness
                .state
                .lock()
                .expect("state")
                .terminal_mut(tab)
                .expect("terminal")
                .terminal_snapshot_for_ui()
                .expect("last published terminal frame");
            assert_eq!(
                held.lines, before.lines,
                "partial synchronized output is held"
            );
            harness.ui.invoke_terminal_focus_state(id.clone(), true);
            harness.ui.invoke_terminal_focus_state(id.clone(), true);
            harness.ui.invoke_terminal_key(TerminalKeyboardEvent {
                terminal_id: Uuid::new_v4().to_string().into(),
                event: KeyboardEvent {
                    text: "leak".into(),
                    ..Default::default()
                },
            });
            harness.ui.invoke_terminal_pointer_input(
                Uuid::new_v4().to_string().into(),
                TerminalPointerInput {
                    button: 0,
                    kind: 0,
                    repeat_count: 1,
                    ..Default::default()
                },
            );
            harness.ui.invoke_terminal_key(TerminalKeyboardEvent {
                terminal_id: id.clone(),
                event: KeyboardEvent {
                    text: "K".into(),
                    logical_key: "K".into(),
                    ..Default::default()
                },
            });
            harness.ui.invoke_terminal_key(TerminalKeyboardEvent {
                terminal_id: id.clone(),
                event: KeyboardEvent {
                    text: "x\ny".into(),
                    is_paste: true,
                    ..Default::default()
                },
            });
            // Emulate the native input hook's owned modifier snapshot; a
            // headless test must not consult the physical keyboard state.
            input::update_native_event_modifiers(false, true, false, false);
            harness.ui.invoke_terminal_key(TerminalKeyboardEvent {
                terminal_id: id.clone(),
                event: KeyboardEvent {
                    text: "c".into(),
                    logical_key: "c".into(),
                    control: true,
                    uses_native_modifiers: true,
                    ..Default::default()
                },
            });
            input::clear_native_event_modifiers();
            use ax_ssh::terminal::TerminalKeyPhase::{Press, Release, Repeat};
            let send_key = |phase| {
                terminal_bridge::stage_test_a(MAIN_WINDOW_ID, phase);
                harness
                    .ui
                    .global::<TerminalKeyboard>()
                    .invoke_extended_key(id.clone(), phase == Release)
            };
            assert!(
                !send_key(Release),
                "release without a terminal press must be ignored"
            );
            for phase in [Press, Repeat, Release] {
                assert!(send_key(phase));
            }
            assert!(harness.ui.invoke_terminal_key(TerminalKeyboardEvent {
                terminal_id: id.clone(),
                event: KeyboardEvent {
                    text: "你".into(),
                    logical_key: "你".into(),
                    is_synthetic: true,
                    ..Default::default()
                },
            }));
            for kind in [0, 1] {
                harness.ui.invoke_terminal_pointer_input(
                    id.clone(),
                    TerminalPointerInput {
                        row: 3,
                        column: 2,
                        button: 0,
                        kind,
                        repeat_count: 1,
                        ..Default::default()
                    },
                );
            }
            harness.ui.invoke_terminal_focus_state(id.clone(), false);
            harness.ui.invoke_terminal_focus_state(id.clone(), false);
            assert!(
                !send_key(Press),
                "only the focused terminal may handle a native key"
            );
            harness
                .ui
                .invoke_resize_terminal(id.clone(), 104, 30, 8.0, 16.0);
            harness
                .ui
                .invoke_resize_terminal(id.clone(), 104, 30, 8.0, 16.0);
            assert_eq!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .terminal(tab)
                    .expect("terminal")
                    .terminal
                    .as_ref()
                    .expect("model")
                    .size()
                    .columns(),
                104
            );
            harness
                ._runtime
                .block_on(async { timeout(Duration::from_secs(5), bytes_received).await })
                .expect("socket input deadline")
                .expect("socket input acknowledged");
            assert!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .terminal(tab)
                    .and_then(|terminal| terminal.terminal.as_ref())
                    .is_some_and(|model| model.synchronized_output_remaining().is_some()),
                "callback input reaches the peer during synchronized output"
            );
            end_sync.send(()).expect("end synchronized output");
            harness.wait_for(|app| {
                app.terminal(tab)
                    .and_then(|terminal| terminal.terminal.as_ref())
                    .is_some_and(|model| {
                        model.synchronized_output_remaining().is_none()
                            && model.contents().contains("hello worker")
                    })
            });
            harness.ui.invoke_disconnect_session();
            harness
                ._runtime
                .block_on(async { timeout(Duration::from_secs(5), peer).await })
                .expect("peer shutdown deadline")
                .expect("loopback peer joins");
            harness.wait_for(|app| {
                app.terminal(tab)
                    .is_some_and(|terminal| !terminal.worker_running && !terminal.connected)
            });
            let app = harness.state.lock().expect("state");
            let terminal = app.terminal(tab).expect("disconnect retains terminal tab");
            assert!(
                !terminal.reconnecting,
                "explicit disconnect cancels automatic reconnect"
            );
            assert_eq!(terminal.telnet_route(), Some((profile.id, None)));
        },
    );
}

#[test]
fn terminal_focus_reports_follow_tab_switches_without_cross_session_leaks() {
    isolated(
        "terminal_focus_reports_follow_tab_switches_without_cross_session_leaks",
        || {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let harness = Harness::new();
            let first_listener = harness
                ._runtime
                .block_on(tokio::net::TcpListener::bind((
                    std::net::Ipv4Addr::LOCALHOST,
                    0,
                )))
                .expect("first focus listener");
            let second_listener = harness
                ._runtime
                .block_on(tokio::net::TcpListener::bind((
                    std::net::Ipv4Addr::LOCALHOST,
                    0,
                )))
                .expect("second focus listener");
            let mut first_profile = SessionProfile::new_telnet("First", "127.0.0.1");
            if let ConnectionProfile::Telnet(config) = &mut first_profile.connection {
                config.port = first_listener.local_addr().expect("first address").port();
            }
            let mut second_profile = SessionProfile::new_telnet("Second", "127.0.0.1");
            if let ConnectionProfile::Telnet(config) = &mut second_profile.connection {
                config.port = second_listener.local_addr().expect("second address").port();
            }
            harness.state.lock().expect("state").sessions.sessions =
                vec![first_profile.clone(), second_profile.clone()];

            let (first_received, first_bytes_received) = oneshot::channel();
            let first_peer = harness._runtime.spawn(async move {
                let (mut stream, _) = first_listener.accept().await.expect("first worker");
                let mut negotiation = [0; 9];
                stream
                    .read_exact(&mut negotiation)
                    .await
                    .expect("first Telnet negotiation");
                stream
                    .write_all(b"\x1b[?1004h\x1b[=31u")
                    .await
                    .expect("first focus and keyboard modes");
                let expected = b"\x1b[I\x1b[O\x1b[I\x1b[97;1;97u\x1b[97;1:3u\x1b[O";
                let mut actual = vec![0; expected.len()];
                stream
                    .read_exact(&mut actual)
                    .await
                    .expect("first focus reports");
                assert_eq!(&actual, expected);
                first_received
                    .send(())
                    .expect("first report acknowledgement");
                let mut extra = [0; 1];
                assert_eq!(
                    stream.read(&mut extra).await.expect("first stream close"),
                    0,
                    "first worker must not receive the second Tab focus report"
                );
            });
            let (second_received, second_bytes_received) = oneshot::channel();
            let second_peer = harness._runtime.spawn(async move {
                let (mut stream, _) = second_listener.accept().await.expect("second worker");
                let mut negotiation = [0; 9];
                stream
                    .read_exact(&mut negotiation)
                    .await
                    .expect("second Telnet negotiation");
                stream
                    .write_all(b"\x1b[?1004h")
                    .await
                    .expect("second focus mode");
                let mut actual = [0; 6];
                stream
                    .read_exact(&mut actual)
                    .await
                    .expect("second focus reports");
                assert_eq!(actual, *b"\x1b[I\x1b[O");
                second_received
                    .send(())
                    .expect("second report acknowledgement");
                let mut extra = [0; 1];
                assert_eq!(
                    stream.read(&mut extra).await.expect("second stream close"),
                    0,
                    "second worker must not receive the first Tab focus report"
                );
            });

            harness
                .ui
                .invoke_connect_session(first_profile.id.to_string().into());
            harness.router.set_window_active(MAIN_WINDOW_ID, true);
            harness.wait_for(|app| {
                app.active_tab_id()
                    .and_then(|id| app.terminal(id))
                    .is_some_and(|terminal| {
                        terminal.connected
                            && terminal
                                .terminal
                                .as_ref()
                                .is_some_and(|model| model.focus_reporting_active())
                    })
            });
            let first_tab = harness
                .state
                .lock()
                .expect("state")
                .active_tab_id()
                .expect("first connected Tab");
            harness
                .ui
                .invoke_terminal_focus_state(first_tab.to_string().into(), true);

            harness
                .ui
                .invoke_connect_session(second_profile.id.to_string().into());
            harness.wait_for(|app| {
                app.active_tab_id()
                    .and_then(|id| app.terminal(id))
                    .is_some_and(|terminal| {
                        terminal.connected
                            && terminal
                                .terminal
                                .as_ref()
                                .is_some_and(|model| model.focus_reporting_active())
                    })
            });
            let second_tab = harness
                .state
                .lock()
                .expect("state")
                .active_tab_id()
                .expect("second connected Tab");
            assert_ne!(first_tab, second_tab);
            let second_id: SharedString = second_tab.to_string().into();
            harness
                .ui
                .invoke_terminal_focus_state(second_id.clone(), true);
            harness
                .ui
                .invoke_terminal_focus_state(first_tab.to_string().into(), false);
            harness
                .ui
                .invoke_terminal_focus_state(second_id.clone(), true);
            harness
                .ui
                .invoke_terminal_focus_state(second_id.clone(), false);

            {
                let mut app = harness.state.lock().expect("state");
                let transfer = app
                    .workspace_transfer_for_terminal_panes(
                        &[second_tab],
                        MAIN_WINDOW_ID,
                        second_tab,
                    )
                    .expect("workspace transfer");
                let tree = harness
                    .router
                    .take_pane_tree_for_detach(MAIN_WINDOW_ID, second_tab)
                    .expect("detach second terminal");
                harness.router.register_detached(
                    Uuid::new_v4(),
                    slint::Weak::default(),
                    transfer,
                    Some(tree),
                );
                assert!(
                    harness
                        .router
                        .activate_tab(MAIN_WINDOW_ID, first_tab, &mut app)
                );
                assert!(
                    !harness
                        .router
                        .owns_terminal_pane(MAIN_WINDOW_ID, second_tab, &app)
                );
            }
            let first_id: SharedString = first_tab.to_string().into();
            harness
                .ui
                .invoke_terminal_focus_state(first_id.clone(), true);
            use ax_ssh::terminal::TerminalKeyPhase::{Press, Release};
            terminal_bridge::stage_test_a(MAIN_WINDOW_ID, Press);
            assert!(
                harness
                    .ui
                    .global::<TerminalKeyboard>()
                    .invoke_extended_key(first_id.clone(), false)
            );

            harness.ui.invoke_terminal_focus_state(second_id, true);

            terminal_bridge::stage_test_a(MAIN_WINDOW_ID, Release);
            assert!(
                harness
                    .ui
                    .global::<TerminalKeyboard>()
                    .invoke_extended_key(first_id.clone(), true),
                "a stale focus-in from the moved pane must not clear the current pane's key press"
            );
            harness.ui.invoke_terminal_focus_state(first_id, false);
            harness
                ._runtime
                .block_on(async { timeout(Duration::from_secs(5), first_bytes_received).await })
                .expect("first focus report deadline")
                .expect("first focus reports received");
            harness
                ._runtime
                .block_on(async { timeout(Duration::from_secs(5), second_bytes_received).await })
                .expect("second focus report deadline")
                .expect("second focus reports received");

            let (first_worker, second_worker) = {
                let mut app = harness.state.lock().expect("state");
                (
                    app.terminal_mut(first_tab)
                        .expect("first terminal")
                        .worker
                        .take()
                        .expect("first worker owner"),
                    app.terminal_mut(second_tab)
                        .expect("second terminal")
                        .worker
                        .take()
                        .expect("second worker owner"),
                )
            };
            harness._runtime.block_on(async {
                first_worker
                    .shutdown()
                    .await
                    .expect("first worker shutdown");
                second_worker
                    .shutdown()
                    .await
                    .expect("second worker shutdown");
                timeout(Duration::from_secs(5), first_peer)
                    .await
                    .expect("first peer shutdown deadline")
                    .expect("first peer joins");
                timeout(Duration::from_secs(5), second_peer)
                    .await
                    .expect("second peer shutdown deadline")
                    .expect("second peer joins");
            });
        },
    );
}

#[test]
fn kitty_key_release_cannot_follow_the_tab_across_reconnect() {
    isolated(
        "kitty_key_release_cannot_follow_the_tab_across_reconnect",
        || {
            use ax_ssh::terminal::TerminalKeyPhase::{Press, Release, Repeat};
            use tokio::io::{AsyncReadExt, AsyncWriteExt};

            let harness = Harness::new();
            assert!(GLOBAL_WINDOW_ROUTER.set(harness.router.clone()).is_ok());
            harness.ui.show().expect("headless terminal window");
            harness.window.set_size(slint::PhysicalSize::new(800, 600));
            harness.ui.set_window_active(false);
            let listener = harness
                ._runtime
                .block_on(tokio::net::TcpListener::bind((
                    std::net::Ipv4Addr::LOCALHOST,
                    0,
                )))
                .expect("loopback listener");
            let mut profile = SessionProfile::new_telnet("Reconnect", "127.0.0.1");
            let ConnectionProfile::Telnet(config) = &mut profile.connection else {
                panic!("Telnet fixture");
            };
            config.port = listener.local_addr().expect("listener address").port();
            harness.state.lock().expect("state").sessions.sessions = vec![profile.clone()];
            let (received, bytes_received) = oneshot::channel();
            let peer = harness._runtime.spawn(async move {
                let (mut first, _) = listener.accept().await.expect("first connection");
                first
                    .read_exact(&mut [0; 9])
                    .await
                    .expect("first negotiation");
                first
                    .write_all(b"\x1b[?1004h\x1b[=31u\x1b[?u")
                    .await
                    .expect("enable input modes");
                let expected = b"\x1b[?31u\x1b[I\x1b[97;1;97u";
                let mut actual = vec![0; expected.len()];
                first
                    .read_exact(&mut actual)
                    .await
                    .expect("old worker input");
                assert_eq!(&actual, expected);
                drop(first);

                let (mut second, _) = listener.accept().await.expect("replacement connection");
                second
                    .read_exact(&mut [0; 9])
                    .await
                    .expect("replacement negotiation");
                let expected = b"\x1b[I\x1b[97;1;97u\x1b[97;1:2;97u\x1b[97;1:3u\x1b[O";
                let mut actual = vec![0; expected.len()];
                second
                    .read_exact(&mut actual)
                    .await
                    .expect("replacement input");
                assert_eq!(&actual, expected);
                received.send(()).expect("input acknowledgement");
                assert_eq!(
                    second.read(&mut [0; 1]).await.expect("connection closes"),
                    0
                );
            });
            harness
                .ui
                .invoke_connect_session(profile.id.to_string().into());
            harness.wait_for(|app| {
                app.active_tab_id()
                    .and_then(|id| app.terminal(id))
                    .and_then(|terminal| terminal.terminal.as_ref())
                    .is_some_and(|model| model.focus_reporting_active())
            });
            let (tab, attempt) = {
                let app = harness.state.lock().expect("state");
                let tab = app.active_tab_id().expect("connected Tab");
                let attempt = app
                    .terminal(tab)
                    .and_then(|terminal| terminal.telnet_route())
                    .and_then(|(_, attempt)| attempt)
                    .expect("old connection attempt");
                (tab, attempt)
            };
            let id: SharedString = tab.to_string().into();
            let send_key = |phase| {
                terminal_bridge::stage_test_a(MAIN_WINDOW_ID, phase);
                harness
                    .ui
                    .global::<TerminalKeyboard>()
                    .invoke_extended_key(id.clone(), phase == Release)
            };
            let settle_pane = || {
                let size = harness.window.window().size();
                let mut pixels = vec![
                    slint::platform::software_renderer::Rgb565Pixel::default();
                    size.width as usize * size.height as usize
                ];
                for _ in 0..16 {
                    harness.status();
                    slint::platform::update_timers_and_animations();
                    harness.window.draw_if_needed(|renderer| {
                        // Resolve layout and property changes without inspecting the image.
                        renderer.render(&mut pixels, size.width as usize);
                    });
                }
                harness
                    .ui
                    .get_terminal_panes()
                    .row_data(0)
                    .expect("visible terminal pane")
                    .terminal
            };
            harness.ui.set_window_active(true);
            let before = settle_pane();
            assert!(before.connected);
            assert_eq!(before.connection_id, attempt.to_string());
            assert!(send_key(Press));

            // Keep the UI queue pending so a focus-out callback cannot clear the old press.
            harness._runtime.block_on(async {
                timeout(Duration::from_secs(5), async {
                    loop {
                        if harness
                            .state
                            .lock()
                            .expect("state")
                            .terminal(tab)
                            .is_some_and(|terminal| {
                                terminal.connected
                                    && terminal.telnet_route().is_some_and(|(_, current)| {
                                        current.is_some_and(|current| current != attempt)
                                    })
                            })
                        {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                })
                .await
                .expect("replacement connection deadline");
            });
            assert!(
                send_key(Repeat),
                "consume the old repeat before text fallback"
            );
            assert!(
                !send_key(Release),
                "the old press belongs to the retired connection"
            );
            let after = settle_pane();
            assert!(after.connected);
            assert_eq!(after.terminal_id, before.terminal_id);
            assert_ne!(after.connection_id, before.connection_id);
            assert!(
                send_key(Repeat),
                "consume an unpaired repeat after focus-in"
            );
            assert!(!send_key(Release), "the replacement has no matching press");
            assert!(send_key(Press));
            assert!(send_key(Repeat));
            assert!(send_key(Release));
            harness.ui.set_window_active(false);
            slint::platform::update_timers_and_animations();
            harness._runtime.block_on(async {
                timeout(Duration::from_secs(5), bytes_received)
                    .await
                    .expect("replacement input deadline")
                    .expect("replacement input acknowledged");
            });
            harness.ui.invoke_disconnect_session();
            harness._runtime.block_on(async {
                timeout(Duration::from_secs(5), peer)
                    .await
                    .expect("peer shutdown deadline")
                    .expect("peer joins");
            });
            harness.wait_for(|app| {
                app.terminal(tab)
                    .is_some_and(|terminal| !terminal.worker_running)
            });
        },
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_sftp_drag_errors_reach_the_sftp_status_without_creating_a_transfer() {
    isolated(
        "native_sftp_drag_errors_reach_the_sftp_status_without_creating_a_transfer",
        || {
            let harness = Harness::new();
            assert!(GLOBAL_WINDOW_ROUTER.set(harness.router.clone()).is_ok());
            let tab = {
                let mut app = harness.state.lock().expect("state");
                let tab = app.open_sftp_tab(&harness.profile);
                let terminal = app.terminal_mut(tab).expect("SFTP tab");
                terminal.connected = true;
                terminal.sftp.open = true;
                terminal.sftp.status = "Directory ready".into();
                harness.router.activate_tab(MAIN_WINDOW_ID, tab, &mut app);
                tab
            };
            harness
                .ui
                .invoke_begin_native_remote_file_drag_sftp("/missing.txt".into());
            harness.wait_for(|app| {
                app.terminal(tab).is_some_and(|terminal| {
                    terminal
                        .sftp
                        .status
                        .contains("remote entry is no longer visible")
                })
            });
            harness.status();
            assert!(
                harness
                    .ui
                    .get_sftp_status()
                    .contains("Cannot start native SFTP drag")
            );
            assert!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .terminal(tab)
                    .expect("SFTP tab")
                    .sftp
                    .transfers
                    .is_empty()
            );
        },
    );
}

#[test]
fn clipboard_consent_revalidates_identity_limits_and_permission_before_sending_bytes() {
    isolated(
        "clipboard_consent_revalidates_identity_limits_and_permission_before_sending_bytes",
        || {
            use tokio::io::AsyncReadExt;
            let harness = Harness::new();
            let (tab, mut stream, mut events) = harness._runtime.block_on(async {
                let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
                    .await
                    .unwrap();
                let mut profile = SessionProfile::new_telnet("Clipboard fixture", "127.0.0.1");
                let ConnectionProfile::Telnet(config) = &mut profile.connection else {
                    panic!("Telnet config")
                };
                config.port = listener.local_addr().unwrap().port();
                let (worker, events) = TelnetSessionHandle::spawn(
                    harness._runtime.handle(),
                    Uuid::new_v4(),
                    config.clone(),
                    80,
                    24,
                );
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut negotiation = [0; 9];
                stream.read_exact(&mut negotiation).await.unwrap();
                let mut app = harness.state.lock().unwrap();
                let tab = app.open_terminal_tab(&profile);
                let terminal = app.terminal_mut(tab).unwrap();
                terminal.worker = Some(TerminalWorker::Telnet(worker));
                terminal.connected = true;
                terminal.worker_running = true;
                terminal
                    .terminal
                    .as_mut()
                    .unwrap()
                    .set_osc52_clipboard_enabled(true);
                harness.router.activate_tab(MAIN_WINDOW_ID, tab, &mut app);
                (tab, stream, events)
            });
            let offer = || {
                let mut app = harness.state.lock().unwrap();
                let terminal = app.terminal_mut(tab).unwrap();
                let model = terminal.terminal.as_mut().unwrap();
                model.set_osc52_clipboard_enabled(true);
                model.process(b"\x1b]52;c;?\x07");
                let formatter = model.take_clipboard_load().unwrap();
                terminal
                    .offer_clipboard_read(state::ClipboardReadRequest::Text(formatter))
                    .unwrap();
            };
            let read = |operation| {
                terminal_bridge::handle_osc52_clipboard_read_with(
                    &harness.router,
                    MAIN_WINDOW_ID,
                    tab,
                    &harness.state,
                    &harness.ui,
                    operation,
                )
            };
            offer();
            assert!(!terminal_bridge::handle_osc52_clipboard_read_with(
                &harness.router,
                Uuid::new_v4(),
                tab,
                &harness.state,
                &harness.ui,
                || panic!("foreign window must not read clipboard"),
            ));
            assert!(!read(
                Box::new(|| Err(anyhow::anyhow!("injected clipboard error")))
                    as Box<dyn FnOnce() -> Result<String>>
            ));
            assert!(harness.status().contains("injected clipboard error"));
            assert!(
                harness
                    .state
                    .lock()
                    .unwrap()
                    .terminal(tab)
                    .unwrap()
                    .clipboard_read_key()
                    .is_none()
            );
            offer();
            assert!(!read(Box::new(|| Ok(
                "x".repeat(ax_ssh::terminal::MAX_OSC52_CLIPBOARD_BYTES + 1)
            ))));
            assert!(harness.status().contains("64 KiB"));
            offer();
            assert!(!read(Box::new(|| {
                harness
                    .state
                    .lock()
                    .unwrap()
                    .terminal_mut(tab)
                    .unwrap()
                    .terminal
                    .as_mut()
                    .unwrap()
                    .set_osc52_clipboard_enabled(false);
                Ok("must not leak".into())
            })));
            offer();
            assert!(!read(Box::new(|| {
                offer();
                Ok("stale consent".into())
            })));
            assert!(
                harness
                    .state
                    .lock()
                    .unwrap()
                    .terminal(tab)
                    .unwrap()
                    .clipboard_read_key()
                    .is_some()
            );
            assert!(harness.ui.invoke_terminal_pane_command(
                tab.to_string().into(),
                "deny-osc52-clipboard-read".into()
            ));
            offer();
            assert!(read(Box::new(|| Ok("private fixture".into()))));
            harness._runtime.block_on(async {
                let expected = b"\x1b]52;c;cHJpdmF0ZSBmaXh0dXJl\x07";
                let mut bytes = vec![0; expected.len()];
                timeout(Duration::from_secs(3), stream.read_exact(&mut bytes))
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(bytes, expected);
                assert!(
                    timeout(Duration::from_millis(50), stream.read_u8())
                        .await
                        .is_err(),
                    "rejected reads cannot leak bytes"
                );
                while events.try_recv().is_ok() {}
                let worker = harness
                    .state
                    .lock()
                    .unwrap()
                    .terminal_mut(tab)
                    .unwrap()
                    .worker
                    .take()
                    .unwrap();
                timeout(Duration::from_secs(3), worker.shutdown())
                    .await
                    .unwrap()
                    .unwrap();
            });
            assert!(!read(Box::new(|| panic!(
                "consent is consumed exactly once"
            ))));
        },
    );
}

#[test]
fn sftp_all_task_callbacks_follow_the_current_page_and_cancel_unselected_rows() {
    isolated(
        "sftp_all_task_callbacks_follow_the_current_page_and_cancel_unselected_rows",
        || {
            let harness = Harness::new();
            let (first, second) = {
                let mut app = harness.state.lock().expect("state");
                let first = app.open_sftp_tab(&harness.profile);
                let second = app.open_sftp_tab(&harness.profile);
                for id in [first, second] {
                    app.terminal_mut(id)
                        .expect("tab")
                        .sftp
                        .queue_transfer(Uuid::new_v4(), "file.bin".into(), 5)
                        .expect("row");
                }
                assert!(harness.router.activate_tab(MAIN_WINDOW_ID, first, &mut app));
                (first, second)
            };
            harness.ui.invoke_pause_all_sftp_transfers();
            {
                let mut app = harness.state.lock().expect("state");
                assert!(app.terminal(first).expect("first").sftp.transfers_paused);
                assert!(!app.terminal(second).expect("second").sftp.transfers_paused);
                assert!(
                    harness
                        .router
                        .activate_tab(MAIN_WINDOW_ID, second, &mut app)
                );
            }
            harness.ui.invoke_cancel_all_sftp_transfers();
            {
                let mut app = harness.state.lock().expect("state");
                let first_sftp = &app.terminal(first).expect("first").sftp;
                assert!(first_sftp.transfers_paused);
                assert_eq!(first_sftp.submission_generation, 0);
                let second_sftp = &app.terminal(second).expect("second").sftp;
                assert_eq!(second_sftp.transfers[0].phase, SftpTransferPhase::Cancelled);
                assert_eq!(second_sftp.submission_generation, 1);
                assert!(harness.router.activate_tab(MAIN_WINDOW_ID, first, &mut app));
            }
            harness.ui.invoke_resume_all_sftp_transfers();
            assert_eq!(
                harness
                    .state
                    .lock()
                    .expect("state")
                    .terminal(first)
                    .expect("first")
                    .sftp
                    .transfers[0]
                    .phase,
                SftpTransferPhase::Queued
            );
        },
    );
}

#[test]
fn shell_menu_and_sftp_click_use_the_original_output_directory() {
    isolated(
        "shell_menu_and_sftp_click_use_the_original_output_directory",
        || {
            let harness = Harness::new();
            let (id, sftp) = {
                let mut app = harness.state.lock().unwrap();
                let id = app.open_terminal_tab(&harness.profile);
                let tab = app.terminal_mut(id).unwrap();
                tab.connected = true;
                let peer = state::SshPeer::from_config(harness.profile.ssh().unwrap());
                tab.ssh_peer = Some(peer.clone());
                tab.terminal.as_mut().unwrap().process(b"\x1b]7;file://fixture.invalid/srv/a\x07\x1b]133;A\x07$ \x1b]133;B\x07build\r\n\x1b]133;C\x07./error.log\r\n\x1b]133;D;7\x07\x1b]7;file://fixture.invalid/srv/b\x07\x1b]9;4;1;47\x07");
                let sftp = app.open_sftp_tab_with_companion(&harness.profile, Some(id));
                let tab = app.terminal_mut(sftp).unwrap();
                tab.connected = true;
                tab.ssh_peer = Some(peer);
                tab.sftp.open = true;
                tab.sftp.path = "/srv/a".into();
                tab.sftp.entries = Arc::new(vec![ax_ssh::sftp::SftpEntry {
                    name: "error.log".into(),
                    path: "/srv/a/error.log".into(),
                    is_dir: false,
                    is_symlink: false,
                    size: 5,
                    modified: None,
                }]);
                assert!(harness.router.activate_tab(MAIN_WINDOW_ID, id, &mut app));
                assert!(
                    app.tab_summaries()
                        .iter()
                        .find(|tab| tab.id == id)
                        .unwrap()
                        .title
                        .starts_with("[47%]")
                );
                (id.to_string(), sftp)
            };
            let shell = harness.ui.global::<TerminalShell>();
            let info = shell.invoke_info(id.clone().into(), 1, 2);
            assert!(info.openable && info.command && info.has_marks);
            assert_eq!(info.directory, "fixture.invalid:/srv/b");
            assert!(info.exit_status.contains('7'));
            assert_eq!(
                shell
                    .invoke_select(id.clone().into(), "command-output".into(), 1, 2)
                    .output,
                "./error.log"
            );
            assert!(
                harness
                    .ui
                    .invoke_activate_terminal_target(id.into(), 1, 2, true, false)
            );
            let app = harness.state.lock().unwrap();
            assert_eq!(app.active_tab_id(), Some(sftp));
            let browser = &app.terminal(sftp).unwrap().sftp;
            assert!(browser.selected.contains("/srv/a/error.log"));
            assert!(browser.shell_location.is_none());
        },
    );
}

#[test]
fn modified_click_selects_absolute_ssh_file_without_reported_directory() {
    isolated(
        "modified_click_selects_absolute_ssh_file_without_reported_directory",
        || {
            use slint::platform::software_renderer::Rgb565Pixel;
            use slint::platform::{Key, PointerEventButton, WindowEvent};
            use std::cell::Cell;

            let harness = Harness::new();
            assert!(GLOBAL_WINDOW_ROUTER.set(harness.router.clone()).is_ok());
            let (ssh, sftp) = {
                let mut app = harness.state.lock().unwrap();
                let ssh = app.open_terminal_tab(&harness.profile);
                let peer = state::SshPeer::from_config(harness.profile.ssh().unwrap());
                let terminal = app.terminal_mut(ssh).unwrap();
                terminal.connected = true;
                terminal.ssh_peer = Some(peer.clone());
                terminal
                    .terminal
                    .as_mut()
                    .unwrap()
                    .process(b"\x1b[?1000h/srv/report.log:42:7\r\n");
                terminal.prepare_terminal_output_snapshot();
                let sftp = app.open_sftp_tab_with_companion(&harness.profile, Some(ssh));
                let browser = app.terminal_mut(sftp).unwrap();
                browser.connected = true;
                browser.ssh_peer = Some(peer);
                browser.sftp.open = true;
                browser.sftp.path = "/srv".into();
                browser.sftp.entries = Arc::new(vec![SftpEntry {
                    name: "report.log".into(),
                    path: "/srv/report.log".into(),
                    is_dir: false,
                    is_symlink: false,
                    size: 5,
                    modified: None,
                }]);
                assert!(harness.router.activate_tab(MAIN_WINDOW_ID, ssh, &mut app));
                (ssh, sftp)
            };
            harness.ui.set_apple_platform(cfg!(target_os = "macos"));
            apply_settings_to_component(&harness.ui, &AppSettings::default());
            let geometry = Rc::new(Cell::new(None));
            let observed = geometry.clone();
            harness.ui.on_terminal_geometry(
                move |_, _, _, _, _, _, _, _, _, width, height, _, _| {
                    observed.set(Some((width, height)));
                },
            );
            harness.ui.show().expect("headless terminal window");
            let size = slint::PhysicalSize::new(800, 600);
            harness.window.set_size(size);
            refresh_workspace(&harness.ui.as_weak(), &harness.state);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut pixels = vec![Rgb565Pixel::default(); (size.width * size.height) as usize];
            while geometry.get().is_none() {
                harness.status();
                slint::platform::update_timers_and_animations();
                harness.window.draw_if_needed(|renderer| {
                    // Drive the layout in memory; the test reads only item geometry.
                    renderer.render(&mut pixels, size.width as usize);
                });
                assert!(
                    std::time::Instant::now() < deadline,
                    "terminal layout deadline"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            let (width, height) = geometry.get().expect("measured terminal grid");
            let target = harness.ui.invoke_terminal_target_at_cell(
                ssh.to_string().into(),
                0,
                6,
                true,
                false,
            );
            assert!(
                target.active,
                "fixture path must be visible at row 0, column 6"
            );
            let root = i_slint_core::item_tree::ItemRc::new_root(
                i_slint_core::window::WindowInner::from_pub(harness.ui.window()).component(),
            );
            let touch = root
                .visit_descendants(|item| {
                    let size = item.geometry().size;
                    if item.is_visible()
                        && item.downcast::<i_slint_core::items::TouchArea>().is_some()
                        && size.width > 300.0
                        && size.height > 100.0
                    {
                        return std::ops::ControlFlow::Break(item.clone());
                    }
                    std::ops::ControlFlow::Continue(())
                })
                .expect("terminal body in the single-pane fixture");
            let point = touch.map_to_window(i_slint_core::lengths::LogicalPoint::new(
                width * 6.25,
                height * 0.5,
            ));
            let position = slint::LogicalPosition::new(point.x, point.y);
            let window = harness.ui.window();
            window.dispatch_event(WindowEvent::KeyPressed {
                text: Key::Control.into(),
            });
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            });
            window.dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
            window.dispatch_event(WindowEvent::KeyReleased {
                text: Key::Control.into(),
            });
            let status = harness.status();
            let app = harness.state.lock().unwrap();
            let browser = &app.terminal(sftp).unwrap().sftp;
            assert!(browser.selected.contains("/srv/report.log"), "{status}");
            assert!(browser.shell_location.is_none());
            assert_eq!(
                app.active_tab_id(),
                Some(sftp),
                "SFTP stays active after the click from {ssh}"
            );
            assert_eq!(harness.router.active_tab(MAIN_WINDOW_ID), Some(sftp));
            assert_eq!(harness.ui.get_active_tab_kind(), "sftp");
        },
    );
}

#[test]
fn osc8_file_link_opens_the_ssh_companion_without_using_the_label_as_a_path() {
    isolated(
        "osc8_file_link_opens_the_ssh_companion_without_using_the_label_as_a_path",
        || {
            let harness = Harness::new();
            let (ssh, sftp) = {
                let mut app = harness.state.lock().unwrap();
                let ssh = app.open_terminal_tab(&harness.profile);
                let peer = state::SshPeer::from_config(harness.profile.ssh().unwrap());
                let terminal = app.terminal_mut(ssh).unwrap();
                terminal.connected = true;
                terminal.ssh_peer = Some(peer.clone());
                terminal.terminal.as_mut().unwrap().process(
                    concat!(
                        "\x1b]8;id=report;file:///srv/my%20report.md\x1b\\↗\x1b]8;;\x07\r\n",
                        "\x1b]8;id=report;file:///srv/my%20report.md\x07打开\x1b]8;;\x07\r\n",
                        "\x1b]8;;file://other.invalid/srv/my%20report.md\x07/srv/wrong\x1b]8;;\x07\r\n",
                        "\x1b]7;file://nested.invalid/srv\x07",
                        "\x1b]8;;file:///srv/my%20report.md\x07↗\x1b]8;;\x07",
                    )
                    .as_bytes(),
                );
                let sftp = app.open_sftp_tab_with_companion(&harness.profile, Some(ssh));
                let browser = app.terminal_mut(sftp).unwrap();
                browser.connected = true;
                browser.ssh_peer = Some(peer);
                browser.sftp.open = true;
                browser.sftp.path = "/srv".into();
                browser.sftp.entries = Arc::new(vec![SftpEntry {
                    name: "my report.md".into(),
                    path: "/srv/my report.md".into(),
                    is_dir: false,
                    is_symlink: false,
                    size: 5,
                    modified: None,
                }]);
                assert!(harness.router.activate_tab(MAIN_WINDOW_ID, ssh, &mut app));
                (ssh.to_string(), sftp)
            };
            let click = |row, control| {
                harness.ui.invoke_activate_terminal_target(
                    ssh.clone().into(),
                    row,
                    0,
                    control,
                    false,
                )
            };
            assert!(!click(0, false));
            assert!(!click(2, true));
            assert!(!click(3, true));
            let highlight =
                harness
                    .ui
                    .invoke_terminal_target_at_cell(ssh.clone().into(), 0, 0, true, false);
            assert!(highlight.active);
            assert_eq!(highlight.segments.row_count(), 2);
            assert!(click(0, true));
            let app = harness.state.lock().unwrap();
            assert_eq!(app.active_tab_id(), Some(sftp));
            assert!(
                app.terminal(sftp)
                    .unwrap()
                    .sftp
                    .selected
                    .contains("/srv/my report.md")
            );
        },
    );
}
