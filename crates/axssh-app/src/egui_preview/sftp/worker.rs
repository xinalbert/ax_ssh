use std::sync::Arc;

use anyhow::{Result, ensure};
use axssh_config::config::SftpTransferPolicy;
use axssh_transport::sftp::{SftpBrowserEvent, SftpConflictChoice, SftpTransferAction};
use axssh_transport::ssh::{SshSessionEvent, SshSessionHandle};
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, mpsc, watch};
use tokio::task::JoinSet;
use uuid::Uuid;

use super::directory::{
    Directory, Entry, Listing, Navigate, Side, modified, read_local, sort_entries, validate_path,
};
use super::location::Location;
use super::transfers::{Batch, History, Request, View};
use crate::egui_preview::session::ssh::{self, Target};
use crate::{
    connection_latency::Observation,
    egui_preview::session::latency::{Latency, Publisher},
};

pub(super) enum Intent {
    Open(Side, String),
    ClearHistory,
    Navigate(Side, Navigate),
    Locate(String),
    Transfer(Request),
    Control(Uuid, SftpTransferAction),
    Resolve {
        id: Uuid,
        choice: SftpConflictChoice,
        apply_to_batch: bool,
    },
}

#[derive(Clone, Default)]
pub(super) struct Frame {
    pub(super) open_message: Option<String>,
    pub(super) local: Directory,
    pub(super) remote: Directory,
    pub(super) error: Option<String>,
    pub(super) batch: Option<View>,
    pub(super) history: History,
    pub(super) transfer_message: Option<String>,
    pub(super) located_file: Option<(u64, String)>,
    pub(super) location_missing: bool,
}

pub(in crate::egui_preview) struct Options {
    pub(in crate::egui_preview) paths: super::WorkspacePaths,
    pub(in crate::egui_preview) policy: SftpTransferPolicy,
    pub(in crate::egui_preview) filters: watch::Receiver<Arc<[String]>>,
    pub(in crate::egui_preview) link_path: Option<String>,
}

pub(in crate::egui_preview) struct Session {
    pub(super) intents: mpsc::Sender<Intent>,
    pub(super) frames: watch::Receiver<Option<Frame>>,
    pub(super) latency: Latency,
    pub(super) runtime: Handle,
}

impl Session {
    pub(in crate::egui_preview) fn start(
        runtime: &Handle,
        permit: OwnedSemaphorePermit,
        job: ssh::Job,
        options: Options,
        wake_ui: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (intents, commands) = mpsc::channel(8);
        let (updates, frames) = watch::channel(None);
        let (latency, publisher) = Latency::channel();
        runtime.spawn(async move {
            let _permit = permit;
            run(job, options, commands, updates, publisher, &wake_ui).await;
        });
        Self {
            intents,
            frames,
            latency,
            runtime: runtime.clone(),
        }
    }
}

type LocalReads = JoinSet<Result<Listing>>;

async fn run(
    mut job: ssh::Job,
    options: Options,
    mut commands: mpsc::Receiver<Intent>,
    updates: watch::Sender<Option<Frame>>,
    mut latency: Publisher,
    wake_ui: &impl Fn(),
) {
    let mut frame = Frame::default();
    let ssh::Connection {
        worker,
        mut events,
        initial_directory,
        mut system_probe,
    } = match job
        .connect(Target::Sftp(options.policy), &updates, wake_ui)
        .await
    {
        Ok(connection) => connection,
        Err(error) => {
            frame.error = Some(error.message);
            publish(&updates, wake_ui, &frame);
            return;
        }
    };
    worker.set_latency_foreground(latency.foreground());
    latency.connected(wake_ui);

    let mut opener = super::preview::Opener::default();
    let mut reads = LocalReads::new();
    let mut batch: Option<Batch> = None;
    let mut next_id = 0u64;
    let mut location = options.link_path.map(Location::Path);
    frame.local.begin_initial_read();
    reads.spawn_blocking(move || read_local(&options.paths.local));
    let mut restored_remote = options.paths.remote;
    if let Some(event) = initial_directory {
        browser_event(&mut frame.remote, event);
    }
    if location.is_none() {
        restore_remote_path(
            &mut frame,
            &worker,
            &mut reads,
            &mut next_id,
            &mut restored_remote,
        );
    }
    advance_location(&mut location, &mut frame, &worker, &mut reads, &mut next_id);
    publish(&updates, wake_ui, &frame);
    let reason = loop {
        tokio::select! {
            _ = updates.closed() => break None,
            foreground = latency.foreground_changed() => {
                worker.set_latency_foreground(foreground);
                continue;
            }
            Some(result) = opener.tasks.join_next(), if !opener.tasks.is_empty() => {
                frame.open_message = Some(opener.finish(result.map_err(anyhow::Error::from).and_then(|r| r)));
            }
            result = reads.join_next(), if !reads.is_empty() => {
                match result {
                    Some(Ok(Ok(listing))) => frame.local.complete(listing),
                    Some(Ok(Err(error))) => frame.local.fail(format!("{error:#}")),
                    Some(Err(error)) => frame.local.fail(format!("Local directory task failed: {error}")),
                    None => {}
                }
            }
            input = async {
                match &mut batch {
                    Some(batch) => batch.next().await,
                    None => std::future::pending().await,
                }
            }, if batch.is_some() => {
                if let Some(batch) = &mut batch {
                    batch.admit(&worker, input, &mut frame.history);
                }
            }
            event = events.recv() => match event {
                Some(SshSessionEvent::SystemRelease(release)) => {
                    if let Some(probe) = system_probe.take() {
                        probe.complete(release.as_deref());
                    }
                }
                Some(SshSessionEvent::SftpWrite(event)) => {
                    if let Err(error) = opener.event(event, &updates) {
                        frame.open_message = Some(format!("Cannot open file: {error:#}"));
                    }
                }
                Some(SshSessionEvent::Sftp(event)) => {
                    browser_event(&mut frame.remote, event);
                    restore_remote_path(&mut frame, &worker, &mut reads, &mut next_id, &mut restored_remote);
                }
                Some(SshSessionEvent::SftpTransfer(event)) => {
                    if let Some(batch) = &mut batch {
                        if !batch.event(event, &mut frame.history) {
                            continue;
                        }
                    } else {
                        continue;
                    }
                }
                Some(SshSessionEvent::Failed(reason)) => break Some(reason),
                Some(SshSessionEvent::Disconnected) | None => break Some("SFTP disconnected.".into()),
                Some(event) => {
                    if let Some(sample) = Observation::from_event(&event) {
                        latency.observe(sample, wake_ui);
                    }
                    continue;
                }
            },
            command = commands.recv() => match command {
                Some(Intent::ClearHistory) => frame.history.clear(),
                Some(Intent::Open(side, path)) => {
                    let directory = match side {
                        Side::Local => &frame.local,
                        Side::Remote => &frame.remote,
                    };
                    frame.open_message = Some(match opener.start(&worker, directory, side, path, &updates) {
                        Ok(()) => "Opening file…".into(),
                        Err(error) => format!("Cannot open file: {error:#}"),
                    });
                }
                Some(Intent::Navigate(side, action)) => {
                    if side == Side::Remote {
                        location = None;
                        frame.located_file = None;
                        frame.location_missing = false;
                    }
                    next_id = next_id.wrapping_add(1);
                    navigate(&mut frame, &worker, &mut reads, side, action, next_id);
                }
                Some(Intent::Locate(path)) => {
                    restored_remote.clear();
                    location = Some(Location::Path(path));
                }
                Some(Intent::Transfer(request)) => {
                    let result = start_batch(&mut batch, request, &frame, &options.filters, options.policy);
                    frame.transfer_message = result.err().map(|error| format!("{error:#}"));
                }
                Some(Intent::Control(id, action)) => {
                    if let Some(batch) = batch.as_mut() {
                        frame.transfer_message = batch.control(&worker, id, action)
                            .err().map(|error| format!("{error:#}"));
                    }
                }
                Some(Intent::Resolve { id, choice, apply_to_batch }) => {
                    if let Some(batch) = batch.as_mut() {
                        frame.transfer_message = batch.resolve(&worker, id, choice, apply_to_batch)
                            .err().map(|error| format!("{error:#}"));
                    }
                }
                None => break None,
            },
        }
        advance_location(&mut location, &mut frame, &worker, &mut reads, &mut next_id);
        if batch.as_ref().is_some_and(Batch::ready_to_finish)
            && let Some(finished) = batch.take()
        {
            let (message, refresh) = finished.finish();
            frame.transfer_message = message;
            if let Some((side, destination)) = refresh {
                let current = match side {
                    Side::Local => &frame.local,
                    Side::Remote => &frame.remote,
                };
                if current.listing.path == destination
                    && (side != Side::Remote || location.is_none())
                {
                    next_id = next_id.wrapping_add(1);
                    navigate(
                        &mut frame,
                        &worker,
                        &mut reads,
                        side,
                        Navigate::Refresh,
                        next_id,
                    );
                }
            }
        }
        frame.batch = batch.as_ref().map(Batch::view);
        publish(&updates, wake_ui, &frame);
    };

    opener.stop();
    if let Some(reason) = reason {
        frame.local.available = false;
        frame.open_message = None;
        frame.remote.available = false;
        frame.local.pending = None;
        frame.remote.pending = None;
        frame.located_file = None;
        frame.location_missing = false;
        frame.batch = None;
        frame.error = Some(reason);
        updates.send_replace(Some(frame));
        latency.disconnected();
        wake_ui();
    }
    if let Some(batch) = &mut batch {
        batch.stop_feed();
    }
    drop(events);
    if let Err(error) = worker.shutdown().await {
        tracing::warn!(%error, "egui preview could not finish SFTP shutdown");
    }
    if let Some(batch) = batch {
        batch.join().await;
    }
    opener.shutdown().await;
    reads.shutdown().await;
}

fn advance_location(
    location: &mut Option<Location>,
    frame: &mut Frame,
    worker: &SshSessionHandle,
    reads: &mut LocalReads,
    next_id: &mut u64,
) {
    let id = next_id.wrapping_add(1);
    if let Some(action) = Location::next(location, frame, id) {
        *next_id = id;
        navigate(frame, worker, reads, Side::Remote, action, id);
        if frame.remote.pending.is_none() {
            *location = None;
        }
    }
}

fn publish(updates: &watch::Sender<Option<Frame>>, wake_ui: &impl Fn(), frame: &Frame) {
    updates.send_replace(Some(frame.clone()));
    wake_ui();
}

fn navigate(
    frame: &mut Frame,
    worker: &SshSessionHandle,
    reads: &mut LocalReads,
    side: Side,
    action: Navigate,
    id: u64,
) {
    let directory = match side {
        Side::Local if reads.is_empty() => &mut frame.local,
        Side::Local => return,
        Side::Remote => &mut frame.remote,
    };
    let Some((path, more)) = directory.request(side, action, id) else {
        return;
    };
    let result = match side {
        Side::Local => {
            reads.spawn_blocking(move || read_local(&path));
            Ok(())
        }
        Side::Remote if more => worker.request_load_more_sftp(id),
        Side::Remote => worker.request_list_sftp(id, path),
    };
    if let Err(error) = result {
        directory.fail(format!("{error:#}"));
    }
}

fn restore_remote_path(
    frame: &mut Frame,
    worker: &SshSessionHandle,
    reads: &mut LocalReads,
    next_id: &mut u64,
    path: &mut String,
) {
    if !path.is_empty() && frame.remote.transfer_ready() {
        let path = std::mem::take(path);
        if path != frame.remote.listing.path {
            *next_id = next_id.wrapping_add(1);
            navigate(
                frame,
                worker,
                reads,
                Side::Remote,
                Navigate::Open(path),
                *next_id,
            );
        }
    }
}

fn browser_event(directory: &mut Directory, event: SftpBrowserEvent) {
    match event {
        SftpBrowserEvent::DirectoryPage {
            request_id,
            path,
            entries,
            append,
            has_more,
            truncated,
        } if directory.accepts(request_id, append) => {
            if let Err(error) = validate_path(&path) {
                directory.available = false;
                directory.fail(error.to_string());
                return;
            }
            let mut rows: Vec<_> = entries
                .into_iter()
                .filter(|entry| validate_path(&entry.path).is_ok())
                .map(|entry| Entry {
                    name: entry.name,
                    path: entry.path,
                    directory: entry.is_dir,
                    symlink: entry.is_symlink,
                    regular_file: !entry.is_dir && !entry.is_symlink,
                    size: entry.size,
                    modified: modified(entry.modified.map(i64::from)),
                })
                .collect();
            if let Some(id) = request_id.filter(|_| append) {
                if directory.listing.path != path {
                    directory.fail("The remote directory changed. Refresh to continue.".into());
                } else {
                    directory.append(id, &path, rows, has_more, truncated);
                }
            } else {
                sort_entries(&mut rows);
                directory.complete(Listing {
                    path,
                    entries: Arc::new(rows),
                    has_more,
                    truncated,
                });
            }
        }
        SftpBrowserEvent::Failed {
            request_id,
            message,
        } if request_id.is_none() || request_id == directory.pending.map(|pending| pending.id) => {
            directory.fail(message);
        }
        SftpBrowserEvent::Closed => {
            directory.available = false;
            directory.pending = None;
        }
        _ => {}
    }
}

fn start_batch(
    batch: &mut Option<Batch>,
    request: Request,
    frame: &Frame,
    filters: &watch::Receiver<Arc<[String]>>,
    policy: SftpTransferPolicy,
) -> Result<()> {
    ensure!(batch.is_none(), "A transfer batch is already in progress.");
    let filters = Arc::clone(&filters.borrow());
    *batch = Some(Batch::start(
        request,
        &frame.local,
        &frame.remote,
        &filters,
        usize::from(policy.per_tab_transfers),
    )?);
    Ok(())
}

#[cfg(test)]
mod tests;
