use std::sync::Arc;
use std::time::Duration;

use axssh_config::config::{
    AppSettings, AppearanceSettings, ConfigStore, SerialConfig, TelnetConfig, TerminalSettings,
    X11Settings,
};
use axssh_core::terminal_dimensions::{TerminalGridMetrics, TerminalSize};
use axssh_terminal::terminal::{
    TerminalKey, TerminalModel, TerminalModifiers, TerminalMouseEvent, TerminalQueryPalette,
    TerminalSnapshot, TerminalViewportMode,
};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, sleep_until};

use backend::{Backend, Event};

use super::forwarding;
use super::remote_command::{Failure, Outcome, Request};
use crate::terminal_targets::terminal_target_match_at_context;

mod backend;
mod clipboard;
pub(super) mod latency;
pub(super) mod links;
pub(super) mod reconnect;
pub(super) mod ssh;

pub(super) type Cell = (usize, usize);

pub(super) enum Launch {
    Local,
    Ssh(Box<ssh::Job>),
    Telnet(uuid::Uuid, TelnetConfig),
    Serial(uuid::Uuid, SerialConfig),
}

impl Launch {
    pub(super) fn profile_id(&self) -> Option<uuid::Uuid> {
        match self {
            Self::Local => None,
            Self::Ssh(job) => Some(job.profile_id()),
            Self::Telnet(id, _) | Self::Serial(id, _) => Some(*id),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Selection {
    pub(super) start: Cell,
    pub(super) end: Cell,
}

// Keep only row identities, never an old screen or its image data.
pub(super) struct CopySource {
    mode: TerminalViewportMode,
    offset: usize,
    columns: usize,
    height: usize,
    rows: Vec<u64>,
}

impl CopySource {
    pub(super) fn capture(snapshot: &TerminalSnapshot, selection: Selection) -> Option<Self> {
        let rows = snapshot.lines.get(selection.rows())?;
        Some(Self {
            mode: snapshot.viewport_mode,
            offset: snapshot.display_offset,
            columns: snapshot.max_columns,
            height: snapshot.lines.len(),
            rows: rows.iter().map(|row| row.revision).collect(),
        })
    }

    fn complete(
        self,
        snapshot: &TerminalSnapshot,
        terminal: &TerminalModel,
        selection: Selection,
        reply: oneshot::Sender<String>,
    ) {
        if !reply.is_closed()
            && self.mode == snapshot.viewport_mode
            && self.offset == snapshot.display_offset
            && self.columns == snapshot.max_columns
            && self.height == snapshot.lines.len()
            && snapshot
                .lines
                .get(selection.rows())
                .is_some_and(|rows| rows.iter().map(|row| row.revision).eq(self.rows))
        {
            let (row, col) = selection.start;
            let (end_row, end_col) = selection.end;
            let _receiver_closed = reply.send(terminal.selection_text(row, col, end_row, end_col));
        }
    }
}

impl Selection {
    fn rows(self) -> std::ops::RangeInclusive<usize> {
        self.start.0.min(self.end.0)..=self.start.0.max(self.end.0)
    }

    fn at(terminal: &TerminalModel, (row, column): Cell, line: bool) -> Option<Self> {
        let range = if line {
            terminal.line_selection_range(row, column)
        } else {
            terminal
                .visible_logical_line_target_context_at_cell(row, column)
                .and_then(|context| terminal_target_match_at_context(&context))
                .and_then(|target| target.selection_range(terminal))
                .or_else(|| terminal.semantic_selection_range(row, column))
        }?;
        Some(Self {
            start: (range.start_row, range.start_column),
            end: (range.end_row, range.end_column),
        })
    }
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
        source: CopySource,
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
    pub(super) file: crate::terminal_targets::FileTarget,
}

pub(super) struct Frame {
    pub(super) revision: u64,
    pub(super) attempt: u64,
    pub(super) terminal: TerminalSnapshot,
    pub(super) links: links::Links,
    pub(super) end: Option<End>,
    pub(super) notice: Option<String>,
    pub(super) recovery: Option<reconnect::Offer>,
    pub(super) paste_failure: Option<clipboard::Failure>,
    pub(super) forwarding: ForwardingStatus,
    pub(super) title: Option<Arc<str>>,
}

impl Frame {
    pub(super) fn exited(&self) -> bool {
        self.end.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    ShellExited,
    Disconnected,
}

pub(super) enum Wake {
    Tab,
    Workspace,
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
    intents: watch::Receiver<mpsc::Sender<Intent>>,
    recovery: mpsc::Sender<(u64, reconnect::Action)>,
    pub(super) frames: watch::Receiver<Option<Arc<Frame>>>,
    visible: watch::Sender<bool>,
    pub(super) workspace_text: watch::Receiver<Arc<str>>,
    pub(super) latency: latency::Latency,
}

struct Updates {
    frames: watch::Sender<Option<Arc<Frame>>>,
    inputs: watch::Sender<mpsc::Sender<Intent>>,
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
                intents: watch::channel(intents).1,
                recovery: mpsc::channel(1).0,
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
        task_lifetime: watch::Receiver<()>,
        options: TerminalOptions,
        launch: Launch,
        restored_text: String,
        wake: impl Fn(Wake) + Send + Sync + 'static,
    ) -> Self {
        let (intents, closed_input) = mpsc::channel(1);
        drop(closed_input);
        let (input_tx, intents) = watch::channel(intents);
        let (frame_tx, frames) = watch::channel(None);
        let (visible, visibility) = watch::channel(true);
        let (history, workspace_text) = watch::channel(Arc::<str>::from(restored_text));
        let (latency, publisher) = latency::Latency::channel();
        let (recovery, decisions) = mpsc::channel(1);
        runtime.spawn(async move {
            run_session(
                options,
                launch,
                decisions,
                &wake,
                visibility,
                Updates {
                    frames: frame_tx,
                    inputs: input_tx,
                    history,
                    latency: publisher,
                },
            )
            .await;
            drop(task_lifetime);
            wake(Wake::Tab);
        });
        Self {
            intents,
            recovery,
            frames,
            visible,
            workspace_text,
            latency,
        }
    }

    pub(super) fn intents(&self) -> mpsc::Sender<Intent> {
        self.intents.borrow().clone()
    }

    pub(super) fn set_visible(&self, visible: bool) {
        self.visible
            .send_if_modified(|current| std::mem::replace(current, visible) != visible);
    }

    pub(super) fn recover(&self, revision: u64, action: reconnect::Action) -> bool {
        self.recovery.try_send((revision, action)).is_ok()
    }

    pub(super) fn disconnect(&mut self) {
        // The worker owns shutdown. Dropping this receive end signals it without
        // waiting on the UI thread, including during trust or authentication.
        self.frames = watch::channel(None).1;
        self.latency = latency::Latency::channel().0;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct RefreshPolicy {
    pub(super) app_active: bool,
    foreground: Duration,
    background: Duration,
}

impl RefreshPolicy {
    pub(super) fn new(settings: &AppearanceSettings, app_active: bool) -> Self {
        let interval = |fps: u16| Duration::from_secs(1) / u32::from(fps.max(1));
        let foreground = interval(settings.focused_terminal_refresh_fps);
        let background = if settings.limit_egui_background_terminal_refresh {
            foreground.max(interval(settings.unfocused_terminal_refresh_fps))
        } else {
            foreground
        };
        Self {
            app_active,
            foreground,
            background,
        }
    }

    fn interval(self, visible: bool) -> Duration {
        if !visible {
            Duration::from_millis(250)
        } else if self.app_active {
            self.foreground
        } else {
            self.background
        }
    }
}

struct OutputBatch {
    first: Instant,
    latest: Instant,
}

#[derive(Default)]
struct FrameSchedule {
    last_published: Option<Instant>,
    output: Option<OutputBatch>,
}

impl FrameSchedule {
    fn process_output(
        &mut self,
        terminal: &mut TerminalModel,
        bytes: &[u8],
        received_at: Instant,
    ) -> Vec<Vec<u8>> {
        let sync_revision = terminal.synchronized_output_revision();
        let was_synchronized = terminal.synchronized_output_remaining().is_some();
        let replies = terminal.process_with_responses(bytes);
        // A complete synchronized update can arrive in one read.
        if was_synchronized || terminal.synchronized_output_revision() != sync_revision {
            self.output = None;
        } else {
            self.output
                .get_or_insert(OutputBatch {
                    first: received_at,
                    latest: received_at,
                })
                .latest = received_at;
        }
        replies
    }

    fn deadline(
        &self,
        refresh: RefreshPolicy,
        visible: bool,
        sync_remaining: Option<Duration>,
        now: Instant,
    ) -> Instant {
        let interval = refresh.interval(visible);
        let next_frame = self.last_published.map_or(now, |last| last + interval);
        if let Some(remaining) = sync_remaining {
            return next_frame.max(now + remaining);
        }
        if let Some(output) = &self.output
            && visible
            && refresh.app_active
        {
            // A read can end at a temporary cursor position. Wait briefly for
            // the rest of the redraw, even when the previous frame is overdue.
            let quiet = interval.min(Duration::from_secs(1) / 60);
            let settled = (output.latest + quiet).min(output.first + quiet * 2);
            return next_frame.max(settled);
        }
        next_frame
    }

    fn published(&mut self, now: Instant) {
        self.last_published = Some(now);
        self.output = None;
    }
}

pub(super) struct TerminalOptions {
    settings: TerminalSettings,
    pub(super) reconnect_config: Option<ConfigStore>,
    x11: X11Settings,
    palette: TerminalQueryPalette,
    refresh: watch::Receiver<RefreshPolicy>,
}

impl TerminalOptions {
    pub(super) fn new(
        settings: &AppSettings,
        palette: TerminalQueryPalette,
        refresh: watch::Receiver<RefreshPolicy>,
    ) -> Self {
        Self {
            settings: settings.terminal.clone(),
            reconnect_config: None,
            x11: settings.x11.clone(),
            palette,
            refresh,
        }
    }
}

async fn run_session(
    mut options: TerminalOptions,
    mut launch: Launch,
    mut decisions: mpsc::Receiver<(u64, reconnect::Action)>,
    wake: &impl Fn(Wake),
    mut visibility: watch::Receiver<bool>,
    Updates {
        frames,
        inputs,
        history,
        mut latency,
    }: Updates,
) {
    let wake_ui = &|| wake(Wake::Tab);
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
    if matches!(&launch, Launch::Telnet(..) | Launch::Serial(..)) {
        terminal.disable_kitty_graphics();
    }
    terminal.set_query_palette(options.palette);
    let connection = match &launch {
        Launch::Ssh(job) => job.endpoint().map(|endpoint| (job.profile_id(), endpoint)),
        _ => None,
    };
    let local_host = matches!(launch, Launch::Local).then(gethostname::gethostname);
    let files = if let Some(host) = &local_host {
        links::Files::Local(host.to_str().unwrap_or("localhost"))
    } else if let Some((_, endpoint)) = &connection {
        links::Files::Ssh(&endpoint.host)
    } else {
        links::Files::Disabled
    };
    let mut revision = 0_u64;
    let mut attempts = 0;
    let mut attempt = 0;
    let reconnectable = options.reconnect_config.is_some() && launch.profile_id().is_some();
    let mut disconnected: Option<(String, bool)> = None;
    loop {
        if let Some((reason, automatic)) = disconnected.take() {
            let (Some(config), Some(id)) = (&options.reconnect_config, launch.profile_id()) else {
                break;
            };
            let mut offer = reconnect::Offer::Retry;
            if let Some(delay) = automatic.then(|| reconnect::delay(attempts)).flatten() {
                offer = reconnect::Offer::Backoff {
                    until: Instant::now() + delay,
                    attempt: attempts + 1,
                };
            }
            loop {
                let until = match offer {
                    reconnect::Offer::Backoff { until, .. } => Some(until),
                    _ => None,
                };
                publish_ended(
                    &frames,
                    &mut terminal,
                    &mut revision,
                    &reason,
                    Some(offer),
                    wake_ui,
                );
                let Some(action) =
                    reconnect::decision(&frames, &mut decisions, revision, until).await
                else {
                    return;
                };
                if action == reconnect::Action::Stop {
                    offer = reconnect::Offer::Retry;
                    continue;
                }
                if until.is_some() {
                    attempts += 1;
                } else {
                    attempts = 0;
                }
                break;
            }
            let result = reconnect::load_profile(config, id, &frames).await;
            if frames.is_closed() {
                break;
            }
            if !result.is_some_and(|profile| reconnect::matches_profile(&launch, &profile)) {
                publish_ended(
                    &frames,
                    &mut terminal,
                    &mut revision,
                    "The saved connection changed or is unavailable. Open it again to connect.",
                    Some(reconnect::Offer::Unavailable),
                    wake_ui,
                );
                break;
            }
            terminal.clear_shell_integration();
            frames.send_replace(None);
            wake_ui();
        }
        let size = terminal.size();
        let mut forwarding = backend::Forwarding::default();
        let mut system_probe = None;
        let shell = match &mut launch {
            Launch::Local => Ok(Backend::local(options.settings.local_shell.clone(), size)),
            Launch::Telnet(_, config) => Backend::telnet(config.clone(), size, &frames)
                .await
                .map_err(reconnect::unavailable),
            Launch::Serial(_, config) => Backend::serial(config.clone(), &frames)
                .await
                .map_err(reconnect::unavailable),
            Launch::Ssh(job) => {
                let rules = job.enabled_forwards();
                match job
                    .connect(
                        ssh::Target::Terminal {
                            size,
                            x11: options.x11.clone(),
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
                            backend.forward(
                                forwarding::Request::Start(rule),
                                None,
                                &mut forwarding,
                            );
                        }
                        Ok(backend)
                    }
                    Err(notice) => Err(notice),
                }
            }
        };
        let mut shell = match shell {
            Ok(shell) => shell,
            Err(error) => {
                if reconnectable && !frames.is_closed() {
                    disconnected = Some((error.message, attempts > 0 && error.retryable));
                    continue;
                }
                publish_ended(
                    &frames,
                    &mut terminal,
                    &mut revision,
                    &error.message,
                    None,
                    wake_ui,
                );
                break;
            }
        };
        attempt += 1;
        let (send, mut intents) = mpsc::channel(32);
        inputs.send_replace(send);
        let connected_at = Instant::now();
        let mut changed_since_frame = true;
        let mut pending_copy: Option<(CopySource, Selection, oneshot::Sender<String>)> = None;
        let mut schedule = FrameSchedule::default();
        let mut visible = *visibility.borrow_and_update();
        let mut refresh = *options.refresh.borrow_and_update();
        let mut notice = None;
        let mut clipboard = clipboard::Clipboard::default();
        let mut paste_failure = None;
        let mut forwarding_status = ForwardingStatus::default();
        let mut end = None;
        let mut title = None;
        let mut history_dirty = false;
        let mut next_history = Instant::now() + Duration::from_secs(2);
        let mut link_open: Option<tokio::task::JoinHandle<()>> = None;
        let mut command: Option<backend::RemoteCommand> = None;

        loop {
            let exited = end.is_some();
            let sync_remaining = terminal.synchronized_output_remaining();
            let now = Instant::now();
            let deadline = if end == Some(End::ShellExited) {
                now
            } else {
                schedule.deadline(refresh, visible, sync_remaining, now)
            };
            tokio::select! {
                _ = frames.closed() => break,
                _ = sleep_until(next_history), if history_dirty => {
                    publish_history(&history, &terminal);
                    history_dirty = false;
                    next_history = Instant::now() + Duration::from_secs(2);
                }
                result = visibility.changed() => {
                    if result.is_err() { break; }
                    visible = *visibility.borrow_and_update();
                    if visible { schedule = FrameSchedule::default(); }
                }
                _ = options.refresh.changed(), if options.refresh.has_changed().is_ok() => {
                    let latest = *options.refresh.borrow_and_update();
                    if visible && !refresh.app_active && latest.app_active {
                        schedule = FrameSchedule::default();
                    }
                    refresh = latest;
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
                    if let Some((source, selection, reply)) = pending_copy.take() {
                        source.complete(&snapshot, &terminal, selection, reply);
                        wake_ui();
                    }
                    let links = links::Links::from_terminal(&terminal, &snapshot, files);
                    let previous = frames.send_replace(Some(Arc::new(Frame {
                        revision,
                        attempt,
                        terminal: snapshot,
                        links,
                        end,
                        notice: notice.clone(),
                        recovery: (end == Some(End::Disconnected) && reconnectable)
                            .then_some(reconnect::Offer::Closing),
                        paste_failure,
                        forwarding: forwarding_status.clone(),
                        title: title.clone(),
                    })));
                    if exited { latency.disconnected(); }
                    let visible_now = *visibility.borrow();
                    // The tab bar displays title and connection changes for hidden sessions.
                    if end == Some(End::ShellExited) {
                        wake(Wake::Workspace);
                    } else if visible_now || exited || previous.is_none_or(|frame| {
                        frame.title != title || frame.forwarding != forwarding_status
                    }) {
                        wake_ui();
                    }
                    changed_since_frame = false;
                    schedule.published(Instant::now());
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
                            for reply in schedule.process_output(&mut terminal, &chunk.data, Instant::now()) {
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
                        Some(Event::ShellExited) => {
                            end = Some(End::ShellExited);
                        }
                        Some(Event::Lost(reason)) => {
                            notice = Some(reason);
                            end = Some(End::Disconnected);
                        }
                        None => {
                            notice = Some("The terminal disconnected.".into());
                            end = Some(End::Disconnected);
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
                        Intent::Select { revision: visible_revision, cell, line, reply } => {
                            if visible_revision == revision && !changed_since_frame
                                && let Some(selection) = Selection::at(&terminal, cell, line)
                            {
                                let _receiver_closed = reply.send(selection);
                            }
                            wake_ui();
                        }
                        Intent::Copy { source, selection, reply } => {
                            // Wait for the normal publication so copying cannot consume grid damage.
                            if changed_since_frame {
                                pending_copy = Some((source, selection, reply));
                            } else if let Some(frame) = frames.borrow().as_ref() {
                                source.complete(&frame.terminal, &terminal, selection, reply);
                                wake_ui();
                            }
                        }
                        Intent::OpenLink { revision: visible_revision, cell, reply } => {
                            if visible_revision == revision && !exited && !reply.is_closed()
                            {
                                let frame = frames.borrow().clone();
                                if let Some(link) = frame.as_ref().and_then(|frame| frame.links.at(cell))
                                    && (!changed_since_frame || {
                                        let snapshot = terminal.snapshot();
                                        links::Links::from_terminal(&terminal, &snapshot, files).at(cell) == Some(link)
                                    })
                                {
                                    match &link.action {
                                        links::Action::Web(url) if link_open.as_ref().is_none_or(tokio::task::JoinHandle::is_finished) => {
                                            let url = url.clone();
                                            link_open = Some(tokio::task::spawn_blocking(move || {
                                                if open::that_detached(url).is_err() {
                                                    tracing::warn!("Could not open a terminal link in the default browser");
                                                }
                                            }));
                                        }
                                        links::Action::LocalFile(file) if link_open.as_ref().is_none_or(tokio::task::JoinHandle::is_finished) => {
                                            let file = file.clone();
                                            link_open = Some(tokio::task::spawn_blocking(move || {
                                                if !reply.is_closed()
                                                    && let Err(error) = crate::file_open::open_terminal_file(
                                                        std::path::Path::new(&file.path), file.position,
                                                    )
                                                {
                                                    tracing::warn!(%error, "Could not open a terminal file link");
                                                }
                                            }));
                                        }
                                        links::Action::RemotePath(file) => {
                                            if let Some((profile_id, endpoint)) = &connection {
                                                let _view_closed = reply.send(RemotePath {
                                                    profile_id: *profile_id,
                                                    endpoint: endpoint.clone(),
                                                    file: file.clone(),
                                                });
                                                wake_ui();
                                            }
                                        }
                                        links::Action::Web(_) | links::Action::LocalFile(_) => {}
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

        drop(intents);
        if history_dirty {
            publish_history(&history, &terminal);
        }
        if let Some(command) = command {
            command.finish(Outcome::Failed(Failure::Disconnected));
            wake_ui();
        }
        forwarding.shutdown().await;
        wake_ui();
        shell.shutdown().await;
        clipboard.shutdown().await;
        if frames.is_closed() || !reconnectable || end != Some(End::Disconnected) {
            break;
        }
        if connected_at.elapsed() >= Duration::from_secs(30) {
            attempts = 0;
        }
        if let Some(notice) = notice {
            disconnected = Some((notice, true));
        } else {
            break;
        }
    }
}

fn publish_ended(
    frames: &watch::Sender<Option<Arc<Frame>>>,
    terminal: &mut TerminalModel,
    revision: &mut u64,
    notice: &str,
    recovery: Option<reconnect::Offer>,
    wake_ui: &impl Fn(),
) {
    *revision = revision.wrapping_add(1);
    let title = frames
        .borrow()
        .as_ref()
        .and_then(|frame| frame.title.clone());
    frames.send_replace(Some(Arc::new(Frame {
        revision: *revision,
        attempt: 0,
        terminal: terminal.snapshot(),
        links: links::Links::default(),
        end: Some(End::Disconnected),
        notice: Some(notice.into()),
        recovery,
        paste_failure: None,
        forwarding: ForwardingStatus::default(),
        title,
    })));
    wake_ui();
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
