//! User consent and local storage for terminal file receives.

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use ax_ssh::terminal::{FILE_TRANSFER_TIMEOUT, FileTransferKey, FileTransferSave};

use super::*;
use state::terminal::TerminalInputKind;

const MAX_SAVE_TASKS: usize = 4;
static SAVE_TASKS: AtomicUsize = AtomicUsize::new(0);

struct SaveTask;

impl SaveTask {
    fn acquire() -> Option<Self> {
        if SAVE_TASKS.fetch_add(1, Ordering::AcqRel) >= MAX_SAVE_TASKS {
            SAVE_TASKS.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Self)
    }
}

impl Drop for SaveTask {
    fn drop(&mut self) {
        SAVE_TASKS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn live_terminal(
    app: &mut AppState,
    tab_id: Uuid,
    connection: state::TerminalConnectionId,
) -> Option<&mut TerminalTabState> {
    let terminal = app.terminal_mut(tab_id)?;
    (terminal.connected && terminal.worker_running && terminal.connection_id() == connection)
        .then_some(terminal)
}

pub(super) fn file_transfer_decision(
    router: &WindowRouter,
    window_id: Uuid,
    tab_id: Uuid,
    state: &Arc<Mutex<AppState>>,
    ui: &slint::Weak<AppWindow>,
    decision: (u64, bool),
) -> bool {
    let decided = state.lock().ok().is_some_and(|mut app| {
        if !router.owns_terminal_pane(window_id, tab_id, &app) {
            return false;
        }
        let Some(terminal) = app.terminal_mut(tab_id) else {
            return false;
        };
        if !terminal.connected || !terminal.worker_running {
            return false;
        }
        let Some(model) = terminal.terminal.as_mut() else {
            return false;
        };
        let Some(key) = model.file_transfer_offer() else {
            return false;
        };
        if key.nonce() != decision.0 {
            return false;
        }
        let Some(response) = model.decide_file_transfer(key, decision.1) else {
            return false;
        };
        let Some(worker) = &terminal.worker else {
            return false;
        };
        if let Err(error) = worker.request_send_kind(response, TerminalInputKind::Protocol) {
            tracing::debug!(%error, "cannot queue file-transfer decision");
        }
        true
    });
    if decided {
        refresh_workspace(ui, state);
    }
    decided
}

pub(super) fn expire_offer(
    state: &Arc<Mutex<AppState>>,
    ui: &slint::Weak<AppWindow>,
    tab_id: Uuid,
    connection: state::TerminalConnectionId,
    key: FileTransferKey,
) {
    let Ok(runtime) = Handle::try_current() else {
        return;
    };
    let state = Arc::downgrade(state);
    let ui = ui.clone();
    runtime.spawn(async move {
        tokio::time::sleep(FILE_TRANSFER_TIMEOUT).await;
        let Some(state) = state.upgrade() else {
            return;
        };
        let expired = state.lock().ok().is_some_and(|mut app| {
            let Some(terminal) = live_terminal(&mut app, tab_id, connection) else {
                return false;
            };
            let Some(response) = terminal
                .terminal
                .as_mut()
                .and_then(|model| model.expire_file_transfer(key))
            else {
                return false;
            };
            if let Some(worker) = &terminal.worker
                && let Err(error) = worker.request_send_kind(response, TerminalInputKind::Protocol)
            {
                tracing::debug!(%error, "cannot queue file-transfer timeout");
            }
            true
        });
        if expired {
            refresh_workspace(&ui, &state);
        }
    });
}

pub(super) fn save(
    state: &Arc<Mutex<AppState>>,
    ui: &slint::Weak<AppWindow>,
    tab_id: Uuid,
    connection: state::TerminalConnectionId,
    file: FileTransferSave,
) {
    let (Ok(runtime), Some(task)) = (Handle::try_current(), SaveTask::acquire()) else {
        complete(state, tab_id, connection, file.key, "EBUSY", 0);
        return;
    };
    let state = Arc::clone(state);
    let ui = ui.clone();
    runtime.spawn_blocking(move || {
        let _task = task;
        let is_saving = || {
            state.lock().ok().is_some_and(|mut app| {
                live_terminal(&mut app, tab_id, connection)
                    .and_then(|terminal| terminal.terminal.as_ref())
                    .is_some_and(|model| model.file_transfer_is_saving(file.key))
            })
        };
        if !is_saving() {
            return;
        }
        let result = directories::UserDirs::new()
            .and_then(|dirs| dirs.download_dir().map(Path::to_path_buf))
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Downloads directory unavailable",
                )
            })
            .and_then(|directory| {
                save_exclusive(&directory, &file.file_name, &file.contents, is_saving)
            });
        let status = match result {
            Ok(()) => "OK",
            Err(ref error) => match error.kind() {
                std::io::ErrorKind::AlreadyExists => "EEXIST",
                std::io::ErrorKind::PermissionDenied => "EPERM",
                _ => "EIO",
            },
        };
        complete(
            &state,
            tab_id,
            connection,
            file.key,
            status,
            file.contents.len(),
        );
        if result.is_ok() {
            dispatch_ui(&ui, |ui| {
                ui.set_status("Terminal file saved to Downloads".into())
            });
        }
    });
}

fn save_exclusive(
    directory: &Path,
    name: &str,
    contents: &[u8],
    still_authorized: impl FnOnce() -> bool,
) -> std::io::Result<()> {
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(contents)?;
    temporary.as_file().sync_all()?;
    if !still_authorized() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Interrupted,
            "terminal receive canceled",
        ));
    }
    temporary.persist_noclobber(directory.join(name))?;
    Ok(())
}

fn complete(
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
    connection: state::TerminalConnectionId,
    key: FileTransferKey,
    status: &str,
    bytes: usize,
) {
    if let Ok(mut app) = state.lock()
        && let Some(terminal) = live_terminal(&mut app, tab_id, connection)
        && let Some(response) = terminal
            .terminal
            .as_mut()
            .and_then(|model| model.complete_file_transfer(key, status, bytes))
        && let Some(worker) = &terminal.worker
        && let Err(error) = worker.request_send_kind(response, TerminalInputKind::Protocol)
    {
        tracing::debug!(%error, "cannot queue file-transfer result");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc_extensions_file_storage_does_not_replace_or_publish_on_cancel() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        save_exclusive(path, "test.txt", b"original", || true).unwrap();
        let error = save_exclusive(path, "test.txt", b"other", || true).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(path.join("test.txt")).unwrap(), b"original");

        let error = save_exclusive(path, "canceled.txt", b"partial", || false).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
        assert_eq!(path.read_dir().unwrap().count(), 1);
    }
}
