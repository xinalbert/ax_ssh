//! Terminal clipboard application boundary.

use super::*;
use ax_ssh::terminal::{
    MAX_MIME_CLIPBOARD_BYTES, MimeClipboardEffect, MimeClipboardRead, mime_clipboard_status,
};
use std::sync::atomic::{AtomicBool, Ordering};

const OSC52_CLIPBOARD_READ_TIMEOUT: Duration = Duration::from_secs(20);

pub(super) fn schedule_osc52_clipboard_read_timeout(
    state: Arc<Mutex<AppState>>,
    ui: slint::Weak<AppWindow>,
    tab_id: Uuid,
    token: u64,
    generation: u64,
) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    runtime.spawn(async move {
        tokio::time::sleep(OSC52_CLIPBOARD_READ_TIMEOUT).await;
        let cleared = state.lock().ok().is_some_and(|mut app| {
            app.terminal_mut(tab_id)
                .is_some_and(|terminal| terminal.clear_clipboard_read(token, generation))
        });
        if cleared {
            refresh_workspace(&ui, &state);
        }
    });
}

pub(super) fn handle_osc52_clipboard_read(
    router: &WindowRouter,
    window_id: Uuid,
    tab_id: Uuid,
    state: &Arc<Mutex<AppState>>,
    ui: &slint::Weak<AppWindow>,
) -> bool {
    let Some(ui) = ui.upgrade() else {
        return false;
    };
    let mime = state.lock().ok().is_some_and(|app| {
        router.owns_terminal_pane(window_id, tab_id, &app)
            && app
                .terminal(tab_id)
                .is_some_and(|terminal| terminal.clipboard_mime_request().is_some())
    });
    if mime {
        return allow_mime_read(router, window_id, tab_id, state, &ui);
    }
    handle_osc52_clipboard_read_with(router, window_id, tab_id, state, &ui, || {
        platform_clipboard_text(&ui)
    })
}

// Keep system clipboard access outside the validation and response path so
// tests can exercise consent without touching the user's clipboard.
pub(in crate::app) fn handle_osc52_clipboard_read_with(
    router: &WindowRouter,
    window_id: Uuid,
    tab_id: Uuid,
    state: &Arc<Mutex<AppState>>,
    ui: &AppWindow,
    read: impl FnOnce() -> Result<String>,
) -> bool {
    let Some((token, generation)) = state.lock().ok().and_then(|app| {
        if !router.owns_terminal_pane(window_id, tab_id, &app) {
            return None;
        }
        app.terminal(tab_id)
            .and_then(TerminalTabState::clipboard_read_key)
    }) else {
        return false;
    };

    let text = match read() {
        Ok(text) if text.len() <= ax_ssh::terminal::MAX_OSC52_CLIPBOARD_BYTES => text,
        result => {
            let message = match result {
                Ok(_) => "Clipboard exceeds the OSC 52 limit (64 KiB)".to_owned(),
                Err(error) => format!("Cannot read clipboard: {error}"),
            };
            handle_osc52_clipboard_deny(router, window_id, tab_id, state, &ui.as_weak());
            ui.set_status(message.into());
            return false;
        }
    };
    let sent = {
        let Ok(mut app) = state.lock() else {
            return false;
        };
        if !router.owns_terminal_pane(window_id, tab_id, &app) {
            return false;
        }
        let Some(terminal) = app.terminal_mut(tab_id) else {
            return false;
        };
        if terminal.clipboard_read_key() != Some((token, generation)) {
            return false;
        }
        let Some(state::ClipboardReadRequest::Text(formatter)) =
            terminal.take_pending_clipboard_read()
        else {
            return false;
        };
        let Some(worker) = terminal.worker.as_ref() else {
            return false;
        };
        match worker.request_send_clipboard_response(formatter(&text).into_bytes()) {
            Ok(()) => true,
            Err(error) => {
                ui.set_status(format!("Cannot send clipboard: {error}").into());
                false
            }
        }
    };
    refresh_workspace(&ui.as_weak(), state);
    sent
}

pub(super) fn handle_osc52_clipboard_deny(
    router: &WindowRouter,
    window_id: Uuid,
    tab_id: Uuid,
    state: &Arc<Mutex<AppState>>,
    ui: &slint::Weak<AppWindow>,
) -> bool {
    let cleared = state.lock().ok().is_some_and(|mut app| {
        if !router.owns_terminal_pane(window_id, tab_id, &app) {
            return false;
        }
        app.terminal_mut(tab_id)
            .is_some_and(TerminalTabState::deny_pending_clipboard_read)
    });
    if cleared {
        refresh_workspace(ui, state);
    }
    cleared
}

fn read_mime(request: MimeClipboardRead) -> Vec<u8> {
    let result = with_clipboard(|clipboard| {
        let get = |result| match result {
            Ok(value) => Ok(Some(value)),
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(error) => Err(error),
        };
        let plain = if request.plain || request.discover {
            get(clipboard.get_text())?
        } else {
            None
        };
        let html = if request.html || request.discover {
            get(clipboard.get().html())?
        } else {
            None
        };
        Ok((plain, html))
    });
    let Ok((plain, html)) = result else {
        return mime_clipboard_status("read", "EPERM").into_bytes();
    };
    if !request.discover
        && plain.as_ref().map_or(0, String::len) + html.as_ref().map_or(0, String::len)
            > MAX_MIME_CLIPBOARD_BYTES
    {
        return mime_clipboard_status("read", "EBUSY").into_bytes();
    }
    request.response(plain, html)
}

fn allow_mime_read(
    router: &WindowRouter,
    window_id: Uuid,
    tab_id: Uuid,
    state: &Arc<Mutex<AppState>>,
    ui: &AppWindow,
) -> bool {
    let Some((key, request)) = state.lock().ok().and_then(|app| {
        if !router.owns_terminal_pane(window_id, tab_id, &app) {
            return None;
        }
        let terminal = app.terminal(tab_id)?;
        Some((
            terminal.clipboard_read_key()?,
            terminal.clipboard_mime_request()?,
        ))
    }) else {
        return false;
    };
    let response = read_mime(request);
    let sent = state.lock().ok().is_some_and(|mut app| {
        if !router.owns_terminal_pane(window_id, tab_id, &app) {
            return false;
        }
        let Some(terminal) = app.terminal_mut(tab_id) else {
            return false;
        };
        if terminal.clipboard_read_key() != Some(key)
            || terminal.take_pending_clipboard_read().is_none()
        {
            return false;
        }
        terminal
            .worker
            .as_ref()
            .is_some_and(|worker| worker.request_send_paste(response).is_ok())
    });
    refresh_workspace(&ui.as_weak(), state);
    sent
}

static MIME_CLIPBOARD_QUEUED: AtomicBool = AtomicBool::new(false);

struct MimeClipboardDispatch;

impl Drop for MimeClipboardDispatch {
    fn drop(&mut self) {
        MIME_CLIPBOARD_QUEUED.store(false, Ordering::Release);
    }
}

fn allowed_terminal(
    app: &AppState,
    tab_id: Uuid,
    generation: u64,
    permission: u64,
) -> Option<&TerminalTabState> {
    let terminal = app.terminal(tab_id)?;
    let model = terminal.terminal.as_ref()?;
    (app.sessions.settings.terminal.osc52_clipboard
        && terminal.connected
        && terminal.worker_running
        && terminal.reconnect_generation == generation
        && model.osc52_permission_generation() == permission
        && model.osc52_clipboard_enabled())
    .then_some(terminal)
}

pub(super) fn apply_mime_clipboard(
    state: &Arc<Mutex<AppState>>,
    ui: &slint::Weak<AppWindow>,
    tab_id: Uuid,
    generation: u64,
    permission: u64,
    effect: MimeClipboardEffect,
) {
    if MIME_CLIPBOARD_QUEUED.swap(true, Ordering::AcqRel) {
        if let Ok(app) = state.lock()
            && let Some(worker) = allowed_terminal(&app, tab_id, generation, permission)
                .and_then(|terminal| terminal.worker.as_ref())
        {
            let kind = if matches!(effect, MimeClipboardEffect::Read(_)) {
                "read"
            } else {
                "write"
            };
            let response = mime_clipboard_status(kind, "EBUSY").into_bytes();
            if let Err(error) =
                worker.request_send_kind(response, state::terminal::TerminalInputKind::Protocol)
            {
                tracing::debug!(%error, "cannot queue clipboard busy response");
            }
        }
        return;
    }
    let dispatch = MimeClipboardDispatch;
    let state = Arc::clone(state);
    dispatch_ui(ui, move |_| {
        let _dispatch = dispatch;
        if !state
            .lock()
            .ok()
            .is_some_and(|app| allowed_terminal(&app, tab_id, generation, permission).is_some())
        {
            return;
        }
        let response = match effect {
            MimeClipboardEffect::Read(request) => read_mime(request),
            MimeClipboardEffect::Write(contents) => {
                let written = with_clipboard(|clipboard| {
                    if let Some(html) = contents.html {
                        clipboard.set_html(html, contents.plain)?;
                    } else if let Some(plain) = contents.plain {
                        clipboard.set_text(plain)?;
                    }
                    Ok(())
                });
                mime_clipboard_status("write", if written.is_ok() { "DONE" } else { "EIO" })
                    .into_bytes()
            }
        };
        if let Ok(app) = state.lock()
            && let Some(worker) = allowed_terminal(&app, tab_id, generation, permission)
                .and_then(|terminal| terminal.worker.as_ref())
            && let Err(error) = worker.request_send_paste(response)
        {
            tracing::debug!(%error, "cannot queue MIME clipboard response");
        }
    });
}

#[cfg(test)]
mod tests;
