use std::sync::Arc;
#[cfg(unix)]
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::time::timeout;

use super::*;

#[test]
fn refresh_policy_distinguishes_background_windows_and_hidden_tabs() {
    let mut settings = AppearanceSettings {
        focused_terminal_refresh_fps: 120,
        unfocused_terminal_refresh_fps: 10,
        ..AppearanceSettings::default()
    };
    let foreground = Duration::from_secs(1) / 120;
    let background = Duration::from_millis(100);
    let hidden = Duration::from_millis(250);
    for (active, limit, visible_interval) in [
        (true, true, foreground),
        (false, true, background),
        (true, false, foreground),
        (false, false, foreground),
    ] {
        settings.limit_egui_background_terminal_refresh = limit;
        let policy = RefreshPolicy::new(&settings, active);
        assert_eq!(policy.interval(true), visible_interval);
        assert_eq!(policy.interval(false), hidden);
    }
    settings.limit_egui_background_terminal_refresh = true;
    settings.focused_terminal_refresh_fps = 5;
    assert_eq!(
        RefreshPolicy::new(&settings, false).interval(true),
        Duration::from_millis(200)
    );
}

#[test]
fn foreground_redraw_waits_for_cursor_restoration_but_answers_live_queries() {
    let refresh = RefreshPolicy::new(&AppearanceSettings::default(), true);
    let first = Instant::now();
    let restored = first + Duration::from_millis(8);
    let mut schedule = FrameSchedule::default();
    schedule.published(first - Duration::from_millis(50));
    let mut terminal = TerminalModel::new(80, 24, 100);
    terminal.process(b"\x1b[20;4H");
    let previous = terminal.snapshot();

    assert_eq!(
        schedule.process_output(&mut terminal, b"\x1b[3;6HX\x1b[6n", first),
        [b"\x1b[3;7R".to_vec()]
    );
    assert!(schedule.deadline(refresh, true, None, restored) > restored);

    schedule.process_output(&mut terminal, b"\x1b[20;4H", restored);
    let ready = restored + refresh.interval(true);
    assert_eq!(schedule.deadline(refresh, true, None, restored), ready);
    let frame = terminal.snapshot();
    assert!(frame.cursor_visible);
    assert_eq!(
        (frame.cursor_row, frame.cursor_column),
        (previous.cursor_row, previous.cursor_column)
    );
    schedule.published(ready);
    assert!(schedule.output.is_none());
}

#[test]
fn foreground_redraw_cap_does_not_move_with_continuous_output() {
    for fps in [60, 120] {
        let settings = AppearanceSettings {
            focused_terminal_refresh_fps: fps,
            ..AppearanceSettings::default()
        };
        let refresh = RefreshPolicy::new(&settings, true);
        let first = Instant::now();
        let quiet = refresh.interval(true);
        let cap = first + quiet * 2;
        let mut schedule = FrameSchedule::default();
        let mut terminal = TerminalModel::new(80, 24, 100);
        schedule.process_output(&mut terminal, b"X", first);
        for elapsed in [quiet / 2, quiet, quiet + quiet / 2, quiet * 2] {
            let now = first + elapsed;
            schedule.process_output(&mut terminal, b"X", now);
            assert_eq!(
                schedule.deadline(refresh, true, None, now),
                (now + quiet).min(cap).max(now)
            );
        }
    }
}

#[test]
fn synchronized_redraw_waits_for_its_boundary_without_adding_a_quiet_window() {
    let refresh = RefreshPolicy::new(&AppearanceSettings::default(), true);
    let now = Instant::now();
    let mut schedule = FrameSchedule::default();
    schedule.published(now - Duration::from_millis(50));
    let mut terminal = TerminalModel::new(80, 24, 100);
    terminal.freeze_synchronized_output_clock_for_test();

    schedule.process_output(&mut terminal, b"\x1b[?2026", now);
    schedule.process_output(&mut terminal, b"h\x1b[3;6H", now);
    assert_eq!(
        schedule.deadline(refresh, true, terminal.synchronized_output_remaining(), now),
        now + Duration::from_millis(150)
    );
    schedule.process_output(&mut terminal, b"\x1b[20;4H\x1b[?2026l", now);
    assert_eq!(
        schedule.deadline(refresh, true, terminal.synchronized_output_remaining(), now),
        now - Duration::from_millis(50) + refresh.interval(true)
    );

    schedule.published(now);
    let received = now + Duration::from_millis(50);
    schedule.process_output(&mut terminal, b"\x1b[?2026hX\x1b[?2026l", received);
    assert_eq!(
        schedule.deadline(
            refresh,
            true,
            terminal.synchronized_output_remaining(),
            received
        ),
        now + refresh.interval(true)
    );
}

#[tokio::test]
async fn live_terminal_applies_saved_refresh_policy_and_flushes_on_activation() {
    use axssh_config::config::{ConnectionProfile, SessionProfile};
    use tokio::net::TcpListener;
    use tokio::time::{pause, sleep};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut profile = SessionProfile::new_telnet("Telnet", "127.0.0.1");
    let ConnectionProfile::Telnet(telnet) = &mut profile.connection else {
        panic!("expected a Telnet profile");
    };
    telnet.port = listener.local_addr().unwrap().port();
    let mut settings = AppSettings::default();
    settings.appearance.unfocused_terminal_refresh_fps = 1;
    let refresh = watch::Sender::new(RefreshPolicy::new(&settings.appearance, false));
    let workers = tokio::sync::watch::Sender::new(());
    let mut session = Session::start(
        &tokio::runtime::Handle::current(),
        workers.subscribe(),
        TerminalOptions::new(
            &settings,
            TerminalQueryPalette::default(),
            refresh.subscribe(),
        ),
        Launch::Telnet(profile.id, telnet.clone()),
        String::new(),
        |_| {},
    );
    let (_peer, _) = timeout(Duration::from_secs(5), listener.accept())
        .await
        .unwrap()
        .unwrap();
    timeout(Duration::from_secs(5), session.frames.changed())
        .await
        .unwrap()
        .unwrap();
    pause();

    for (columns, app_active, limit) in [(80, false, false), (90, true, true)] {
        settings.appearance.limit_egui_background_terminal_refresh = true;
        refresh.send_replace(RefreshPolicy::new(&settings.appearance, false));
        let before = session
            .frames
            .borrow_and_update()
            .as_ref()
            .unwrap()
            .revision;
        session
            .intents()
            .send(Intent::Resize(
                TerminalGridMetrics::from_physical_cells(columns, 24, 8.0, 16.0).unwrap(),
            ))
            .await
            .unwrap();
        sleep(Duration::from_millis(20)).await;
        assert_eq!(session.frames.borrow().as_ref().unwrap().revision, before);

        settings.appearance.limit_egui_background_terminal_refresh = limit;
        refresh.send_replace(RefreshPolicy::new(&settings.appearance, app_active));
        timeout(Duration::from_millis(50), session.frames.changed())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            session
                .frames
                .borrow()
                .as_ref()
                .unwrap()
                .terminal
                .max_columns,
            columns
        );
    }
    session.disconnect();
    timeout(Duration::from_secs(5), workers.closed())
        .await
        .unwrap();
}

#[test]
fn terminal_selection_copies_words_paths_and_logical_lines() {
    let mut terminal = TerminalModel::new(16, 10, 100);
    terminal.process(
        concat!(
            "prefix ./logs/trace.txt:17:4\r\n",
            "https://example.test/a?q=1, end\r\n",
            "alpha,beta\r\n",
            "abcdefghijklmnopqrst\r\n",
            "tail\r\n",
            "./中.txt",
        )
        .as_bytes(),
    );
    for (cell, line, expected) in [
        ((0, 9), false, "./logs/trace.txt"),
        ((1, 2), false, "./logs/trace.txt"),
        ((1, 2), true, "prefix ./logs/trace.txt:17:4"),
        ((3, 2), false, "https://example.test/a?q=1"),
        ((4, 1), false, "alpha"),
        ((4, 5), false, ","),
        ((6, 1), false, "abcdefghijklmnopqrst"),
        ((6, 1), true, "abcdefghijklmnopqrst"),
        ((8, 3), false, "./中.txt"),
    ] {
        let Selection { start, end } = Selection::at(&terminal, cell, line).unwrap();
        assert_eq!(
            terminal.selection_text(start.0, start.1, end.0, end.1),
            expected,
            "cell {cell:?}, line {line}"
        );
    }
}

#[tokio::test]
async fn preview_reconnects_telnet_on_a_new_input_channel() {
    verify_telnet_reconnect(false).await;
}

#[tokio::test]
async fn preview_stops_automatic_retry_and_reconnects_the_same_terminal_on_request() {
    verify_telnet_reconnect(true).await;
}

async fn verify_telnet_reconnect(stop_automatic: bool) {
    use axssh_config::config::{ConnectionProfile, SessionProfile, SessionStore};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut profile = SessionProfile::new_telnet("Telnet", "127.0.0.1");
    let ConnectionProfile::Telnet(telnet) = &mut profile.connection else {
        panic!("expected a Telnet profile");
    };
    telnet.port = listener.local_addr().unwrap().port();
    let launch = Launch::Telnet(profile.id, telnet.clone());
    let directory = tempfile::tempdir().unwrap();
    let config = ConfigStore::new(directory.path().join("sessions.json"));
    let mut store = SessionStore::default();
    store.upsert(profile);
    config.save(&store).unwrap();
    let settings = AppSettings::default();
    let refresh = watch::Sender::new(RefreshPolicy::new(&settings.appearance, true));
    let mut options = TerminalOptions::new(
        &settings,
        TerminalQueryPalette::default(),
        refresh.subscribe(),
    );
    options.reconnect_config = Some(config);
    let workers = tokio::sync::watch::Sender::new(());
    let mut session = Session::start(
        &tokio::runtime::Handle::current(),
        workers.subscribe(),
        options,
        launch,
        String::new(),
        |_| {},
    );

    let mut stage = "accept first connection";
    timeout(Duration::from_secs(15), async {
        let (mut first, _) = listener.accept().await.unwrap();
        stage = "wait for first live frame";
        while session
            .frames
            .borrow_and_update()
            .as_ref()
            .is_none_or(|frame| frame.attempt != 1 || frame.exited())
        {
            session.frames.changed().await.unwrap();
        }
        let old_input = session.intents();
        first.write_all(b"first session\r\n").await.unwrap();
        stage = "wait for first terminal output";
        drop(session.frames.wait_for(has_first_output).await.unwrap());
        first.shutdown().await.unwrap();
        drop(first);
        if stop_automatic {
            stage = "wait for terminal backoff offer";
            let backoff = loop {
                if let Some(frame) = session.frames.borrow_and_update().as_ref()
                    && matches!(frame.recovery, Some(reconnect::Offer::Backoff { .. }))
                {
                    break frame.revision;
                }
                session.frames.changed().await.unwrap();
            };
            assert!(session.recover(backoff, reconnect::Action::Stop));
            stage = "wait for manual reconnect offer";
            let manual = loop {
                if let Some(frame) = session.frames.borrow_and_update().as_ref()
                    && matches!(frame.recovery, Some(reconnect::Offer::Retry))
                {
                    break frame.revision;
                }
                session.frames.changed().await.unwrap();
            };
            assert_eq!(workers.receiver_count(), 1);
            assert!(session.recover(manual, reconnect::Action::Retry));
        }
        stage = "accept reconnect";
        let (mut second, _) = listener.accept().await.unwrap();
        stage = "wait for second live frame";
        while session
            .frames
            .borrow_and_update()
            .as_ref()
            .is_none_or(|frame| frame.attempt != 2 || frame.exited())
        {
            session.frames.changed().await.unwrap();
        }
        assert!(old_input.try_send(Intent::Commit("stale".into())).is_err());
        assert!(has_first_output(&session.frames.borrow()));
        assert!(session.workspace_text.borrow().contains("first session"));
        session
            .intents()
            .send(Intent::Commit("live".into()))
            .await
            .unwrap();
        let mut input = [0; 256];
        let mut received = Vec::new();
        stage = "read input on second connection";
        loop {
            let count = second.read(&mut input).await.unwrap();
            assert!(count > 0);
            received.extend_from_slice(&input[..count]);
            if received.ends_with(b"live") {
                break;
            }
        }
        assert!(!received.windows(5).any(|bytes| bytes == b"stale"));
        session.disconnect();
        stage = "wait for worker shutdown";
        workers.closed().await;
    })
    .await
    .unwrap_or_else(|_| {
        let frame = session.frames.borrow();
        let notice = frame.as_ref().and_then(|frame| frame.notice.as_deref());
        panic!("Telnet fixture timed out at {stage}. Last notice: {notice:?}");
    });
}

fn has_first_output(frame: &Option<Arc<Frame>>) -> bool {
    frame.as_ref().is_some_and(|frame| {
        frame.terminal.lines.iter().any(|line| {
            let text: String = line.runs.iter().map(|run| run.text.as_str()).collect();
            text.contains("first session")
        })
    })
}

#[cfg(unix)]
#[tokio::test]
async fn preview_publishes_local_pty_output_and_releases_worker_on_shell_exit() {
    let settings = AppSettings {
        terminal: TerminalSettings {
            local_shell: "/bin/sh".into(),
            ..TerminalSettings::default()
        },
        ..AppSettings::default()
    };
    let workers = tokio::sync::watch::Sender::new(());
    let wakes = Arc::new(AtomicUsize::new(0));
    let workspace_wakes = Arc::new(AtomicUsize::new(0));
    let refresh = watch::Sender::new(RefreshPolicy::new(&settings.appearance, true));
    let mut session = Session::start(
        &tokio::runtime::Handle::current(),
        workers.subscribe(),
        TerminalOptions::new(
            &settings,
            TerminalQueryPalette::default(),
            refresh.subscribe(),
        ),
        Launch::Local,
        String::new(),
        {
            let wakes = wakes.clone();
            let workspace_wakes = workspace_wakes.clone();
            move |wake| {
                let count = match wake {
                    Wake::Tab => &wakes,
                    Wake::Workspace => &workspace_wakes,
                };
                count.fetch_add(1, Ordering::Relaxed);
            }
        },
    );
    session.set_visible(false);
    timeout(Duration::from_secs(5), session.frames.changed())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    session
        .intents()
        .send(Intent::PasteClipboard(Some(
            concat!(
                "printf '%s%s\\n' axssh- \"$TERM_PROGRAM\"; ",
                "printf '\\033_Ga=T,t=d,i=10,f=24,s=1,v=1,c=1,r=1,C=1,q=2;/wAA\\033\\\\\\n'"
            )
            .into(),
        )))
        .await
        .unwrap();
    session
        .intents()
        .send(Intent::Key(
            TerminalKey::Return,
            TerminalModifiers::default(),
        ))
        .await
        .unwrap();

    timeout(Duration::from_secs(5), async {
        while session.frames.changed().await.is_ok() {
            let frame = session.frames.borrow_and_update();
            let Some(frame) = frame.as_ref() else {
                continue;
            };
            let advertised_graphics = frame.terminal.lines.iter().any(|line| {
                let text: String = line.runs.iter().map(|run| run.text.as_str()).collect();
                text.trim_end().ends_with("axssh-AxSSH-KittyGraphics")
            });
            let received_graphic = frame
                .terminal
                .lines
                .iter()
                .flat_map(|line| &line.images)
                .any(|span| span.tile.image.rgba.as_ref() == [255, 0, 0, 255]);
            if advertised_graphics && received_graphic {
                return;
            }
            assert!(!frame.exited(), "local PTY exited before displaying output");
        }
        panic!("the preview stopped publishing terminal snapshots");
    })
    .await
    .expect("local PTY advertised Kitty Graphics and published the image");
    assert_eq!(wakes.load(Ordering::Relaxed), 1);

    for (command, expected) in [
        ("printf '\\033]2;build\\007'", Some("build")),
        ("printf '\\033]2;\\007'", None),
    ] {
        session
            .intents()
            .send(Intent::Commit(command.into()))
            .await
            .unwrap();
        session
            .intents()
            .send(Intent::Key(
                TerminalKey::Return,
                TerminalModifiers::default(),
            ))
            .await
            .unwrap();
        timeout(Duration::from_secs(5), async {
            loop {
                session.frames.changed().await.unwrap();
                if session
                    .frames
                    .borrow_and_update()
                    .as_ref()
                    .is_some_and(|frame| frame.title.as_deref() == expected)
                {
                    break;
                }
            }
        })
        .await
        .expect("OSC title change reached the preview");
    }
    // Hidden terminal output remains coalesced, while each title change wakes the bar.
    timeout(Duration::from_secs(5), async {
        while wakes.load(Ordering::Relaxed) < 3 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the tab bar was woken for both title changes");
    assert_eq!(wakes.load(Ordering::Relaxed), 3);

    session
        .intents()
        .send(Intent::Commit("exit".into()))
        .await
        .unwrap();
    session
        .intents()
        .send(Intent::Key(
            TerminalKey::Return,
            TerminalModifiers::default(),
        ))
        .await
        .unwrap();
    timeout(Duration::from_secs(9), workers.closed())
        .await
        .expect("exiting the shell released the worker while the view still exists");
    let frame = session.frames.borrow();
    let frame = frame.as_ref().unwrap();
    assert_eq!(frame.end, Some(End::ShellExited));
    assert!(frame.recovery.is_none());
    assert_eq!(workspace_wakes.load(Ordering::Relaxed), 1);
}

#[test]
fn copy_survives_unrelated_output_but_rejects_overwritten_rows() {
    let mut terminal = TerminalModel::new(40, 8, 100);
    terminal.process(b"hello");
    let visible = terminal.snapshot();
    let selection = Selection {
        start: (0, 4),
        end: (0, 0),
    };
    for (output, expected) in [("\r\nprogress", Some("hello")), ("\x1b[1;1Hother", None)] {
        let source = CopySource::capture(&visible, selection).unwrap();
        terminal.process(output.as_bytes());
        let current = terminal.snapshot();
        let (reply, mut receive) = oneshot::channel();
        source.complete(&current, &terminal, selection, reply);
        assert_eq!(receive.try_recv().ok().as_deref(), expected);
    }
}
