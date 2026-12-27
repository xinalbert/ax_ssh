//! Bounded admission and presentation for one SFTP batch.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use axssh_transport::sftp::{
    SftpConflictChoice, SftpRecovery, SftpTransferAction, SftpTransferEvent,
    transfer_name_matches_filter,
};
use axssh_transport::ssh::SshSessionHandle;
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use uuid::Uuid;

use super::directory::{Directory, Entry, MAX_ENTRIES, Side};
use crate::sftp_uploads::{
    PreparedLocalUpload, UploadDiscoverySummary, discover_local_uploads_streaming,
};

pub(super) enum Request {
    Selection {
        from: Side,
        source_revision: u64,
        sources: Vec<String>,
        destination: Destination,
    },
    DroppedUpload {
        paths: Vec<PathBuf>,
        destination: Destination,
    },
}

#[derive(Clone)]
pub(super) struct Destination {
    pub(super) path: String,
    revision: u64,
}

impl Destination {
    pub(super) fn capture(directory: &Directory) -> Option<Self> {
        directory.transfer_ready().then(|| Self {
            path: directory.listing.path.clone(),
            revision: directory.revision,
        })
    }

    pub(super) fn matches(&self, directory: &Directory) -> bool {
        directory.transfer_ready()
            && self.revision == directory.revision
            && self.path == directory.listing.path
    }
}

enum Sources {
    Upload(Vec<PathBuf>),
    Download(Vec<Entry>),
}

#[derive(Clone)]
pub(super) struct View {
    pub(super) id: Uuid,
    pub(super) rows: Arc<[Row]>,
    waiting: Arc<[Download]>,
    next_download: usize,
    pub(super) discovering: bool,
    pub(super) paused: bool,
    pub(super) cancelling: bool,
}

impl View {
    pub(super) fn row_count(&self) -> usize {
        self.rows.len() + self.waiting.len() - self.next_download
    }

    pub(super) fn row_at(&self, index: usize) -> Option<&Row> {
        if index < self.rows.len() {
            self.rows.get(index)
        } else {
            self.waiting[self.next_download..]
                .get(index - self.rows.len())
                .map(|download| &download.row)
        }
    }
}

struct Download {
    remote_path: String,
    row: Row,
}

#[derive(Clone)]
pub(super) struct Row {
    pub(super) id: Uuid,
    pub(super) name: String,
    pub(super) target: String,
    pub(super) directory: bool,
    pub(super) progress: u64,
    pub(super) total: u64,
    pub(super) conflict: bool,
    pub(super) started: bool,
    pub(super) rate: u64,
    sample: Option<(Instant, u64)>,
    parent: Option<Uuid>,
}

impl Row {
    fn new(
        id: Uuid,
        name: String,
        target: String,
        directory: bool,
        total: u64,
        parent: Option<Uuid>,
    ) -> Self {
        Self {
            id,
            name,
            target,
            directory,
            progress: 0,
            total,
            conflict: false,
            started: false,
            rate: 0,
            sample: None,
            parent,
        }
    }

    fn reset_progress(&mut self, progress: u64) {
        self.progress = progress;
        self.rate = 0;
        self.sample = Some((Instant::now(), progress));
    }

    fn update_progress(&mut self, now: Instant, progress: u64) {
        let (time, bytes) = *self.sample.get_or_insert((now, progress));
        let elapsed = now.duration_since(time);
        if elapsed >= Duration::from_millis(250) {
            self.rate = (progress.saturating_sub(bytes) as f64 / elapsed.as_secs_f64()) as u64;
            self.sample = Some((now, progress));
        }
        self.progress = progress;
    }
}

const HISTORY_LIMIT: usize = 100;

#[derive(Clone, Default)]
pub(super) struct History(Arc<VecDeque<ResultRow>>);

impl History {
    pub(super) fn rows(&self) -> &VecDeque<ResultRow> {
        &self.0
    }

    pub(super) fn clear(&mut self) {
        self.0 = Arc::default();
    }

    fn push(&mut self, row: Row, result: Outcome) {
        let rows = Arc::make_mut(&mut self.0);
        if rows.len() == HISTORY_LIMIT {
            rows.pop_back();
        }
        rows.push_front(ResultRow {
            name: row.name,
            target: row.target,
            total: row.total,
            result,
        });
    }
}

#[derive(Clone)]
pub(super) struct ResultRow {
    pub(super) name: String,
    pub(super) target: String,
    pub(super) total: u64,
    pub(super) result: Outcome,
}

#[derive(Clone)]
pub(super) enum Outcome {
    Success,
    Failed(String),
}

pub(super) struct Batch {
    id: Uuid,
    from: Side,
    destination: String,
    window: usize,
    filters: Vec<String>,
    downloads: Arc<[Download]>,
    next_download: usize,
    files: Option<mpsc::Receiver<PreparedLocalUpload>>,
    scan: Option<JoinHandle<Result<UploadDiscoverySummary>>>,
    upload: Option<(Uuid, JoinHandle<Result<()>>)>,
    rows: Vec<Row>,
    completed: usize,
    skipped: usize,
    failed: usize,
    first_issue: Option<String>,
    paused: bool,
    cancelling: bool,
    refresh_upload_destination: bool,
}

pub(super) enum Input {
    Download,
    Upload(PreparedLocalUpload),
    ScanFinished(Result<UploadDiscoverySummary>),
    UploadAdmitted(Uuid, Result<()>),
    FeedClosed,
}

impl Batch {
    pub(super) fn start(
        request: Request,
        local: &Directory,
        remote: &Directory,
        filters: &[String],
        window: usize,
    ) -> Result<Self> {
        let (sources, destination) = resolve_request(request, local, remote)?;
        let from = match sources {
            Sources::Upload(_) => Side::Local,
            Sources::Download(_) => Side::Remote,
        };
        let mut batch = Self::new(from, destination, filters.to_vec(), window);
        match sources {
            Sources::Upload(paths) => {
                let destination = batch.destination.clone();
                let filters = batch.filters.clone();
                let (send, files) = mpsc::channel(16);
                batch.files = Some(files);
                batch.scan = Some(tokio::task::spawn_blocking(move || {
                    discover_local_uploads_streaming(paths, &destination, &filters, &send)
                }));
            }
            Sources::Download(mut selected) => {
                let count = selected.len();
                selected.retain(|entry| !transfer_name_matches_filter(&entry.name, &batch.filters));
                batch.skipped = count - selected.len();
                if batch.skipped != 0 {
                    batch.first_issue = Some("Some entries matched a transfer filter.".into());
                }
                let destination = PathBuf::from(&batch.destination);
                batch.downloads = selected
                    .into_iter()
                    .map(|entry| {
                        let target = destination.join(&entry.name);
                        Download {
                            remote_path: entry.path,
                            row: Row::new(
                                Uuid::new_v4(),
                                entry.name,
                                target.to_string_lossy().into_owned(),
                                entry.directory,
                                entry.size,
                                None,
                            ),
                        }
                    })
                    .collect();
            }
        }
        Ok(batch)
    }

    fn new(from: Side, destination: String, filters: Vec<String>, window: usize) -> Self {
        Self {
            id: Uuid::new_v4(),
            from,
            destination,
            window: window.max(1),
            filters,
            downloads: Arc::default(),
            next_download: 0,
            files: None,
            scan: None,
            upload: None,
            rows: Vec::new(),
            completed: 0,
            skipped: 0,
            failed: 0,
            first_issue: None,
            paused: false,
            cancelling: false,
            refresh_upload_destination: false,
        }
    }

    pub(super) fn recover(worker: &SshSessionHandle, recovery: SftpRecovery) -> Result<Self> {
        ensure!(
            !recovery.publication_uncertain,
            "Check the destination before retrying an interrupted publication."
        );
        let SftpRecovery {
            transfer_id,
            remote_path,
            local_path,
            total_bytes,
            offset,
            upload,
            ..
        } = recovery;
        if upload {
            let destination = super::directory::parent(Side::Remote, &remote_path)
                .context("Recovery record has no remote directory.")?;
            let mut batch = Self::new(Side::Local, destination, Vec::new(), 1);
            batch.admit_upload(
                worker,
                PreparedLocalUpload {
                    id: transfer_id,
                    local_path,
                    remote_path,
                    remote_directories: Vec::new(),
                    size: total_bytes,
                },
            );
            if let Some(row) = batch.row(transfer_id) {
                row.reset_progress(offset);
            }
            Ok(batch)
        } else {
            let destination = local_path
                .parent()
                .context("Recovery record has no local directory.")?;
            let name = local_path
                .file_name()
                .context("Recovery record has no file name.")?
                .to_string_lossy()
                .into_owned();
            let mut batch = Self::new(
                Side::Remote,
                destination.to_string_lossy().into_owned(),
                Vec::new(),
                1,
            );
            let mut row = Row::new(
                transfer_id,
                name,
                local_path.to_string_lossy().into_owned(),
                false,
                total_bytes,
                None,
            );
            row.reset_progress(offset);
            worker.request_resume_sftp_download(
                transfer_id,
                remote_path,
                local_path,
                total_bytes,
            )?;
            batch.rows.push(row);
            Ok(batch)
        }
    }

    pub(super) fn view(&self) -> View {
        View {
            id: self.id,
            rows: self.rows.clone().into(),
            waiting: self.downloads.clone(),
            next_download: self.next_download,
            discovering: self.scan.is_some(),
            paused: self.paused,
            cancelling: self.cancelling,
        }
    }

    pub(super) fn ready_to_finish(&self) -> bool {
        self.next_download == self.downloads.len()
            && self.rows.is_empty()
            && self.scan.is_none()
            && self.upload.is_none()
    }

    pub(super) fn download_destination(&self) -> Option<&str> {
        (self.from == Side::Remote).then_some(self.destination.as_str())
    }

    pub(super) fn finish(self) -> (Option<String>, Option<String>) {
        let needs_notice =
            self.cancelling || self.skipped != 0 || self.failed != 0 || self.first_issue.is_some();
        let message = needs_notice.then(|| {
            let heading = if self.cancelling {
                "Batch cancelled."
            } else {
                "Batch finished."
            };
            let mut message = format!(
                "{heading} {} completed, {} skipped, {} failed.",
                self.completed, self.skipped, self.failed
            );
            if let Some(issue) = self.first_issue {
                message.push(' ');
                message.push_str(&issue);
            }
            message
        });
        (
            message,
            self.refresh_upload_destination.then_some(self.destination),
        )
    }

    pub(super) async fn next(&mut self) -> Input {
        let admit = !self.paused
            && !self.cancelling
            && self.rows.iter().filter(|row| row.parent.is_none()).count() < self.window;
        tokio::select! {
            item = async {
                match &mut self.files {
                    Some(files) => files.recv().await,
                    None => None,
                }
            }, if admit && self.files.is_some() && self.upload.is_none() => {
                item.map_or(Input::FeedClosed, Input::Upload)
            }
            summary = async {
                match &mut self.scan {
                    Some(scan) => scan.await.context("local upload discovery task failed")?,
                    None => std::future::pending().await,
                }
            }, if self.files.is_none() && self.scan.is_some() => Input::ScanFinished(summary),
            result = async {
                match &mut self.upload {
                    Some((id, upload)) => (*id, upload.await.context("upload admission task failed").and_then(|result| result)),
                    None => std::future::pending().await,
                }
            }, if self.upload.is_some() => Input::UploadAdmitted(result.0, result.1),
            () = std::future::ready(()), if admit && self.next_download < self.downloads.len() => Input::Download,
            else => std::future::pending().await,
        }
    }

    pub(super) fn admit(&mut self, worker: &SshSessionHandle, input: Input, history: &mut History) {
        match input {
            Input::FeedClosed => self.files = None,
            Input::ScanFinished(result) => {
                self.scan = None;
                match result {
                    Ok(summary) => {
                        self.skipped = self.skipped.saturating_add(summary.skipped_entries);
                        if let Some(issue) = summary.first_issue {
                            self.first_issue.get_or_insert(issue);
                        }
                        if summary.discovered_files == 0 && summary.skipped_entries == 0 {
                            self.first_issue.get_or_insert_with(|| {
                                "The selection contained no files to upload.".into()
                            });
                        }
                    }
                    Err(error) if !self.cancelling => self.failure(format!("{error:#}")),
                    Err(_) => {}
                }
            }
            Input::Download => {
                let Some(download) = self.downloads.get(self.next_download) else {
                    return;
                };
                self.next_download += 1;
                let row = download.row.clone();
                match worker.request_open_sftp_file_in_batch(
                    row.id,
                    self.id,
                    download.remote_path.clone(),
                    PathBuf::from(&self.destination),
                    self.filters.clone(),
                    row.directory,
                ) {
                    Ok(()) => {
                        self.rows.push(row);
                    }
                    Err(error) => {
                        let message = format!("Cannot queue {}: {error:#}", row.name);
                        self.failure(message.clone());
                        history.push(row, Outcome::Failed(message));
                    }
                }
            }
            Input::Upload(file) => self.admit_upload(worker, file),
            Input::UploadAdmitted(id, result) => {
                self.upload = None;
                if let Err(error) = result
                    && let Some(row) = self.remove(id)
                    && !self.cancelling
                {
                    let message = format!("Cannot queue upload: {error:#}");
                    self.failure(message.clone());
                    history.push(row, Outcome::Failed(message));
                }
            }
        }
    }

    fn admit_upload(&mut self, worker: &SshSessionHandle, file: PreparedLocalUpload) {
        let id = file.id;
        let name = file
            .remote_path
            .rsplit('/')
            .next()
            .unwrap_or(&file.remote_path)
            .to_owned();
        self.refresh_upload_destination |= !file.remote_directories.is_empty();
        self.rows.push(Row::new(
            id,
            name,
            file.remote_path.clone(),
            false,
            file.size,
            None,
        ));
        let submitter = worker.sftp_upload_submitter();
        let runtime = Handle::current();
        let batch_id = self.id;
        // The submitter validates local file metadata before enqueueing.
        let task = tokio::task::spawn_blocking(move || {
            runtime.block_on(submitter.submit(
                batch_id,
                vec![(
                    id,
                    file.remote_path,
                    file.local_path,
                    file.size,
                    file.remote_directories,
                )],
            ))
        });
        self.upload = Some((id, task));
    }

    pub(super) fn control(
        &mut self,
        worker: &SshSessionHandle,
        id: Uuid,
        action: SftpTransferAction,
    ) -> Result<()> {
        if id != self.id || self.cancelling {
            return Ok(());
        }
        let roots: Vec<_> = self
            .rows
            .iter()
            .filter(|row| row.parent.is_none())
            .map(|row| row.id)
            .collect();
        if !roots.is_empty() {
            worker.request_sftp_transfer_action(action, false, roots)?;
        }
        match action {
            SftpTransferAction::Pause => self.paused = true,
            SftpTransferAction::Resume => self.paused = false,
            SftpTransferAction::Cancel => {
                self.cancelling = true;
                self.stop_feed();
            }
        }
        Ok(())
    }

    pub(super) fn resolve(
        &mut self,
        worker: &SshSessionHandle,
        id: Uuid,
        choice: SftpConflictChoice,
        apply_to_batch: bool,
    ) -> Result<()> {
        if !self.cancelling
            && let Some(row) = self
                .rows
                .iter_mut()
                .find(|row| row.id == id && row.conflict)
        {
            worker.request_resolve_sftp_conflict(id, choice, apply_to_batch)?;
            row.conflict = false;
        }
        Ok(())
    }

    pub(super) fn event(&mut self, event: SftpTransferEvent, history: &mut History) -> bool {
        match event {
            SftpTransferEvent::Queued {
                transfer_id,
                root_transfer_id,
                remote_path,
                local_path,
                upload,
                name,
                total_bytes,
            } => {
                let target = if upload {
                    remote_path
                } else {
                    local_path
                        .map_or_else(|| name.clone(), |path| path.to_string_lossy().into_owned())
                };
                if let Some(row) = self.row(transfer_id) {
                    row.target = target;
                    row.total = total_bytes;
                    row.reset_progress(0);
                    row.conflict = false;
                    row.started = false;
                } else if let Some(parent) = root_transfer_id
                    && self
                        .rows
                        .iter()
                        .any(|row| row.id == parent && row.directory)
                {
                    self.rows.push(Row::new(
                        transfer_id,
                        name,
                        target,
                        false,
                        total_bytes,
                        Some(parent),
                    ));
                } else {
                    return false;
                }
            }
            SftpTransferEvent::Started {
                transfer_id,
                total_bytes,
                ..
            } => {
                let Some(row) = self.row(transfer_id) else {
                    return false;
                };
                row.started = true;
                row.total = total_bytes;
                row.reset_progress(0);
            }
            SftpTransferEvent::Progress {
                transfer_id,
                downloaded_bytes,
                total_bytes,
            } => {
                let Some(row) = self.row(transfer_id) else {
                    return false;
                };
                row.started = true;
                row.total = total_bytes;
                row.update_progress(Instant::now(), downloaded_bytes);
            }
            SftpTransferEvent::ContinuedFromPartial {
                transfer_id,
                offset: downloaded_bytes,
                total_bytes,
            }
            | SftpTransferEvent::Resumed {
                transfer_id,
                downloaded_bytes,
                total_bytes,
            }
            | SftpTransferEvent::Paused {
                transfer_id,
                downloaded_bytes,
                total_bytes,
            } => {
                let Some(row) = self.row(transfer_id) else {
                    return false;
                };
                row.started = true;
                row.reset_progress(downloaded_bytes);
                row.total = total_bytes;
            }
            SftpTransferEvent::DownloadConflict { transfer_id, .. }
            | SftpTransferEvent::UploadConflict { transfer_id, .. } => {
                let Some(row) = self.row(transfer_id) else {
                    return false;
                };
                row.conflict = true;
            }
            SftpTransferEvent::Completed {
                transfer_id,
                local_path,
                total_bytes,
            } => {
                let Some(mut row) = self.remove(transfer_id) else {
                    return false;
                };
                row.total = total_bytes;
                if let Some(name) = local_path.file_name() {
                    row.name = name.to_string_lossy().into_owned();
                    row.target = local_path.to_string_lossy().into_owned();
                }
                self.refresh_upload_destination |= self.from == Side::Local;
                history.push(row, Outcome::Success);
                self.completed = self.completed.saturating_add(1);
            }
            SftpTransferEvent::Skipped { transfer_id } => {
                if self.remove(transfer_id).is_none() {
                    return false;
                }
                self.skipped = self.skipped.saturating_add(1);
            }
            SftpTransferEvent::Cancelled { transfer_id } => {
                if self.remove(transfer_id).is_none() {
                    return false;
                }
            }
            SftpTransferEvent::Failed {
                transfer_id,
                message,
                ..
            }
            | SftpTransferEvent::DiscoveryFailed {
                transfer_id,
                message,
                ..
            } => {
                let Some(row) = self.remove(transfer_id) else {
                    return false;
                };
                let root = row.parent.is_none();
                history.push(row, Outcome::Failed(message.clone()));
                if root {
                    self.failure(message);
                } else {
                    // Recursive failure totals arrive with the parent summary.
                    self.first_issue.get_or_insert(message);
                }
            }
            SftpTransferEvent::DiscoveryFinished {
                transfer_id,
                skipped_entries,
                filtered_entries,
                failed_files,
                cancelled,
                message,
                ..
            } => {
                if !self
                    .rows
                    .iter()
                    .any(|row| row.id == transfer_id && row.directory)
                {
                    return false;
                }
                // The worker emits the directory summary after all child outcomes.
                self.remove(transfer_id);
                self.skipped = self
                    .skipped
                    .saturating_add(skipped_entries)
                    .saturating_add(filtered_entries);
                if !cancelled {
                    self.failed = self.failed.saturating_add(failed_files);
                    if let Some(message) = message {
                        self.first_issue.get_or_insert(message);
                    }
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn stop_feed(&mut self) {
        self.files = None;
        self.downloads = Arc::default();
        self.next_download = 0;
    }

    pub(super) async fn join(self) {
        if let Some(scan) = self.scan
            && let Err(error) = scan.await
        {
            tracing::warn!(%error, "egui preview could not join SFTP upload discovery");
        }
        if let Some((_, upload)) = self.upload
            && let Err(error) = upload.await
        {
            tracing::warn!(%error, "egui preview could not join SFTP upload admission");
        }
    }

    fn row(&mut self, id: Uuid) -> Option<&mut Row> {
        self.rows.iter_mut().find(|row| row.id == id)
    }

    fn remove(&mut self, id: Uuid) -> Option<Row> {
        let position = self.rows.iter().position(|row| row.id == id)?;
        Some(self.rows.remove(position))
    }

    fn failure(&mut self, message: String) {
        self.failed = self.failed.saturating_add(1);
        self.first_issue.get_or_insert(message);
    }
}

fn resolve_request(
    request: Request,
    local: &Directory,
    remote: &Directory,
) -> Result<(Sources, String)> {
    match request {
        Request::Selection {
            from,
            source_revision,
            sources,
            destination,
        } => {
            let (source, target) = match from {
                Side::Local => (local, remote),
                Side::Remote => (remote, local),
            };
            ensure!(
                destination.matches(target),
                "The destination has changed. Select the entries again."
            );
            ensure!(
                source.transfer_ready() && source.revision == source_revision,
                "The source listing has changed. Select the entries again."
            );
            let mut paths: HashSet<_> = sources.iter().map(String::as_str).collect();
            let selected: Vec<_> = source
                .listing
                .entries
                .iter()
                .filter(|entry| entry.transferable() && paths.remove(entry.path.as_str()))
                .cloned()
                .collect();
            ensure!(
                !selected.is_empty() && paths.is_empty(),
                "Select files or folders in the current directory."
            );
            let inputs = match from {
                Side::Local => Sources::Upload(
                    selected
                        .into_iter()
                        .map(|entry| PathBuf::from(entry.path))
                        .collect(),
                ),
                Side::Remote => Sources::Download(selected),
            };
            Ok((inputs, destination.path))
        }
        Request::DroppedUpload { paths, destination } => {
            ensure!(
                destination.matches(remote),
                "The remote directory has changed. Drop the files again."
            );
            ensure!(
                !paths.is_empty()
                    && paths.len() <= MAX_ENTRIES
                    && paths.iter().all(|path| path.is_absolute()),
                "Drop up to {MAX_ENTRIES} local files or folders with absolute paths."
            );
            Ok((Sources::Upload(paths), destination.path))
        }
    }
}

#[cfg(test)]
mod tests;
