//! Terminal output application boundary.

use super::*;

pub(in crate::app) fn process_terminal_output(
    terminal: &mut TerminalTabState,
    data: &[u8],
) -> Result<TerminalOutputEffects> {
    let previous_progress = terminal
        .terminal
        .as_ref()
        .and_then(TerminalModel::shell_progress);
    let previous_file_offer = terminal
        .terminal
        .as_ref()
        .and_then(TerminalModel::file_transfer_offer);
    let previous_size = terminal.terminal.as_ref().map(TerminalModel::backend_size);
    let (was_synchronized, previous_sync_revision) = terminal
        .terminal
        .as_ref()
        .map(|model| {
            (
                model.synchronized_output_remaining().is_some(),
                model.synchronized_output_revision(),
            )
        })
        .unwrap_or_default();
    let previous_selection_revision = terminal
        .terminal
        .as_ref()
        .map(TerminalModel::selection_invalidation_revision);
    let model = terminal
        .terminal
        .as_mut()
        .context("terminal tab has no terminal model")?;
    let mut responses = model.process_with_responses(data);
    let title_update = model.take_title_update();
    let bell = model.take_bell();
    let clipboard_store = model.take_clipboard_store();
    let clipboard_formatter = model.take_clipboard_load();
    let notification = model.take_desktop_notification();
    let mime_clipboard = model.take_mime_clipboard_effect();
    let file_offer = model.file_transfer_offer();
    let file_offer_changed = previous_file_offer != file_offer;
    let file_save = model.take_file_transfer_save();
    let connection = terminal.connection_id();
    if let Some(model) = terminal.terminal.as_ref() {
        let size = model.backend_size();
        if previous_size != Some(size)
            && let Some(worker) = terminal.worker.as_ref()
        {
            worker
                .request_resize_with_pixels(
                    size.columns(),
                    size.rows(),
                    size.pixel_width(),
                    size.pixel_height(),
                )
                .context("cannot queue protocol-selected terminal size")?;
        }
        if previous_size != Some(size)
            || previous_selection_revision != Some(model.selection_invalidation_revision())
        {
            terminal.discard_pending_terminal_snapshot();
            terminal.invalidate_selection();
        }
    }
    let progress_changed = previous_progress
        != terminal
            .terminal
            .as_ref()
            .and_then(TerminalModel::shell_progress);
    let clipboard_permission_generation = terminal
        .terminal
        .as_ref()
        .map(TerminalModel::osc52_permission_generation)
        .unwrap_or_default();
    let clipboard_generation = terminal.reconnect_generation;
    if !data.is_empty() {
        terminal.defer_output_presentation();
    }
    let (presentation_hold, sync_revision) = terminal
        .terminal
        .as_ref()
        .map(|model| {
            (
                model.synchronized_output_remaining(),
                model.synchronized_output_revision(),
            )
        })
        .unwrap_or_default();
    if was_synchronized || sync_revision != previous_sync_revision {
        terminal.defer_synchronized_presentation();
    }
    let mut clipboard_read_requested = clipboard_formatter
        .and_then(|formatter| {
            terminal.offer_clipboard_read(state::ClipboardReadRequest::Text(formatter))
        })
        .is_some();
    let mime_clipboard = match mime_clipboard {
        Some(ax_ssh::terminal::MimeClipboardEffect::Read(request)) if !request.discover => {
            if terminal
                .offer_clipboard_read(state::ClipboardReadRequest::Mime(request))
                .is_some()
            {
                clipboard_read_requested = true;
            } else {
                responses
                    .push(ax_ssh::terminal::mime_clipboard_status("read", "EBUSY").into_bytes());
            }
            None
        }
        effect => effect,
    };
    let notification = notification.map(|message| (terminal.connection_id(), message));
    if !responses.is_empty() {
        let worker = terminal
            .worker
            .as_ref()
            .context("terminal protocol response has no transport worker")?;
        for response in responses {
            worker
                .request_send_kind(response, state::terminal::TerminalInputKind::Protocol)
                .context("cannot queue terminal protocol response")?;
        }
    }
    Ok(TerminalOutputEffects {
        progress_changed,
        presentation_hold,
        title_update,
        bell,
        clipboard_store,
        clipboard_generation,
        clipboard_permission_generation,
        clipboard_read_requested,
        notification,
        mime_clipboard,
        file_offer_changed,
        file_offer: file_offer
            .filter(|_| file_offer_changed)
            .map(|key| (connection, key)),
        file_save: file_save.map(|file| (connection, file)),
    })
}

#[derive(Default)]
pub(in crate::app) struct TerminalOutputEffects {
    progress_changed: bool,
    pub(in crate::app) presentation_hold: Option<Duration>,
    pub(in crate::app) title_update: Option<Option<String>>,
    pub(in crate::app) bell: bool,
    pub(in crate::app) clipboard_store: Option<String>,
    pub(in crate::app) clipboard_generation: u64,
    pub(in crate::app) clipboard_permission_generation: u64,
    pub(in crate::app) clipboard_read_requested: bool,
    file_offer_changed: bool,
    file_offer: Option<(
        state::TerminalConnectionId,
        ax_ssh::terminal::FileTransferKey,
    )>,
    file_save: Option<(
        state::TerminalConnectionId,
        ax_ssh::terminal::FileTransferSave,
    )>,
    mime_clipboard: Option<ax_ssh::terminal::MimeClipboardEffect>,
    notification: Option<(
        state::TerminalConnectionId,
        ax_ssh::terminal::TerminalNotification,
    )>,
}

pub(in crate::app) fn apply_terminal_output_effects(
    state: &Arc<Mutex<AppState>>,
    ui: &slint::Weak<AppWindow>,
    tab_id: Uuid,
    effects: TerminalOutputEffects,
) {
    if effects.file_offer_changed {
        refresh_workspace(ui, state);
        if let Some((connection, key)) = effects.file_offer {
            super::file_transfer::expire_offer(state, ui, tab_id, connection, key);
        }
    }
    if let Some((connection, file)) = effects.file_save {
        super::file_transfer::save(state, ui, tab_id, connection, file);
    }
    if let Some((connection, notification)) = effects.notification {
        super::notifications::deliver(state, tab_id, connection, notification);
    }
    if let Some(effect) = effects.mime_clipboard {
        super::clipboard::apply_mime_clipboard(
            state,
            ui,
            tab_id,
            effects.clipboard_generation,
            effects.clipboard_permission_generation,
            effect,
        );
    }
    if !effects.progress_changed
        && effects.title_update.is_none()
        && !effects.bell
        && effects.clipboard_store.is_none()
        && !effects.clipboard_read_requested
    {
        return;
    }
    if let Some(text) = effects.clipboard_store {
        let state = state.clone();
        let generation = effects.clipboard_generation;
        let permission_generation = effects.clipboard_permission_generation;
        dispatch_ui(ui, move |ui| {
            let allowed = state.lock().ok().is_some_and(|app| {
                app.sessions.settings.terminal.osc52_clipboard
                    && app.terminal(tab_id).is_some_and(|t| {
                        t.reconnect_generation == generation
                            && t.terminal.as_ref().is_some_and(|model| {
                                model.osc52_clipboard_enabled()
                                    && model.osc52_permission_generation() == permission_generation
                            })
                            && t.connected
                            && t.worker_running
                    })
            });
            if allowed {
                let _written = set_platform_clipboard_text(ui, &text);
            }
        });
    }
    let title_changed = match state.lock() {
        Ok(mut app) => effects
            .title_update
            .map(|title| app.apply_terminal_title(tab_id, title))
            .unwrap_or(false),
        Err(_) => false,
    };
    if effects.clipboard_read_requested {
        let request = state.lock().ok().and_then(|app| {
            app.terminal(tab_id)
                .and_then(TerminalTabState::clipboard_read_key)
        });
        if let Some((token, generation)) = request {
            refresh_workspace(ui, state);
            schedule_osc52_clipboard_read_timeout(
                state.clone(),
                ui.clone(),
                tab_id,
                token,
                generation,
            );
        }
    }
    if title_changed || effects.bell {
        refresh_workspace(ui, state);
    } else if effects.progress_changed {
        view::refresh_workspace_tabs(ui, state);
    }
}
