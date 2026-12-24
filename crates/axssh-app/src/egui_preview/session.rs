use std::sync::Arc;
use std::time::Duration;

use axssh_config::config::{AppSettings, TerminalSettings, X11Settings};
use axssh_core::terminal_dimensions::{TerminalGridMetrics, TerminalSize};
use axssh_terminal::terminal::{
    TerminalKey, TerminalModel, TerminalModifiers, TerminalMouseEvent, TerminalQueryPalette,
    TerminalSnapshot, TerminalViewportMode,
};
use tokio::sync::{OwnedSemaphorePermit, mpsc, oneshot, watch};
use tokio::time::{Instant, sleep_until};

use backend::{Backend, Event};

use super::forwarding;
use super::remote_command::{Failure, Outcome, Request};

mod backend;
mod clipboard;
pub(super) mod latency;
pub(super) mod links;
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
    PasteClipboard(Option<String>),
    Resize(TerminalGridMetrics),
    Scroll(i32),
    Mouse {
        event: TerminalMouseEvent,
        pixels: (usize, usize),
        steps: u8,
    },
    Focus(bool),
    Select {
        revision: u64,
        cell: Cell,
        line: bool,
        reply: oneshot::Sender<Selection>,
    },
    Copy {
        revision: u64,
        selection: Selection,
        reply: oneshot::Sender<String>,
    },
    OpenLink {
        revision: u64,
        cell: Cell,
        reply: oneshot::Sender<RemotePath>,
    },
    RemoteCommand(Request),
    Forwarding(forwarding::Request, forwarding::Reply),
}

pub(super) struct RemotePath {
    pub(super) profile_id: uuid::Uuid,
    pub(super) endpoint: ssh::Endpoint,
    pub(super) path: String,
}

pub(super) struct Frame {
    pub(super) revision: u64,
    pub(super) terminal: TerminalSnapshot,
    pub(super) links: links::Links,
    pub(super) exited: bool,
    pub(super) notice: Option<String>,
    pub(super) paste_failure: Option<clipboard::Failure>,
    pub(super) forwarding: ForwardingStatus,
    pub(super) title: Option<Arc<str>>,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct ForwardingStatus {
    pub(super) x11: Option<X11Status>,
    pub(super) agent_unavailable: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum X11Status {
    Enabled,
    Unavailable(Arc<str>),
}

pub(super) struct Session {
    pub(super) intents: mpsc::Sender<Intent>,
    pub(super) frames: watch::Receiver<Option<Arc<Frame>>>,
    visible: watch::Sender<bool>,
    pub(super) workspace_text: watch::Receiver<Arc<str>>,
    pub(super) latency: latency::Latency,
}

struct Updates {
    frames: watch::Sender<Option<Arc<Frame>>>,
    history: watch::Sender<Arc<str>>,
    latency: latency::Publisher,
}

impl Session {
    #[cfg(test)]
    pub(super) fn fixture(
        frame: Frame,
    ) -> (
        Self,
        watch::Sender<Option<Arc<Frame>>>,
        mpsc::Receiver<Intent>,
    ) {
        let (intents, input) = mpsc::channel(32);
        let (updates, frames) = watch::channel(Some(Arc::new(frame)));
        let (visible, _) = watch::channel(true);
        (
            Self {
                intents,
                frames,
                visible,
                workspace_text: watch::channel(Arc::<str>::from("")).1,
                latency: latency::Latency::channel().0,
            },
            updates,
            input,
        )
    }

    pub(super) fn start(
        runtime: &tokio::runtime::Handle,
        permit: OwnedSemaphorePermit,
        options: TerminalOptions,
        launch: Launch,
        restored_text: String,
        wake_ui: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (intents, intent_rx) = mpsc::channel(32);
        let (frame_tx, frames) = watch::channel(None);
        let (visible, visibility) = watch::channel(true);
        let (history, workspace_text) = watch::channel(Arc::<str>::from(restored_text));
        let (latency, publisher) = latency::Latency::channel();
        runtime.spawn(async move {
            run_session(
                options,
                launch,
                &wake_ui,
                intent_rx,
                visibility,
                Updates {
                    frames: frame_tx,
                    history,
                    latency: publisher,
                },
            )
            .await;
            drop(permit);
            wake_ui();
        });
        Self {
            intents,
            frames,
            visible,
            workspace_text,
            latency,
        }
    }

    pub(super) fn set_visible(&self, visible: bool) {
        self.visible.send_replace(visible);
    }

    pub(super) fn disconnect(&mut self) {
        // The worker owns shutdown. Dropping this receive end signals it without
        // waiting on the UI thread, including during trust or authentication.
        self.frames = watch::channel(None).1;
        self.latency = latency::Latency::channel().0;
    }
}

pub(super) struct TerminalOptions {
    settings: TerminalSettings,
    x11: X11Settings,
    palette: TerminalQueryPalette,
    focused: Duration,
    hidden: Duration,
}

impl TerminalOptions {
    pub(super) fn new(settings: &AppSettings, palette: TerminalQueryPalette) -> Self {
        let interval = |fps: u16| Duration::from_secs(1) / u32::from(fps.clamp(1, 60));
        Self {
            settings: settings.terminal.clone(),
            x11: settings.x11.clone(),
            palette,
            focused: interval(settings.appearance.focused_terminal_refresh_fps),
            hidden: interval(settings.appearance.unfocused_terminal_refresh_fps),
        }
    }
}

async fn run_session(
    options: TerminalOptions,
    launch: Launch,
    wake_ui: &impl Fn(),
    mut intents: mpsc::Receiver<Intent>,
    mut visibility: watch::Receiver<bool>,
    Updates {
        frames,
        history,
        mut latency,
    }: Updates,
) {
    let size = TerminalSize::model(
        options.settings.default_columns.into(),
        options.settings.default_rows.into(),
    );
    let restored = history.borrow().clone();
    let mut terminal = if restored.is_empty() {
        TerminalModel::new(
            size.columns() as usize,
            size.rows() as usize,
            options.settings.scrollback_lines as usize,
        )
    } else {
        let mut terminal = TerminalModel::from_text(
            &restored,
            size.columns() as usize,
            size.rows() as usize,
            options.settings.scrollback_lines as usize,
        );
        terminal.process(b"\r\n");
        terminal
    };
    terminal.disable_kitty_graphics();
    terminal.set_query_palette(options.palette);
    let mut forwarding = backend::Forwarding::default();
    let connection = match &launch {
        Launch::Local => None,
        Launch::Ssh(job) => job.endpoint().map(|endpoint| (job.profile_id(), endpoint)),
    };
    let peer = connection
        .as_ref()
        .map(|(_, endpoint)| endpoint.host.as_str());
    let mut system_probe = None;
    let mut shell = match launch {
        Launch::Local => Backend::local(options.settings.local_shell, size),
        Launch::Ssh(job) => {
            let rules = job.enabled_forwards();
            match job
                .connect(
                    ssh::Target::Terminal {
                        size,
                        x11: options.x11,
                    },
                    &frames,
                    wake_ui,
                )
                .await
            {
                Ok(connection) => {
                    system_probe = connection.system_probe;
                    connection
                        .worker
                        .set_latency_foreground(latency.foreground());
                    latency.connected(wake_ui);
                    let backend = Backend::Ssh(connection.worker, connection.events);
                    for rule in rules {
                        backend.forward(forwarding::Request::Start(rule), None, &mut forwarding);
                    }
                    backend
                }
                Err(notice) => {
                    frames.send_replace(Some(Arc::new(Frame {
                        revision: 1,
                        terminal: terminal.snapshot(),
                        links: links::Links::default(),
                        exited: true,
                        notice: Some(notice),
                        paste_failure: None,
                        forwarding: ForwardingStatus::default(),
                        title: None,
                    })));
                    wake_ui();
                    return;
                }
            }
        }
    };
    let mut revision = 0_u64;
    let mut changed_since_frame = true;
    let mut next_frame = Instant::now();
    let mut notice = None;
    let mut clipboard = clipboard::Clipboard::default();
    let mut paste_failure = None;
    let mut forwarding_status = ForwardingStatus::default();
    let mut exited = false;
    let mut title = None;
    let mut history_dirty = false;
    let mut next_history = Instant::now() + Duration::from_secs(2);
    let mut browser: Option<tokio::task::JoinHandle<()>> = None;
    let mut command: Option<backend::RemoteCommand> = None;

    loop {
        let sync_remaining = terminal.synchronized_output_remaining();
        let deadline = sync_remaining
            .map(|remaining| next_frame.max(Instant::now() + remaining))
            .unwrap_or(next_frame);
        tokio::select! {
            _ = frames.closed() => break,
            _ = sleep_until(next_history), if history_dirty => {
                publish_history(&history, &terminal);
                history_dirty = false;
                next_history = Instant::now() + Duration::from_secs(2);
            }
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
                let snapshot = terminal.snapshot();
                let links = links::Links::from_terminal(&terminal, &snapshot, peer);
                let previous = frames.send_replace(Some(Arc::new(Frame {
                    revision,
                    terminal: snapshot,
                    links,
                    exited,
                    notice: notice.clone(),
                    paste_failure,
                    forwarding: forwarding_status.clone(),
                    title: title.clone(),
                })));
                if exited { latency.disconnected(); }
                let visible = *visibility.borrow();
                // The tab bar displays title and connection changes for hidden sessions.
                if visible || exited || previous.is_none_or(|frame| {
                    frame.title != title || frame.forwarding != forwarding_status
                }) {
                    wake_ui();
                }
                changed_since_frame = false;
                next_frame = Instant::now() + if visible { options.focused } else { options.hidden };
                if exited { break; }
            }
            foreground = latency.foreground_changed(), if !exited => {
                shell.set_latency_foreground(foreground);
            }
            paste = clipboard.pending.join_next(), if !exited && !clipboard.pending.is_empty() => {
                if frames.is_closed() { break; }
                paste_failure = match paste {
                    Some(Ok(Ok(paste))) => clipboard.finish(paste, &shell, &mut terminal).err(),
                    Some(Ok(Err(error))) => Some(error),
                    _ => Some(clipboard::Failure::Image),
                };
                changed_since_frame = true;
            }
            outcome = async {
                match &mut command {
                    Some(command) => command.outcome().await,
                    None => std::future::pending().await,
                }
            }, if !exited => {
                if let Some(command) = command.take() {
                    command.finish(outcome);
                }
                wake_ui();
            }
            result = forwarding.join_next(), if !forwarding.is_empty() => {
                match result {
                    Some(Ok((Some(reply), outcome))) => {
                        let _view_closed = reply.send(outcome);
                        wake_ui();
                    }
                    Some(Ok((None, Err(_)))) => {
                        tracing::warn!("could not restore a saved SSH forward");
                    }
                    _ => {}
                }
            }
            event = shell.next(), if !exited => {
                match event {
                    Some(Event::Output(chunk)) => {
                        history_dirty = true;
                        for reply in terminal.process_with_responses(&chunk.data) {
                            if shell.send(reply).is_err() {
                                notice = Some("The terminal input queue could not accept a reply.".into());
                            }
                        }
                    }
                    Some(Event::Latency(event)) => {
                        latency.observe(event, wake_ui);
                        continue;
                    }
                    Some(Event::X11(status)) => forwarding_status.x11 = Some(status),
                    Some(Event::AgentUnavailable) => forwarding_status.agent_unavailable = true,
                    Some(Event::SystemRelease(release)) => {
                        if let Some(probe) = system_probe.take() {
                            probe.complete(release.as_deref());
                        }
                        continue;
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
                changed_since_frame = true;
            }
            intent = intents.recv(), if !exited => {
                let Some(intent) = intent else { break; };
                match intent {
                    Intent::PasteClipboard(text) => {
                        if frames.is_closed() { break; }
                        // Native clipboard text is already available. Preserve
                        // its order with later key input in the same queue.
                        paste_failure = match text {
                            Some(text) => clipboard.finish(clipboard::Paste::Text(text), &shell, &mut terminal),
                            None => clipboard.start(&shell),
                        }.err();
                        changed_since_frame = true;
                    }
                    Intent::Forwarding(request, reply) => {
                        shell.forward(request, Some(reply), &mut forwarding);
                        wake_ui();
                    }
                    Intent::RemoteCommand(request) => {
                        shell.remote_command(request, &mut command);
                        wake_ui();
                    }
                    Intent::Select { revision: visible_revision, cell: (row, column), line, reply } => {
                        if visible_revision == revision && !changed_since_frame {
                            let range = if line {
                                terminal.line_selection_range(row, column)
                            } else {
                                terminal.semantic_selection_range(row, column)
                            };
                            if let Some(range) = range {
                                let _receiver_closed = reply.send(Selection {
                                    start: (range.start_row, range.start_column),
                                    end: (range.end_row, range.end_column),
                                });
                            }
                        }
                        wake_ui();
                    }
                    Intent::Copy { revision: visible_revision, selection, reply } => {
                        if visible_revision == revision && !changed_since_frame {
                            let (row, col) = selection.start;
                            let (end_row, end_col) = selection.end;
                            let _receiver_closed = reply.send(terminal.selection_text(row, col, end_row, end_col));
                        }
                        wake_ui();
                    }
                    Intent::OpenLink { revision: visible_revision, cell, reply } => {
                        if visible_revision == revision && !exited && !reply.is_closed()
                        {
                            let frame = frames.borrow().clone();
                            if let Some(link) = frame.as_ref().and_then(|frame| frame.links.at(cell))
                                && (!changed_since_frame || {
                                    let snapshot = terminal.snapshot();
                                    links::Links::from_terminal(&terminal, &snapshot, peer).at(cell) == Some(link)
                                })
                            {
                                match &link.action {
                                    links::Action::Web(url) if browser.as_ref().is_none_or(tokio::task::JoinHandle::is_finished) => {
                                        let url = url.clone();
                                        browser = Some(tokio::task::spawn_blocking(move || {
                                            if open::that_detached(url).is_err() {
                                                tracing::warn!("Could not open a terminal link in the default browser");
                                            }
                                        }));
                                    }
                                    links::Action::RemotePath(path) => {
                                        if let Some((profile_id, endpoint)) = &connection {
                                            let _view_closed = reply.send(RemotePath {
                                                profile_id: *profile_id,
                                                endpoint: endpoint.clone(),
                                                path: path.clone(),
                                            });
                                            wake_ui();
                                        }
                                    }
                                    links::Action::Web(_) => {}
                                }
                            }
                        }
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

    if history_dirty {
        publish_history(&history, &terminal);
    }
    if let Some(command) = command {
        command.finish(Outcome::Failed(Failure::Disconnected));
        wake_ui();
    }
    forwarding.shutdown().await;
    wake_ui();
    drop(history);
    shell.shutdown().await;
    clipboard.shutdown().await;
}

fn publish_history(history: &watch::Sender<Arc<str>>, terminal: &TerminalModel) {
    // Alternate screen contents are transient. Keep the earlier normal-screen text.
    if terminal.viewport_mode() != TerminalViewportMode::AlternateScreen {
        history.send_replace(Arc::from(super::workspace::terminal_text(
            &terminal.contents(),
        )));
    }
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
        Intent::Mouse {
            event,
            pixels,
            steps,
        } => {
            if let Some(bytes) = terminal.encode_mouse_event_with_pixels(event, pixels.0, pixels.1)
            {
                shell.send(bytes.repeat(usize::from(steps)))?;
            }
            return Ok(false);
        }
        Intent::PasteClipboard(_)
        | Intent::Copy { .. }
        | Intent::Select { .. }
        | Intent::OpenLink { .. }
        | Intent::RemoteCommand(_)
        | Intent::Forwarding(..) => {
            return Ok(false);
        }
    };
    if let Some(bytes) = bytes {
        shell.send(bytes)?;
        return Ok(terminal.scroll_to_bottom());
    }
    Ok(false)
}

#[cfg(all(test, unix))]
mod tests;
