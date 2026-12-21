use std::sync::Arc;
use std::time::Duration;

use axssh_config::config::{AppearanceSettings, TerminalSettings};
use axssh_core::terminal_dimensions::{TerminalGridMetrics, TerminalSize};
use axssh_terminal::terminal::{
    TerminalKey, TerminalModel, TerminalModifiers, TerminalQueryPalette, TerminalSnapshot,
};
use tokio::sync::{OwnedSemaphorePermit, mpsc, oneshot, watch};
use tokio::time::{Instant, sleep_until};

use backend::{Backend, Event};

mod backend;
pub(super) mod ssh;

pub(super) type Cell = (usize, usize);

pub(super) enum Launch {
    Local,
    Ssh(Box<ssh::Job>),
}

#[derive(Clone, Copy)]
pub(super) struct Selection {
    pub(super) start: Cell,
    pub(super) end: Cell,
}

pub(super) enum Intent {
    Key(TerminalKey, TerminalModifiers),
    Commit(String),
    Paste(String),
    Resize(TerminalGridMetrics),
    Scroll(i32),
    Focus(bool),
    Copy {
        revision: u64,
        selection: Selection,
        reply: oneshot::Sender<String>,
    },
}

pub(super) struct Frame {
    pub(super) revision: u64,
    pub(super) terminal: TerminalSnapshot,
    pub(super) exited: bool,
    pub(super) notice: Option<String>,
    pub(super) title: Option<Arc<str>>,
}

pub(super) struct Session {
    pub(super) intents: mpsc::Sender<Intent>,
    pub(super) frames: watch::Receiver<Option<Arc<Frame>>>,
    visible: watch::Sender<bool>,
}

impl Session {
    pub(super) fn start(
        runtime: &tokio::runtime::Handle,
        permit: OwnedSemaphorePermit,
        settings: &TerminalSettings,
        palette: TerminalQueryPalette,
        appearance: &AppearanceSettings,
        launch: Launch,
        wake_ui: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (intents, intent_rx) = mpsc::channel(32);
        let (frame_tx, frames) = watch::channel(None);
        let (visible, visibility) = watch::channel(true);
        let interval = |fps: u16| Duration::from_secs(1) / u32::from(fps.clamp(1, 60));
        let options = TerminalOptions {
            settings: settings.clone(),
            palette,
            focused: interval(appearance.focused_terminal_refresh_fps),
            hidden: interval(appearance.unfocused_terminal_refresh_fps),
        };
        runtime.spawn(async move {
            run_session(options, launch, &wake_ui, intent_rx, frame_tx, visibility).await;
            drop(permit);
            wake_ui();
        });
        Self {
            intents,
            frames,
            visible,
        }
    }

    pub(super) fn set_visible(&self, visible: bool) {
        self.visible.send_replace(visible);
    }

    pub(super) fn disconnect(&mut self) {
        // The worker owns shutdown. Dropping this receive end signals it without
        // waiting on the UI thread, including during trust or authentication.
        self.frames = watch::channel(None).1;
    }
}

struct TerminalOptions {
    settings: TerminalSettings,
    palette: TerminalQueryPalette,
    focused: Duration,
    hidden: Duration,
}

async fn run_session(
    options: TerminalOptions,
    launch: Launch,
    wake_ui: &impl Fn(),
    mut intents: mpsc::Receiver<Intent>,
    frames: watch::Sender<Option<Arc<Frame>>>,
    mut visibility: watch::Receiver<bool>,
) {
    let size = TerminalSize::model(
        options.settings.default_columns.into(),
        options.settings.default_rows.into(),
    );
    let mut terminal = TerminalModel::new(
        size.columns() as usize,
        size.rows() as usize,
        options.settings.scrollback_lines as usize,
    );
    terminal.disable_kitty_graphics();
    terminal.set_query_palette(options.palette);
    let mut shell = match launch {
        Launch::Local => Backend::local(options.settings.local_shell, size),
        Launch::Ssh(job) => match job
            .connect(ssh::Target::Terminal(size), &frames, wake_ui)
            .await
        {
            Ok(connection) => Backend::Ssh(connection.worker, connection.events),
            Err(notice) => {
                frames.send_replace(Some(Arc::new(Frame {
                    revision: 1,
                    terminal: terminal.snapshot(),
                    exited: true,
                    notice: Some(notice),
                    title: None,
                })));
                wake_ui();
                return;
            }
        },
    };
    let mut revision = 0_u64;
    let mut changed_since_frame = true;
    let mut next_frame = Instant::now();
    let mut notice = None;
    let mut exited = false;
    let mut title = None;

    loop {
        let sync_remaining = terminal.synchronized_output_remaining();
        let deadline = sync_remaining
            .map(|remaining| next_frame.max(Instant::now() + remaining))
            .unwrap_or(next_frame);
        tokio::select! {
            _ = frames.closed() => break,
            result = visibility.changed() => {
                if result.is_err() { break; }
                if *visibility.borrow_and_update() { next_frame = Instant::now(); }
            }
            _ = sleep_until(deadline), if changed_since_frame => {
                if sync_remaining.is_some() {
                    terminal.expire_synchronized_output();
                }
                revision = revision.wrapping_add(1);
                if let Some(update) = terminal.take_title_update() {
                    title = update.and_then(|value| {
                        let value = value.trim();
                        (!value.is_empty()).then(|| Arc::<str>::from(value))
                    });
                }
                let previous = frames.send_replace(Some(Arc::new(Frame {
                    revision,
                    terminal: terminal.snapshot(),
                    exited,
                    notice: notice.clone(),
                    title: title.clone(),
                })));
                let visible = *visibility.borrow();
                // The tab bar displays title and connection changes for hidden sessions.
                if visible || exited || previous.is_none_or(|frame| frame.title != title) { wake_ui(); }
                changed_since_frame = false;
                next_frame = Instant::now() + if visible { options.focused } else { options.hidden };
                if exited { break; }
            }
            event = shell.next(), if !exited => {
                changed_since_frame = true;
                match event {
                    Some(Event::Output(chunk)) => {
                        for reply in terminal.process_with_responses(&chunk.data) {
                            if shell.send(reply).is_err() {
                                notice = Some("The terminal input queue could not accept a reply.".into());
                            }
                        }
                    }
                    Some(Event::Finished(reason)) => {
                        notice = Some(reason);
                        exited = true;
                    }
                    None => {
                        notice = Some("The terminal disconnected.".into());
                        exited = true;
                    }
                }
            }
            intent = intents.recv(), if !exited => {
                let Some(intent) = intent else { break; };
                match intent {
                    Intent::Copy { revision: visible_revision, selection, reply } => {
                        if visible_revision == revision && !changed_since_frame {
                            let (row, col) = selection.start;
                            let (end_row, end_col) = selection.end;
                            let _receiver_closed = reply.send(terminal.selection_text(row, col, end_row, end_col));
                        }
                        wake_ui();
                    }
                    intent => match apply_intent(&shell, &mut terminal, intent) {
                        Ok(changed) => changed_since_frame |= changed,
                        Err(_) => {
                            notice = Some("The terminal could not accept input or resize.".into());
                            changed_since_frame = true;
                        }
                    },
                }
            }
        }
    }

    shell.shutdown().await;
}

fn apply_intent(
    shell: &Backend,
    terminal: &mut TerminalModel,
    intent: Intent,
) -> anyhow::Result<bool> {
    let bytes = match intent {
        Intent::Focus(focused) => {
            if let Some(bytes) = terminal.encode_focus_event(focused) {
                shell.send(bytes)?;
            }
            return Ok(false);
        }
        Intent::Key(key, modifiers) => terminal.encode_input_key(&key, modifiers),
        Intent::Commit(text) => terminal
            .encode_text_commit(&text)
            .or_else(|| Some(text.into_bytes())),
        Intent::Paste(text) => {
            if let Some(bytes) = terminal.encode_paste(&text) {
                shell.paste(bytes)?;
                return Ok(terminal.scroll_to_bottom());
            }
            return Ok(false);
        }
        Intent::Resize(metrics) => {
            let size = metrics.size();
            let changed = terminal.resize(size.columns() as usize, size.rows() as usize);
            let size = terminal.size();
            let metrics = metrics.with_grid(size.columns() as usize, size.rows() as usize);
            shell.resize(metrics.size())?;
            for reply in terminal.set_grid_metrics(metrics) {
                shell.send(reply)?;
            }
            return Ok(changed);
        }
        Intent::Scroll(rows) => return Ok(terminal.scroll(rows)),
        Intent::Copy { .. } => return Ok(false),
    };
    if let Some(bytes) = bytes {
        shell.send(bytes)?;
        return Ok(terminal.scroll_to_bottom());
    }
    Ok(false)
}

#[cfg(all(test, unix))]
mod tests;
