use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::Semaphore;
use tokio::time::timeout;

use super::*;

#[tokio::test]
async fn preview_publishes_local_pty_output_and_releases_worker_on_close() {
    let settings = AppSettings {
        terminal: TerminalSettings {
            local_shell: "/bin/sh".into(),
            ..TerminalSettings::default()
        },
        ..AppSettings::default()
    };
    let workers = Arc::new(Semaphore::new(1));
    let wakes = Arc::new(AtomicUsize::new(0));
    let mut session = Session::start(
        &tokio::runtime::Handle::current(),
        workers.clone().try_acquire_owned().unwrap(),
        TerminalOptions::new(&settings, TerminalQueryPalette::default()),
        Launch::Local,
        String::new(),
        {
            let wakes = wakes.clone();
            move || {
                wakes.fetch_add(1, Ordering::Relaxed);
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
        .intents
        .send(Intent::PasteClipboard(Some(
            "printf '%s%s\\n' axssh- \"$TERM_PROGRAM\"".into(),
        )))
        .await
        .unwrap();
    session
        .intents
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
            if frame.terminal.lines.iter().any(|line| {
                let text: String = line.runs.iter().map(|run| run.text.as_str()).collect();
                text.trim_end().ends_with("axssh-AxSSH")
            }) {
                return;
            }
            assert!(!frame.exited, "local PTY exited before displaying output");
        }
        panic!("the preview stopped publishing terminal snapshots");
    })
    .await
    .expect("local PTY output reached the preview");
    assert_eq!(wakes.load(Ordering::Relaxed), 1);

    for (command, expected) in [
        ("printf '\\033]2;build\\007'", Some("build")),
        ("printf '\\033]2;\\007'", None),
    ] {
        session
            .intents
            .send(Intent::Commit(command.into()))
            .await
            .unwrap();
        session
            .intents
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

    drop(session);
    let _permit = timeout(Duration::from_secs(9), workers.acquire())
        .await
        .expect("closing the preview released the worker")
        .unwrap();
}
