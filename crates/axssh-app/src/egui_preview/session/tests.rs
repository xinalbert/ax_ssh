use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::Semaphore;
use tokio::time::timeout;

use super::*;

#[tokio::test]
async fn preview_publishes_local_pty_output_and_releases_worker_on_close() {
    let settings = TerminalSettings {
        local_shell: "/bin/sh".into(),
        ..TerminalSettings::default()
    };
    let workers = Arc::new(Semaphore::new(1));
    let wakes = Arc::new(AtomicUsize::new(0));
    let mut session = Session::start(
        &tokio::runtime::Handle::current(),
        workers.clone().try_acquire_owned().unwrap(),
        &settings,
        TerminalQueryPalette::default(),
        &AppearanceSettings::default(),
        Launch::Local,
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
        .send(Intent::Commit(
            "printf '%s%s\\n' axssh- \"$TERM_PROGRAM\"".into(),
        ))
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

    drop(session);
    let _permit = timeout(Duration::from_secs(9), workers.acquire())
        .await
        .expect("closing the preview released the worker")
        .unwrap();
}
