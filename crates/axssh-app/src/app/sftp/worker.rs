use crate::terminal_targets::{FileTarget, SourcePosition};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Result, ensure};
use axssh_config::config::{ConfigStore, SftpTransferPolicy};
use axssh_transport::sftp::{
    SftpBrowserEvent, SftpConflictChoice, SftpRecovery, SftpTransferAction, SftpTransferEvent,
    SftpWriteEvent, SftpWriteOperation,
};
use axssh_transport::ssh::{SshSessionEvent, SshSessionHandle};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Duration, Instant};
use uuid::Uuid;

use super::directory::{
    Directory, Entry, Listing, Navigate, Side, modified, read_local, sort_entries, validate_path,
};
use super::location::Location;
use super::transfers::{Batch, Destination, History, Request, View};
use crate::app::session::ssh::{self, Target};
use crate::sftp_paths::validate_remote_entry_name;
use crate::{
    app::session::latency::{Latency, Publisher},
    connection_latency::Observation,
};

pub(super) enum Intent {
    NewFolder,
    CreateFolder {
        connection: Uuid,
        destination: Destination,
        name: String,
    },
    Open(Side, String),
    Edit(String),
    UploadEdit,
    CloseEdit,
    Reconnect,
    Recover(Uuid),
    ClearHistory,
    Navigate(Side, Navigate),
    Locate(FileTarget),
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
    pub(super) edit: Option<super::edit::View>,
    pub(super) recoveries: Arc<[SftpRecovery]>,
    pub(super) local: Directory,
    pub(super) remote: Directory,
    pub(super) remote_home: String,
    pub(super) creating_folder: bool,
    pub(super) connection: Uuid,
    pub(super) error: Option<String>,
    pub(super) batch: Option<View>,
    pub(super) history: History,
    pub(super) transfer_message: Option<String>,
    pub(super) located_file: Option<(u64, String)>,
    pub(super) location_missing: bool,
}

pub(in crate::app) struct Options {
    pub(in crate::app) paths: super::WorkspacePaths,
    pub(in crate::app) policy: SftpTransferPolicy,
    pub(in crate::app) filters: watch::Receiver<Arc<[String]>>,
    pub(in crate::app) link_path: Option<FileTarget>,
    pub(in crate::app) edit_limit: u64,
    pub(in crate::app) recovery_root: PathBuf,
    pub(in crate::app) checkpoint_id: Uuid,
    pub(in crate::app) config: ConfigStore,
}

pub(in crate::app) struct Session {
    pub(super) intents: mpsc::Sender<Intent>,
    pub(super) frames: watch::Receiver<Option<Frame>>,
    pub(super) latency: Latency,
    pub(super) runtime: Handle,
    pub(super) checkpoint_id: Uuid,
    preserve: Arc<AtomicBool>,
}

impl Session {
    pub(in crate::app) fn start(
        runtime: &Handle,
        task_lifetime: watch::Receiver<()>,
        job: ssh::Job,
        options: Options,
        wake_ui: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (intents, commands) = mpsc::channel(8);
        let (updates, frames) = watch::channel(None);
        let (latency, publisher) = Latency::channel();
        let checkpoint_id = options.checkpoint_id;
        let preserve = Arc::new(AtomicBool::new(false));
        let preserve_for_worker = preserve.clone();
        runtime.spawn(async move {
            run(
                job,
                options,
                commands,
                updates,
                publisher,
                &wake_ui,
                preserve_for_worker,
            )
            .await;
            drop(task_lifetime);
            wake_ui();
        });
        Self {
            intents,
            frames,
            latency,
            runtime: runtime.clone(),
            checkpoint_id,
            preserve,
        }
    }

    pub(super) fn preserve_transfers(&self) {
        self.preserve.store(true, Ordering::Release);
    }
}

type LocalReads = JoinSet<Result<Listing>>;

async fn run(
    mut job: ssh::Job,
    mut options: Options,
    mut commands: mpsc::Receiver<Intent>,
    updates: watch::Sender<Option<Frame>>,
    mut latency: Publisher,
    wake_ui: &impl Fn(),
    preserve: Arc<AtomicBool>,
) {
    loop {
        run_connection(
            &mut job,
            &mut options,
            &mut commands,
            &updates,
            &mut latency,
            wake_ui,
            &preserve,
        )
        .await;
        loop {
            tokio::select! {
                _ = updates.closed() => return,
                command = commands.recv() => match command {
                    Some(Intent::Reconnect) => break,
                    None => return,
                    Some(_) => {}
                }
            }
        }
        let previous = updates.send_replace(None);
        wake_ui();
        let profile = crate::app::session::reconnect::load_profile(
            &options.config,
            job.profile_id(),
            &updates,
        )
        .await;
        if updates.is_closed() {
            return;
        }
        // Never carry a recovery directory to a different saved connection.
        if !profile.is_some_and(|profile| job.matches_saved_profile(&profile)) {
            if let Some(mut frame) = previous {
                frame.error = Some(
                    "The saved connection changed or is unavailable. Open it again to connect."
                        .into(),
                );
                publish(&updates, wake_ui, &frame);
            }
            return;
        }
    }
}

async fn run_connection(
    job: &mut ssh::Job,
    options: &mut Options,
    commands: &mut mpsc::Receiver<Intent>,
    updates: &watch::Sender<Option<Frame>>,
    latency: &mut Publisher,
    wake_ui: &impl Fn(),
    preserve: &AtomicBool,
) {
    let mut frame = Frame::default();
    let ssh::Connection {
        worker,
        mut events,
        sftp_home,
        initial_directory,
        recoveries,
        mut system_probe,
    } = match job
        .connect(
            Target::Sftp {
                policy: options.policy,
                recovery_root: Some(options.recovery_root.clone()),
            },
            updates,
            wake_ui,
        )
        .await
    {
        Ok(connection) => connection,
        Err(error) => {
            frame.error = Some(error.message);
            publish(updates, wake_ui, &frame);
            return;
        }
    };
    worker.set_latency_foreground(latency.foreground());
    latency.connected(wake_ui);
    frame.recoveries = recoveries.into();
    frame.remote_home = sftp_home;
    frame.connection = Uuid::new_v4();

    let mut opener = super::preview::Opener::default();
    let mut editor = super::edit::Editor::default();
    let mut reads = LocalReads::new();
    let mut batch: Option<Batch> = None;
    let mut creating_folder: Option<(Uuid, String)> = None;
    let mut local_refresh = DirectoryRefresh::default();
    let mut remote_refresh = DirectoryRefresh::default();
    let mut next_id = 0u64;
    let mut location = options.link_path.take().map(Location::Path);
    let mut source = None;
    frame.local.begin_initial_read();
    let local = options.paths.local.clone();
    reads.spawn_blocking(move || read_local(&local));
    let mut restored_remote = options.paths.remote.clone();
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
    advance_location(
        &mut location,
        &mut frame,
        &worker,
        &mut reads,
        &mut next_id,
        &mut source,
    );
    publish(updates, wake_ui, &frame);
    let reason = loop {
        let refresh_deadline = local_refresh.deadline();
        tokio::select! {
            () = wait_for_refresh(refresh_deadline),
                if frame.local.pending.is_none() => {}
            _ = updates.closed() => break None,
            foreground = latency.foreground_changed() => {
                worker.set_latency_foreground(foreground);
                continue;
            }
            Some(result) = opener.tasks.join_next(), if !opener.tasks.is_empty() => {
                if updates.is_closed() {
                    break None;
                }
                frame.open_message = Some(opener.finish(&worker, result.map_err(anyhow::Error::from).and_then(|r| r)));
            }
            Some(result) = editor.tasks.join_next(), if !editor.tasks.is_empty() => {
                let result = result.map_err(anyhow::Error::from).and_then(|result| result)
                    .and_then(|work| editor.finish(&worker, work, options.edit_limit));
                frame.open_message = Some(edit_message(result));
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
                    if let Some((id, _)) = creating_folder.as_ref()
                        && matches!(&event,
                            SftpWriteEvent::Completed { operation_id, .. }
                            | SftpWriteEvent::Failed { operation_id, .. } if operation_id == id)
                        && let Some((_, parent)) = creating_folder.take()
                    {
                        frame.creating_folder = false;
                        match event {
                            SftpWriteEvent::Completed { .. } => {
                                frame.open_message = None;
                                remote_refresh.queue(&frame.remote, &parent, Duration::ZERO);
                            }
                            SftpWriteEvent::Failed { message, .. } => {
                                frame.open_message = Some(format!("Cannot create remote folder: {message}"));
                            }
                            _ => {}
                        }
                    } else if let Some(result) = editor.event(&event, updates, options.edit_limit) {
                        frame.open_message = Some(edit_message(result));
                    } else if let Err(error) = opener.event(event, updates) {
                        frame.open_message = Some(format!("Cannot open file: {error:#}"));
                    }
                }
                Some(SshSessionEvent::Sftp(SftpBrowserEvent::Opened { home })) => {
                    frame.remote_home = home;
                }
                Some(SshSessionEvent::Sftp(event)) => {
                    browser_event(&mut frame.remote, event);
                    restore_remote_path(&mut frame, &worker, &mut reads, &mut next_id, &mut restored_remote);
                }
                Some(SshSessionEvent::SftpTransfer(event)) => {
                    if opener.transfer_event(&event, updates) {
                        frame.open_message = Some("Finishing source download…".into());
                    } else if let Some(batch) = &mut batch {
                        let refresh_download = matches!(event,
                            SftpTransferEvent::Completed { .. }
                            | SftpTransferEvent::DiscoveryFinished { .. }
                            | SftpTransferEvent::DiscoveryFailed { .. });
                        if !batch.event(event, &mut frame.history) {
                            continue;
                        }
                        if refresh_download && let Some(path) = batch.download_destination() {
                            local_refresh.queue(&frame.local, path, DOWNLOAD_REFRESH_DELAY);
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
                Some(Intent::Reconnect | Intent::NewFolder) => {}
                Some(Intent::CreateFolder { connection, destination, name }) => {
                    let result = (|| {
                        ensure!(connection == frame.connection, "The SFTP connection changed.");
                        ensure!(creating_folder.is_none(), "A folder is already being created.");
                        let path = folder_path(&frame.remote, &destination, &name)?;
                        let id = Uuid::new_v4();
                        worker.request_sftp_write(id, SftpWriteOperation::CreateDirectory { path })?;
                        creating_folder = Some((id, destination.path));
                        frame.creating_folder = true;
                        Ok::<_, anyhow::Error>(())
                    })();
                    frame.open_message = result.err().map(|error| format!("Cannot create remote folder: {error:#}"));
                }
                Some(Intent::Recover(id)) => {
                    let result = if batch.is_none() {
                        recover_transfer(&mut frame, &worker, id).map(|new_batch| batch = Some(new_batch))
                    } else {
                        Err(anyhow::anyhow!("Wait for the active transfer batch."))
                    };
                    frame.transfer_message = result.err().map(|error| format!("{error:#}"));
                }
                Some(Intent::Edit(path)) => {
                    frame.open_message = Some(edit_message(editor.open(&worker, &frame.remote, path, options.edit_limit)
                        .map(|()| "Downloading the remote edit copy…".into())));
                }
                Some(Intent::UploadEdit) => {
                    frame.open_message = Some(edit_message(editor.upload(options.edit_limit)
                        .map(|()| "Reading the saved edit…".into())));
                }
                Some(Intent::CloseEdit) => frame.open_message = Some(edit_message(editor.close())),
                Some(Intent::Open(side, path)) => {
                    let directory = match side {
                        Side::Local => &frame.local,
                        Side::Remote => &frame.remote,
                    };
                    frame.open_message = Some(match opener.start(&worker, directory, side, path, updates) {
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
        advance_location(
            &mut location,
            &mut frame,
            &worker,
            &mut reads,
            &mut next_id,
            &mut source,
        );
        if let Some((path, position)) = source.take() {
            frame.open_message = Some(match opener.start_source(&frame.remote, path, position) {
                Ok(()) => "Preparing source download…".into(),
                Err(error) => format!("Cannot open source file: {error:#}"),
            });
        }
        finish_batch(&mut batch, &mut frame, &mut remote_refresh);
        if local_refresh.take_due(&frame.local, Instant::now()) {
            next_id = next_id.wrapping_add(1);
            navigate(
                &mut frame,
                &worker,
                &mut reads,
                Side::Local,
                Navigate::Refresh,
                next_id,
            );
        }
        if location.is_none() && remote_refresh.take_due(&frame.remote, Instant::now()) {
            next_id = next_id.wrapping_add(1);
            navigate(
                &mut frame,
                &worker,
                &mut reads,
                Side::Remote,
                Navigate::Refresh,
                next_id,
            );
        }
        frame.batch = batch.as_ref().map(Batch::view);
        frame.edit = editor.view();
        publish(updates, wake_ui, &frame);
    };

    opener.stop();
    editor.stop();
    if preserve.load(Ordering::Acquire) || reason.is_some() {
        worker.preserve_sftp_transfers_on_shutdown();
    }
    if let Some(reason) = reason {
        if !frame.local.listing.path.is_empty() {
            options.paths.local.clone_from(&frame.local.listing.path);
        }
        if !frame.remote.listing.path.is_empty() {
            options.paths.remote.clone_from(&frame.remote.listing.path);
        }
        frame.local.available = false;
        frame.open_message = frame
            .edit
            .take()
            .map(|edit| format!("Local edit copy kept at {}", edit.local.display()));
        frame.remote.available = false;
        frame.creating_folder = false;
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
    editor.tasks.shutdown().await;
    reads.shutdown().await;
}

const DOWNLOAD_REFRESH_DELAY: Duration = Duration::from_millis(150);

#[derive(Default)]
struct DirectoryRefresh {
    paths: Vec<(String, Instant)>,
}

impl DirectoryRefresh {
    fn queue(&mut self, directory: &Directory, path: &str, delay: Duration) {
        let relevant = |path: &str| {
            directory.listing.path == path
                || directory
                    .pending
                    .as_ref()
                    .is_some_and(|read| read.path.as_ref() == path)
        };
        // Keep at most the displayed path and the target of the in-flight read.
        self.paths.retain(|(path, _)| relevant(path));
        if relevant(path) && self.paths.iter().all(|(queued, _)| queued != path) {
            self.paths.push((path.to_owned(), Instant::now() + delay));
        }
    }

    fn deadline(&self) -> Option<Instant> {
        self.paths.iter().map(|(_, due)| *due).min()
    }

    fn take_due(&mut self, directory: &Directory, now: Instant) -> bool {
        if directory.pending.is_some() {
            return false;
        }
        let mut ready = false;
        self.paths.retain(|(path, due)| {
            if !directory.available || directory.listing.path != *path {
                return false;
            }
            ready = *due <= now;
            !ready
        });
        ready
    }
}

async fn wait_for_refresh(deadline: Option<Instant>) {
    if let Some(deadline) = deadline {
        tokio::time::sleep_until(deadline).await;
    } else {
        std::future::pending().await
    }
}

fn folder_path(directory: &Directory, destination: &Destination, name: &str) -> Result<String> {
    ensure!(
        destination.matches(directory) && destination.path.starts_with('/'),
        "The original remote directory is no longer ready."
    );
    let name = validate_remote_entry_name(name)?;
    let path = format!("{}/{name}", destination.path.trim_end_matches('/'));
    validate_path(&path)?;
    Ok(path)
}

fn recover_transfer(frame: &mut Frame, worker: &SshSessionHandle, id: Uuid) -> Result<Batch> {
    let recovery = frame
        .recoveries
        .iter()
        .find(|record| record.transfer_id == id)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Transfer recovery is no longer available."))?;
    let batch = Batch::recover(worker, recovery)?;
    frame.recoveries = frame
        .recoveries
        .iter()
        .filter(|record| record.transfer_id != id)
        .cloned()
        .collect();
    Ok(batch)
}

fn edit_message(result: Result<String>) -> String {
    result.unwrap_or_else(|error| format!("Remote edit: {error:#}"))
}

fn advance_location(
    location: &mut Option<Location>,
    frame: &mut Frame,
    worker: &SshSessionHandle,
    reads: &mut LocalReads,
    next_id: &mut u64,
    source: &mut Option<(String, SourcePosition)>,
) {
    let id = next_id.wrapping_add(1);
    if let Some(action) = Location::next(location, frame, id, source) {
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
        } if request_id.is_none()
            || request_id == directory.pending.as_ref().map(|pending| pending.id) =>
        {
            directory.fail(message);
        }
        SftpBrowserEvent::Closed => {
            directory.available = false;
            directory.pending = None;
        }
        _ => {}
    }
}

fn finish_batch(
    batch: &mut Option<Batch>,
    frame: &mut Frame,
    remote_refresh: &mut DirectoryRefresh,
) {
    if batch.as_ref().is_some_and(Batch::ready_to_finish)
        && let Some(finished) = batch.take()
    {
        frame.transfer_message = None;
        if let Some(destination) = finished.finish() {
            remote_refresh.queue(&frame.remote, &destination, Duration::ZERO);
        }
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
