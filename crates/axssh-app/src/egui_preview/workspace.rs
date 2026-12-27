//! Workspace persistence adapter for the egui frontend.

use std::collections::HashMap;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context as _;
use axssh_config::config::{
    ConfigStore, PaneNodeSnapshot, WORKSPACE_SNAPSHOT_VERSION, WindowPlacement, WorkspaceSnapshot,
    WorkspaceTabSnapshot, WorkspaceWindowSnapshot, write_private_file_atomically,
};
use eframe::egui::{Context, ViewportBuilder, ViewportInfo};
use tokio::{runtime::Handle, sync::watch, task::JoinHandle};
use uuid::Uuid;

use super::{
    Launch, Tab, TabView, Workspace, detached, panes::TerminalPanes, settings::Page, sftp,
};

mod files;
pub(super) use files::Files;
#[cfg(test)]
mod tests;

const SAMPLE_INTERVAL: Duration = Duration::from_millis(500);
const TEXT_INTERVAL: Duration = Duration::from_secs(30);
const TERMINAL_TEXT_LIMIT: usize = 256 * 1024;
const COMPACT_SIDEBAR: &str = "compact\n";
const EXPANDED_SIDEBAR: &str = "expanded\n";

pub(super) fn checkpoint_config(config: &ConfigStore) -> ConfigStore {
    ConfigStore::new(config.path().with_file_name("egui").join("sessions.json"))
}

fn sidebar_mode_path(config: &ConfigStore) -> PathBuf {
    config.path().with_file_name("sidebar-state")
}

pub(super) fn load_sidebar_compact(config: &ConfigStore) -> bool {
    let mut mode = String::new();
    let read = File::open(sidebar_mode_path(config)).and_then(|file| {
        file.take(EXPANDED_SIDEBAR.len() as u64 + 1)
            .read_to_string(&mut mode)
    });
    match read {
        Ok(_) if mode == COMPACT_SIDEBAR => true,
        Ok(_) if mode == EXPANDED_SIDEBAR => false,
        Ok(_) => {
            tracing::warn!("Invalid egui sidebar state");
            false
        }
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => {
            tracing::warn!(%error, "Could not read the egui sidebar state");
            false
        }
    }
}

pub(super) fn load_checkpoint(config: &ConfigStore) -> Option<WorkspaceSnapshot> {
    match config.load_workspace() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            tracing::warn!(%error, "Could not read the egui workspace checkpoint");
            None
        }
    }
}

pub(super) fn load_startup_checkpoint(
    shared: &ConfigStore,
    egui: &ConfigStore,
) -> Option<WorkspaceSnapshot> {
    match egui.load_workspace() {
        Ok(Some(snapshot)) => Some(snapshot),
        Ok(None) => load_checkpoint(shared),
        Err(error) => {
            tracing::warn!(%error, "Could not read the egui workspace checkpoint");
            None
        }
    }
}

pub(super) fn main_placement(snapshot: &WorkspaceSnapshot) -> Option<WindowPlacement> {
    snapshot
        .windows
        .iter()
        .find(|window| window.id.is_nil())?
        .placement
}

pub(super) fn restore_size(
    builder: ViewportBuilder,
    placement: Option<WindowPlacement>,
) -> ViewportBuilder {
    if let Some(placement) = placement {
        builder
            .with_inner_size([
                placement.width.max(520) as f32,
                placement.height.max(360) as f32,
            ])
            .with_maximized(placement.maximized)
    } else {
        builder
    }
}

pub(super) fn observe_placement(placement: &mut Option<WindowPlacement>, info: &ViewportInfo) {
    if info.fullscreen == Some(true) || info.minimized == Some(true) {
        return;
    }
    if info.maximized == Some(true)
        && let Some(placement) = placement
    {
        placement.maximized = true;
        return;
    }
    if let Some(rect) = info.inner_rect {
        let candidate = WindowPlacement {
            width: rect.width().round() as u32,
            height: rect.height().round() as u32,
            position: None,
            maximized: info.maximized == Some(true),
        };
        if candidate.validate().is_ok() {
            *placement = Some(candidate);
        }
    }
}

pub(super) fn terminal_text(text: &str) -> String {
    let mut start = text.len().saturating_sub(TERMINAL_TEXT_LIMIT);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..]
        .chars()
        .filter(|&c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

fn snapshot_label(text: &str, max_bytes: usize) -> String {
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].chars().filter(|c| !c.is_control()).collect()
}

type Histories = Vec<(usize, watch::Receiver<Arc<str>>)>;

#[derive(Clone)]
struct Capture {
    snapshot: WorkspaceSnapshot,
    histories: Histories,
    sidebar_compact: bool,
    shutting_down: bool,
}

impl Capture {
    fn with_cached_text(mut self) -> WorkspaceSnapshot {
        for (index, history) in self.histories {
            self.snapshot.tabs[index].terminal_text = history.borrow().to_string();
        }
        self.snapshot
    }
}

pub(super) struct Checkpoint {
    sender: watch::Sender<Option<Capture>>,
    placement: Option<WindowPlacement>,
    namespace: Uuid,
    previous_layout: Option<WorkspaceSnapshot>,
    previous_sidebar_compact: Option<bool>,
    last_sample: Instant,
    last_write: Instant,
    layout_pending: Option<(Instant, Instant)>,
}

impl Checkpoint {
    fn next_sample_delay(&self, now: Instant) -> Duration {
        let text_due = TEXT_INTERVAL.saturating_sub(now.duration_since(self.last_write));
        if self.layout_pending.is_some() {
            SAMPLE_INTERVAL.min(text_due)
        } else {
            text_due
        }
    }

    pub(super) fn new(
        runtime: &Handle,
        config: ConfigStore,
    ) -> (Self, JoinHandle<anyhow::Result<()>>) {
        let (sender, receiver) = watch::channel(None);
        let writer = runtime.spawn(write_checkpoints(config, receiver));
        let now = Instant::now();
        (
            Self {
                sender,
                placement: None,
                namespace: Uuid::new_v4(),
                previous_layout: None,
                previous_sidebar_compact: None,
                last_sample: now,
                last_write: now,
                layout_pending: None,
            },
            writer,
        )
    }

    fn id(&self, value: u64) -> Uuid {
        let mut bytes = *self.namespace.as_bytes();
        for (byte, id) in bytes[8..].iter_mut().zip(value.to_be_bytes()) {
            *byte ^= id;
        }
        Uuid::from_bytes(bytes)
    }
}

async fn write_checkpoints(
    config: ConfigStore,
    mut pending: watch::Receiver<Option<Capture>>,
) -> anyhow::Result<()> {
    let mut last = None;
    let mut saved_sidebar_compact = None;
    while pending.changed().await.is_ok() {
        let request = pending.borrow_and_update().clone();
        let Some(mut request) = request else { continue };
        let compact = request.sidebar_compact;
        if saved_sidebar_compact != Some(compact) {
            // Sidebar mode is local UI state and does not depend on snapshot validity.
            let path = sidebar_mode_path(&config);
            let mode = if compact {
                COMPACT_SIDEBAR
            } else {
                EXPANDED_SIDEBAR
            };
            let saved = tokio::task::spawn_blocking(move || {
                write_private_file_atomically(&path, mode.as_bytes())
            })
            .await
            .context("egui sidebar state task failed")
            .and_then(|result| result);
            match saved {
                Ok(()) => saved_sidebar_compact = Some(compact),
                Err(error) => tracing::warn!(%error, "Could not save the egui sidebar state"),
            }
        }
        let shutting_down = request.shutting_down;
        if shutting_down {
            // All views release their frame receivers immediately after submission.
            // Let their workers export the final text before writing it to disk.
            let drained = tokio::time::timeout(Duration::from_secs(3), async {
                for (_, history) in &mut request.histories {
                    while history.changed().await.is_ok() {}
                }
            })
            .await;
            if drained.is_err() {
                tracing::warn!("Using cached text for the final egui workspace checkpoint");
            }
        }
        let snapshot = request.with_cached_text();
        if last.as_ref() == Some(&snapshot) {
            continue;
        }
        if let Err(error) = snapshot.validate() {
            tracing::warn!(%error, "Keeping the last valid egui workspace checkpoint");
            continue;
        }
        let config = config.clone();
        let saved = tokio::task::spawn_blocking(move || {
            config.save_workspace(&snapshot)?;
            Ok::<_, anyhow::Error>(snapshot)
        })
        .await
        .context("egui workspace checkpoint task failed")
        .and_then(|result| result);
        match saved {
            Ok(snapshot) => last = Some(snapshot),
            Err(error) if shutting_down => {
                return Err(error.context("could not save the final egui workspace checkpoint"));
            }
            Err(error) => tracing::warn!(%error, "Could not save the egui workspace checkpoint"),
        }
    }
    Ok(())
}

impl Workspace {
    fn checkpoint_tab_id(&self, tab: &Tab) -> Uuid {
        match &tab.view {
            TabView::Sftp(view) => view.checkpoint_id(),
            _ => self.checkpoint.id(tab.id),
        }
    }

    pub(super) fn update_checkpoint(&mut self, ctx: &Context) {
        ctx.input(|input| observe_placement(&mut self.checkpoint.placement, input.viewport()));
        let now = Instant::now();
        let compact = self.sidebar.is_compact();
        let sidebar_changed = self.checkpoint.previous_sidebar_compact != Some(compact);
        if (!sidebar_changed && now.duration_since(self.checkpoint.last_sample) < SAMPLE_INTERVAL)
            || self.workspace_files.replacing()
        {
            // A change in this pass may not have been sampled yet.
            ctx.request_repaint_after(SAMPLE_INTERVAL);
            return;
        }
        self.checkpoint.last_sample = now;
        let capture = self.capture_workspace();
        let checkpoint = &mut self.checkpoint;
        if checkpoint.previous_layout.as_ref() != Some(&capture.snapshot) {
            checkpoint.previous_layout = Some(capture.snapshot.clone());
            let first = checkpoint.layout_pending.map_or(now, |(first, _)| first);
            checkpoint.layout_pending = Some((first, now));
        }
        let layout_due = checkpoint.layout_pending.is_some_and(|(first, last)| {
            now.duration_since(last) >= Duration::from_secs(1)
                || now.duration_since(first) >= Duration::from_secs(5)
        });
        if sidebar_changed
            || layout_due
            || now.duration_since(checkpoint.last_write) >= TEXT_INTERVAL
        {
            checkpoint.sender.send_replace(Some(capture));
            checkpoint.previous_sidebar_compact = Some(compact);
            checkpoint.layout_pending = None;
            checkpoint.last_write = now;
        }
        // Once the layout settles, only the text checkpoint needs a timer.
        ctx.request_repaint_after(checkpoint.next_sample_delay(now));
    }

    pub(super) fn save_final_checkpoint(&self) {
        let mut capture = match self.workspace_files.pending_snapshot() {
            Some(snapshot) => Capture {
                snapshot: snapshot.clone(),
                histories: Vec::new(),
                sidebar_compact: self.sidebar.is_compact(),
                shutting_down: true,
            },
            None => self.capture_workspace(),
        };
        capture.shutting_down = true;
        self.checkpoint.sender.send_replace(Some(capture));
    }

    fn capture_workspace(&self) -> Capture {
        let mut capture = Capture {
            snapshot: WorkspaceSnapshot {
                version: WORKSPACE_SNAPSHOT_VERSION,
                ..Default::default()
            },
            histories: Vec::new(),
            sidebar_compact: self.sidebar.is_compact(),
            shutting_down: false,
        };
        let id = |value| self.checkpoint.id(value);
        let mut main = WorkspaceWindowSnapshot {
            placement: self.checkpoint.placement,
            active_tab_id: self
                .views
                .iter()
                .filter(|tab| {
                    !matches!(tab.view, TabView::Forwarding(_) | TabView::ProfileEditor(_))
                })
                .find(|tab| Some(tab.id) == self.active)
                .or_else(|| {
                    self.views.iter().rev().find(|tab| {
                        !matches!(tab.view, TabView::Forwarding(_) | TabView::ProfileEditor(_))
                    })
                })
                .map(|tab| self.checkpoint_tab_id(tab)),
            ..Default::default()
        };
        for tab in &self.views {
            self.capture_tab(&mut capture, &mut main, tab);
        }
        capture.snapshot.active_tab_id = main.active_tab_id;
        capture.snapshot.windows.push(main);
        for detached in &self.detached {
            if let Some(window) = detached.with_workspace_tab(|tab, placement| {
                let mut window = WorkspaceWindowSnapshot {
                    id: id(tab.id),
                    active_tab_id: Some(self.checkpoint_tab_id(tab)),
                    placement,
                    ..Default::default()
                };
                self.capture_tab(&mut capture, &mut window, tab);
                window
            }) {
                capture.snapshot.windows.push(window);
            }
        }
        capture
    }

    fn capture_tab(&self, capture: &mut Capture, window: &mut WorkspaceWindowSnapshot, tab: &Tab) {
        let id = |value| self.checkpoint.id(value);
        match &tab.view {
            TabView::Terminal(panes) => {
                let layout = panes.workspace_layout(id);
                if window.active_tab_id == Some(id(tab.id)) {
                    window.focused_tab_id = Some(id(panes.focused_view().id()));
                }
                window.panes.push(layout);
                for view in panes.workspace_views() {
                    let pane_id = id(view.id());
                    window.tab_ids.push(pane_id);
                    capture
                        .histories
                        .push((capture.snapshot.tabs.len(), view.workspace_text()));
                    capture.snapshot.tabs.push(WorkspaceTabSnapshot {
                        id: pane_id,
                        profile_id: view.profile_id(),
                        title: snapshot_label(view.title(), 512),
                        kind: "terminal".into(),
                        ..Default::default()
                    });
                }
            }
            view => {
                let mut snapshot = WorkspaceTabSnapshot {
                    id: self.checkpoint_tab_id(tab),
                    profile_id: tab.profile_id,
                    ..Default::default()
                };
                match view {
                    TabView::Sftp(view) => {
                        let paths = view.workspace_paths();
                        snapshot.kind = "sftp".into();
                        snapshot.title = snapshot_label(view.title(), 512);
                        // The config format validates paths. Preserve the actual name or omit it.
                        if valid_path(&paths.local) {
                            snapshot.sftp_local_path = paths.local;
                        }
                        if valid_path(&paths.remote) {
                            snapshot.sftp_remote_path = paths.remote;
                        }
                    }
                    TabView::Settings(_) => {
                        snapshot.kind = "settings".into();
                        snapshot.title = "Settings".into();
                    }
                    TabView::Forwarding(_) | TabView::ProfileEditor(_) => return,
                    TabView::Terminal(_) => unreachable!(),
                }
                window.tab_ids.push(snapshot.id);
                capture.snapshot.tabs.push(snapshot);
            }
        }
    }

    pub(super) fn restore_workspace(&mut self, ctx: &Context, snapshot: WorkspaceSnapshot) {
        self.checkpoint.placement = main_placement(&snapshot);
        let active = snapshot.active_tab_id;
        let order: Vec<_> = snapshot.tabs.iter().map(|tab| tab.id).collect();
        let mut tabs: HashMap<_, _> = snapshot.tabs.into_iter().map(|tab| (tab.id, tab)).collect();
        let mut opened = HashMap::new();
        let mut window_order = Vec::new();
        let mut active_main = active;

        let mut windows = snapshot.windows;
        windows.sort_by_key(|window| !window.id.is_nil());
        for window in windows {
            let plan = WindowTabs::new(&window, active);
            if window.id.is_nil() {
                active_main = plan.active;
            }
            window_order.extend(plan.order.iter().copied());
            let detach = !window.id.is_nil() && !ctx.embed_viewports();
            for source in plan.in_launch_order() {
                if let Some(id) = self.restore_tab(
                    ctx,
                    source,
                    plan.trees.get(&source).copied(),
                    plan.focused,
                    &mut tabs,
                ) {
                    opened.insert(source, id);
                    if detach
                        && let Some(index) = self.views.iter().position(|tab| {
                            tab.id == id && !matches!(tab.view, TabView::Settings(_))
                        })
                    {
                        let tab = self.remove_tab(index);
                        self.detached.push(detached::Window::restored(
                            tab,
                            index,
                            window.placement,
                        ));
                    }
                }
            }
        }
        for source in &order {
            if tabs.contains_key(source)
                && let Some(id) = self.restore_tab(ctx, *source, None, None, &mut tabs)
            {
                opened.insert(*source, id);
            }
        }
        let mut rank = HashMap::new();
        for (index, source) in window_order.iter().chain(&order).enumerate() {
            if let Some(id) = opened.get(source) {
                rank.entry(*id).or_insert(index);
            }
        }
        self.views
            .sort_by_key(|tab| rank.get(&tab.id).copied().unwrap_or(usize::MAX));
        if let Some(id) = active_main
            .and_then(|id| opened.get(&id).copied())
            .filter(|id| self.views.iter().any(|tab| tab.id == *id))
            .or_else(|| self.views.first().map(|tab| tab.id))
        {
            self.select(id);
        }
        if self.views.is_empty() && self.detached.is_empty() && !order.is_empty() {
            self.open_local(ctx);
        }
    }

    fn restore_tab(
        &mut self,
        ctx: &Context,
        source: Uuid,
        tree: Option<&PaneNodeSnapshot>,
        focused: Option<Uuid>,
        tabs: &mut HashMap<Uuid, WorkspaceTabSnapshot>,
    ) -> Option<u64> {
        let entry = tabs.get(&source)?;
        match entry.kind.as_str() {
            "terminal" => {
                let repaint = detached::Repaint::new(ctx, self.next_id);
                let fallback = PaneNodeSnapshot::Leaf(source);
                let panes = TerminalPanes::restore(tree.unwrap_or(&fallback), focused, |id| {
                    if tabs.get(&id)?.kind != "terminal" {
                        return None;
                    }
                    let entry = tabs.remove(&id)?;
                    let (launch, prompt) = if let Some(profile) = entry.profile_id {
                        let profile = self.sidebar.profile(profile)?.clone();
                        self.prepare_terminal(ctx, profile)?
                    } else {
                        (Launch::Local, None)
                    };
                    let view = self.start_terminal(
                        ctx,
                        launch,
                        entry.title,
                        prompt,
                        repaint.clone(),
                        terminal_text(&entry.terminal_text),
                    );
                    self.next_id += 1;
                    Some(view)
                })?;
                let id = panes.root().id();
                if let Some(tab) = self.active_tab_mut() {
                    tab.blur();
                }
                self.views.push(Tab {
                    id,
                    profile_id: panes.root().profile_id(),
                    view: TabView::Terminal(panes),
                    repaint: Some(repaint),
                });
                self.active = Some(id);
                Some(id)
            }
            "sftp" => {
                let entry = tabs.remove(&source)?;
                let profile = self.sidebar.profile(entry.profile_id?)?.clone();
                let id = self.next_id;
                self.start_sftp(
                    ctx,
                    profile,
                    sftp::WorkspacePaths {
                        local: entry.sftp_local_path,
                        remote: entry.sftp_remote_path,
                    },
                    None,
                    Some(source),
                );
                (id != self.next_id).then_some(id)
            }
            "settings" => {
                tabs.remove(&source);
                self.open_settings(ctx, Page::General);
                self.active
            }
            _ => {
                tabs.remove(&source);
                None
            }
        }
    }
}

struct WindowTabs<'a> {
    order: Vec<Uuid>,
    active: Option<Uuid>,
    focused: Option<Uuid>,
    trees: HashMap<Uuid, &'a PaneNodeSnapshot>,
}

impl<'a> WindowTabs<'a> {
    fn new(window: &'a WorkspaceWindowSnapshot, active: Option<Uuid>) -> Self {
        let mut owners = HashMap::new();
        let mut trees = HashMap::new();
        for tree in &window.panes {
            let root = pane_root(tree);
            trees.entry(root).or_insert(tree);
            assign_panes(tree, root, &mut owners);
        }
        let root = |id| owners.get(&id).copied().unwrap_or(id);
        let active = window
            .active_tab_id
            .or(active.filter(|_| window.id.is_nil()));
        Self {
            order: window
                .tab_ids
                .iter()
                .copied()
                .filter(|&id| root(id) == id)
                .collect(),
            active: active.map(root),
            focused: window
                .focused_tab_id
                .or(active.filter(|&id| root(id) != id)),
            trees,
        }
    }

    fn in_launch_order(&self) -> impl Iterator<Item = Uuid> + '_ {
        // Start the active group before connecting the background tabs.
        self.active
            .filter(|id| self.order.contains(id))
            .into_iter()
            .chain(
                self.order
                    .iter()
                    .copied()
                    .filter(|id| Some(*id) != self.active),
            )
    }
}

fn assign_panes(node: &PaneNodeSnapshot, root: Uuid, owners: &mut HashMap<Uuid, Uuid>) {
    match node {
        PaneNodeSnapshot::Leaf(id) => {
            owners.entry(*id).or_insert(root);
        }
        PaneNodeSnapshot::Split { first, second, .. } => {
            assign_panes(first, root, owners);
            assign_panes(second, root, owners);
        }
    }
}

fn valid_path(path: &str) -> bool {
    path.len() <= 4096 && !path.chars().any(char::is_control)
}

fn pane_root(node: &PaneNodeSnapshot) -> Uuid {
    match node {
        PaneNodeSnapshot::Leaf(id) => *id,
        PaneNodeSnapshot::Split { first, .. } => pane_root(first),
    }
}
