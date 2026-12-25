mod conflicts;
mod controls;
mod operations;

use conflicts::DownloadConflicts;
use controls::TransferControls;

use operations::SftpWriteWorker;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use russh::{ChannelStream, client};
use tokio::sync::{OwnedSemaphorePermit, oneshot};
use tokio::task::JoinSet;
use tokio::time::{Duration, Instant, MissedTickBehavior, interval, timeout};

use crate::sftp::{
    SFTP_TRANSFER_EVENT_CAPACITY, SFTP_TRANSFER_QUEUE_WINDOW, SftpBrowserHandle,
    SftpConflictChoice, SftpDiscoveredDownload, SftpDiscoverySummary, SftpDownloadHandle,
    SftpDownloadRequest, SftpDownloadRoot, SftpTransferAction, SftpUploadHandle, SftpUploadRequest,
    SftpWriteEvent, TransferCancellation, TransferRateLimiter, discover_download_requests,
    execute_sftp_write,
};

use super::*;

struct PendingSftpOpen {
    task_id: tokio::task::Id,
    cancellation: Option<oneshot::Sender<()>>,
    cancelled: bool,
    request: SftpDownloadRequest,
}

struct PendingDiscovery {
    cancellation: Option<oneshot::Sender<()>>,
    cancelled: bool,
    root: SftpDownloadRoot,
}

#[derive(Default)]
struct DirectoryTransferAggregate {
    is_directory: Option<bool>,
    discovered_files: usize,
    skipped_entries: usize,
    filtered_entries: usize,
    skipped_files: usize,
    failed_files: usize,
    message: Option<String>,
    children: HashSet<Uuid>,
    discovery_finished: bool,
    cancelled: bool,
}

fn finish_directory_transfer(
    transfers: &mut HashMap<Uuid, DirectoryTransferAggregate>,
    transfer_id: Uuid,
) -> Option<SftpTransferEvent> {
    let is_ready = transfers
        .get(&transfer_id)
        .is_some_and(|transfer| transfer.discovery_finished && transfer.children.is_empty());
    if !is_ready {
        return None;
    }
    let transfer = transfers.remove(&transfer_id)?;
    if transfer.is_directory == Some(false) {
        return None;
    }
    Some(SftpTransferEvent::DiscoveryFinished {
        transfer_id,
        discovered_files: transfer.discovered_files,
        skipped_entries: transfer.skipped_entries,
        filtered_entries: transfer.filtered_entries,
        skipped_files: transfer.skipped_files,
        failed_files: transfer.failed_files,
        cancelled: transfer.cancelled,
        message: transfer.message,
    })
}

fn complete_directory_child(
    transfers: &mut HashMap<Uuid, DirectoryTransferAggregate>,
    child_roots: &mut HashMap<Uuid, Uuid>,
    transfer_id: Uuid,
    outcome: &SftpTransferEvent,
) -> Option<SftpTransferEvent> {
    let root_id = child_roots.remove(&transfer_id)?;
    if let Some(transfer) = transfers.get_mut(&root_id)
        && transfer.children.remove(&transfer_id)
    {
        match outcome {
            SftpTransferEvent::Completed { .. } => {}
            SftpTransferEvent::Skipped { .. } => {
                transfer.skipped_files = transfer.skipped_files.saturating_add(1);
            }
            SftpTransferEvent::Failed { message, .. } => {
                transfer.failed_files = transfer.failed_files.saturating_add(1);
                transfer.message.get_or_insert_with(|| message.clone());
            }
            SftpTransferEvent::Cancelled { .. } => {
                transfer.failed_files = transfer.failed_files.saturating_add(1);
                transfer
                    .message
                    .get_or_insert_with(|| "One or more files were cancelled".to_owned());
            }
            _ => {}
        }
    }
    finish_directory_transfer(transfers, root_id)
}

async fn send_transfer_event_with_directory_state(
    event_tx: &mpsc::Sender<SshSessionEvent>,
    event: SftpTransferEvent,
    session_id: Uuid,
    directory_transfers: &mut HashMap<Uuid, DirectoryTransferAggregate>,
    child_roots: &mut HashMap<Uuid, Uuid>,
) -> bool {
    let terminal_child = match &event {
        SftpTransferEvent::Completed { transfer_id, .. }
        | SftpTransferEvent::Cancelled { transfer_id }
        | SftpTransferEvent::Skipped { transfer_id }
            if child_roots.contains_key(transfer_id) =>
        {
            Some((*transfer_id, event.clone()))
        }
        SftpTransferEvent::Failed {
            transfer_id,
            recoverable: false,
            ..
        } if child_roots.contains_key(transfer_id) => Some((*transfer_id, event.clone())),
        _ => None,
    };
    if !send_sftp_transfer_event(event_tx, event, session_id).await {
        return false;
    }
    if let Some((transfer_id, outcome)) = terminal_child
        && let Some(root_event) =
            complete_directory_child(directory_transfers, child_roots, transfer_id, &outcome)
        && !send_sftp_transfer_event(event_tx, root_event, session_id).await
    {
        return false;
    }
    true
}

struct DirectoryCancellationContext<'a> {
    directory_transfers: &'a mut HashMap<Uuid, DirectoryTransferAggregate>,
    child_roots: &'a mut HashMap<Uuid, Uuid>,
    discovery_by_transfer: &'a mut HashMap<Uuid, PendingDiscovery>,
    queued_discovery_roots: &'a mut VecDeque<SftpDownloadRoot>,
    deferred_discovered: &'a mut Option<SftpDiscoveredDownload>,
    queued_requests: &'a mut VecDeque<SftpDownloadRequest>,
    download_conflicts: &'a mut DownloadConflicts,
    pending_by_transfer: &'a mut HashMap<Uuid, PendingSftpOpen>,
    transfers: &'a [ActiveSftpTransfer],
    event_tx: &'a mpsc::Sender<SshSessionEvent>,
    session_id: Uuid,
}

async fn cancel_directory_download(transfer_id: Uuid, context: DirectoryCancellationContext<'_>) {
    let started = context.discovery_by_transfer.contains_key(&transfer_id);
    if let Some(aggregate) = context.directory_transfers.get_mut(&transfer_id) {
        aggregate.cancelled = true;
        if !started {
            aggregate.discovery_finished = true;
        }
    }
    cancel_pending_discovery(context.discovery_by_transfer, transfer_id);
    if let Some(index) = context
        .queued_discovery_roots
        .iter()
        .position(|root| root.transfer_id() == transfer_id)
    {
        context.queued_discovery_roots.remove(index);
    }
    if matches!(
        context.deferred_discovered,
        Some(SftpDiscoveredDownload::Request {
            root_transfer_id,
            ..
        }) if *root_transfer_id == transfer_id
    ) {
        *context.deferred_discovered = None;
    }

    let children = context
        .directory_transfers
        .get(&transfer_id)
        .map(|aggregate| aggregate.children.iter().copied().collect::<Vec<_>>())
        .unwrap_or_default();
    for child_id in children {
        if context.download_conflicts.cancel(child_id) {
            let _ = send_transfer_event_with_directory_state(
                context.event_tx,
                SftpTransferEvent::Cancelled {
                    transfer_id: child_id,
                },
                context.session_id,
                context.directory_transfers,
                context.child_roots,
            )
            .await;
            continue;
        }
        if context
            .queued_requests
            .iter()
            .any(|request| request.transfer_id() == child_id)
        {
            context
                .queued_requests
                .retain(|request| request.transfer_id() != child_id);
            let _ = send_transfer_event_with_directory_state(
                context.event_tx,
                SftpTransferEvent::Cancelled {
                    transfer_id: child_id,
                },
                context.session_id,
                context.directory_transfers,
                context.child_roots,
            )
            .await;
            continue;
        }
        if context.pending_by_transfer.contains_key(&child_id) {
            if cancel_pending_sftp_open(context.pending_by_transfer, child_id)
                == PendingSftpCancellation::Requested
            {
                let _ = send_transfer_event_with_directory_state(
                    context.event_tx,
                    SftpTransferEvent::Cancelled {
                        transfer_id: child_id,
                    },
                    context.session_id,
                    context.directory_transfers,
                    context.child_roots,
                )
                .await;
            }
            continue;
        }
        if let Some(transfer) = context
            .transfers
            .iter()
            .find(|transfer| transfer.transfer_id() == child_id)
        {
            transfer.cancel();
        }
    }
    if let Some(event) = finish_directory_transfer(context.directory_transfers, transfer_id) {
        let _ = send_sftp_transfer_event(context.event_tx, event, context.session_id).await;
    }
}

type SftpChannelStream = crate::sftp::SftpSession;
type BrowserChannelStream = ChannelStream<client::Msg>;

// A discovery can block on its bounded child queue. Reserve file capacity so
// discovery backpressure can never consume all channel admission permits.
const MAX_ACTIVE_SFTP_DISCOVERIES: usize = 1;
const MAX_BROWSER_REOPEN_ATTEMPTS: u8 = 2;
const BROWSER_REOPEN_DELAY: Duration = Duration::from_secs(1);
const BROWSER_REOPEN_STABILITY_WINDOW: Duration = Duration::from_secs(30);

struct SftpUploadStartContext<'a> {
    connection: &'a SshConnection,
    transfer_event_tx: &'a mpsc::Sender<SftpTransferEvent>,
}
enum ActiveSftpTransfer {
    Download(SftpDownloadHandle),
    Upload(SftpUploadHandle),
}

impl ActiveSftpTransfer {
    fn transfer_id(&self) -> Uuid {
        match self {
            Self::Download(transfer) => transfer.transfer_id(),
            Self::Upload(transfer) => transfer.transfer_id(),
        }
    }

    fn is_finished(&self) -> bool {
        match self {
            Self::Download(transfer) => transfer.is_finished(),
            Self::Upload(transfer) => transfer.is_finished(),
        }
    }

    fn cancel(&self) {
        match self {
            Self::Download(transfer) => transfer.cancel(),
            Self::Upload(transfer) => transfer.cancel(),
        }
    }

    async fn shutdown(self) -> Result<()> {
        match self {
            Self::Download(transfer) => transfer.shutdown().await,
            Self::Upload(transfer) => transfer.shutdown().await,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingSftpCancellation {
    Requested,
    AlreadyRequested,
    Missing,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn run_sftp_session(
    connection: SshConnection,
    session_id: Uuid,
    initial_path: String,
    mut command_rx: mpsc::Receiver<SshCommand>,
    event_tx: mpsc::Sender<SshSessionEvent>,
    policy: axssh_config::config::SftpTransferPolicy,
    latency_foreground_rx: watch::Receiver<bool>,
    preserve_sftp_transfers: Arc<AtomicBool>,
) {
    let per_tab_limit =
        usize::from(policy.per_tab_transfers).min(super::super::sftp_stream::TRANSFER_CHANNELS);
    let rate_limiter = Arc::new(TransferRateLimiter::new(policy.rate_bytes_per_second()));
    if !send_event(&event_tx, SshSessionEvent::Authenticated, session_id).await {
        disconnect_sftp_connection(&connection, session_id).await;
        return;
    }
    let (browser_event_tx, mut browser_events) = mpsc::channel(SFTP_EVENT_CAPACITY);
    let (transfer_event_tx, mut transfer_events) = mpsc::channel(SFTP_TRANSFER_EVENT_CAPACITY);
    let (discovered_download_tx, mut discovered_downloads) =
        mpsc::channel::<SftpDiscoveredDownload>(16);
    let stream = match open_initial_sftp_stream(&connection, &mut command_rx, session_id).await {
        None => {
            disconnect_sftp_connection(&connection, session_id).await;
            let _ = send_event(&event_tx, SshSessionEvent::Disconnected, session_id).await;
            return;
        }
        Some(Ok(stream)) => stream,
        Some(Err(error)) => {
            warn!(session_id = %session_id, %error, "SFTP-only worker failed to open subsystem");
            send_event(
                &event_tx,
                SshSessionEvent::Failed(bounded_error_message(&error)),
                session_id,
            )
            .await;
            disconnect_sftp_connection(&connection, session_id).await;
            return;
        }
    };
    let browser = match SftpBrowserHandle::spawn(
        &Handle::current(),
        stream,
        initial_path.clone(),
        browser_event_tx.clone(),
    ) {
        Ok(browser) => browser,
        Err(error) => {
            warn!(session_id = %session_id, %error, "SFTP-only worker failed to start browser");
            send_event(
                &event_tx,
                SshSessionEvent::Failed(bounded_error_message(&error)),
                session_id,
            )
            .await;
            disconnect_sftp_connection(&connection, session_id).await;
            return;
        }
    };
    let mut browser = browser;
    let mut latency = None::<LatencyMonitor>;
    let writes = SftpWriteWorker::spawn(connection.clone(), session_id, event_tx.clone());
    let mut latency_foreground_rx = Some(latency_foreground_rx);
    let mut connected = false;
    let mut failed = false;
    let mut browser_error: Option<String> = None;
    let mut browser_path = initial_path;
    let mut browser_reopen = JoinSet::<Result<BrowserChannelStream>>::new();
    let mut browser_reopen_attempts = 0_u8;
    let mut browser_ready_since = None::<Instant>;
    let mut transfers = Vec::<ActiveSftpTransfer>::new();
    let mut pending_openings = JoinSet::<Result<SftpChannelStream>>::new();
    let mut pending_by_transfer = HashMap::<Uuid, PendingSftpOpen>::new();
    let mut queued_requests = VecDeque::<SftpDownloadRequest>::new();
    let mut download_conflicts = DownloadConflicts::default();
    let mut queued_uploads = VecDeque::<SftpUploadRequest>::new();
    let mut active_upload_requests = HashMap::<Uuid, SftpUploadRequest>::new();
    let mut upload_queue_slots = HashMap::<Uuid, OwnedSemaphorePermit>::new();
    let mut pending_upload_conflicts = HashMap::<Uuid, SftpUploadRequest>::new();
    let mut batch_policies = HashMap::<Uuid, SftpConflictChoice>::new();
    let mut recent_policy_batches = VecDeque::<Uuid>::new();
    let upload_start_context = SftpUploadStartContext {
        connection: &connection,
        transfer_event_tx: &transfer_event_tx,
    };
    let mut controls = TransferControls::new(rate_limiter);
    let mut control_commands = VecDeque::<SshCommand>::new();
    let mut discoveries = JoinSet::<Result<SftpDiscoverySummary>>::new();
    let mut discovery_by_transfer = HashMap::<Uuid, PendingDiscovery>::new();
    let mut directory_transfers = HashMap::<Uuid, DirectoryTransferAggregate>::new();
    let mut child_roots = HashMap::<Uuid, Uuid>::new();
    let mut queued_discovery_roots = VecDeque::<SftpDownloadRoot>::new();
    let mut deferred_discovered = None::<SftpDiscoveredDownload>;
    let mut release_probes = JoinSet::<Option<String>>::new();
    let mut release_probe_started = false;
    let liveness_connection = connection.clone();
    let mut queue_retry = interval(Duration::from_millis(100));
    queue_retry.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let transport_closed = wait_for_transport_close(move || liveness_connection.is_closed());
    tokio::pin!(transport_closed);
    loop {
        let live = transfers
            .iter()
            .map(ActiveSftpTransfer::transfer_id)
            .chain(pending_by_transfer.keys().copied())
            .chain(queued_requests.iter().map(SftpDownloadRequest::transfer_id))
            .chain(queued_uploads.iter().map(SftpUploadRequest::transfer_id))
            .chain(pending_upload_conflicts.keys().copied())
            .chain(download_conflicts.pending_ids())
            .chain(discovery_by_transfer.keys().copied())
            .chain(directory_transfers.keys().copied())
            .chain(
                queued_discovery_roots
                    .iter()
                    .map(SftpDownloadRoot::transfer_id),
            )
            .collect::<HashSet<_>>();
        controls.retain_live(&live);
        start_queued_sftp_transfers(
            &mut queued_requests,
            &mut pending_openings,
            &mut pending_by_transfer,
            &connection,
            transfers.len(),
            per_tab_limit,
            &controls,
        );
        start_queued_uploads(
            &mut queued_uploads,
            &mut active_upload_requests,
            &mut transfers,
            &pending_by_transfer,
            &upload_start_context,
            per_tab_limit,
            &controls,
        );
        if discoveries.len() < MAX_ACTIVE_SFTP_DISCOVERIES
            && let Some(index) = queued_discovery_roots
                .iter()
                .position(|root| controls.runnable(root.transfer_id()))
            && let Some(root) = queued_discovery_roots.remove(index)
        {
            let control = controls.get(root.transfer_id());
            spawn_pending_sftp_discovery(
                &mut discoveries,
                &mut discovery_by_transfer,
                &connection,
                root,
                discovered_download_tx.clone(),
                control,
            );
        }
        tokio::select! {
            _ = queue_retry.tick(), if !queued_uploads.is_empty() => {}
            event = async {
                match latency.as_mut() {
                    Some(monitor) => monitor.next_event().await,
                    None => std::future::pending().await,
                }
            } => {
                if !send_event(&event_tx, event, session_id).await { break; }
            }
            _ = &mut transport_closed => {
                info!(%session_id, "SSH transport closed during SFTP session");
                break;
            }
            reopened = browser_reopen.join_next(), if !browser_reopen.is_empty() => {
                match reopened {
                    Some(Ok(Ok(stream))) => {
                        // Install the browser before processing its events,
                        // including an immediate failure and Closed.
                        let new_browser = match SftpBrowserHandle::spawn(
                            &Handle::current(), stream, browser_path.clone(), browser_event_tx.clone(),
                        ) {
                            Ok(new_browser) => new_browser,
                            Err(error) => {
                                failed = true;
                                send_event(
                                    &event_tx,
                                    SshSessionEvent::Failed(bounded_error_message(&error)),
                                    session_id,
                                ).await;
                                break;
                            }
                        };
                        let previous_browser = std::mem::replace(&mut browser, new_browser);
                        if let Err(error) = previous_browser.shutdown().await {
                            warn!(%session_id, %error, "failed to join closed SFTP browser");
                        }
                        info!(%session_id, path = %browser_path, "SFTP browser channel reopened on existing SSH transport");
                    }
                    Some(Ok(Err(error))) => {
                        failed = true;
                        let message = browser_error
                            .take()
                            .map(|reason| format!("{reason}; SFTP browser channel reopen failed: {error}"))
                            .unwrap_or_else(|| format!("SFTP browser channel reopen failed: {error}"));
                        warn!(%session_id, error = %message, "SFTP browser channel could not be reopened");
                        send_event(&event_tx, SshSessionEvent::Failed(message), session_id).await;
                        break;
                    }
                    Some(Err(error)) => {
                        failed = true;
                        let message = browser_error
                            .take()
                            .map(|reason| format!("{reason}; SFTP browser reopen task failed: {error}"))
                            .unwrap_or_else(|| format!("SFTP browser reopen task failed: {error}"));
                        warn!(%session_id, error = %message, "SFTP browser channel could not be reopened");
                        send_event(&event_tx, SshSessionEvent::Failed(message), session_id).await;
                        break;
                    }
                    None => {}
                }
            }
            discovery = discoveries.join_next_with_id(), if !discoveries.is_empty() => {
                let _ = discovery;
            }
            discovered = discovered_downloads.recv(), if deferred_discovered.is_none() =>
            {
                let Some(discovered) = discovered else { continue; };
                deferred_discovered = Some(discovered);
            }
            _ = std::future::ready(()), if deferred_discovered.is_some() && available_sftp_transfer_slots(
                &transfers,
                &pending_by_transfer,
                &queued_requests,
            ).saturating_sub(download_conflicts.pending_len()) > 0 =>
            {
                let Some(discovered) = deferred_discovered.take() else { continue; };
                match discovered {
                    SftpDiscoveredDownload::Request { root_transfer_id, request } => {
                        if controls.get(root_transfer_id).is_cancelled() || discovery_by_transfer
                            .get(&root_transfer_id)
                            .is_some_and(|pending| pending.cancelled)
                            || directory_transfers
                                .get(&root_transfer_id)
                                .is_some_and(|aggregate| aggregate.cancelled)
                        {
                            continue;
                        }
                        let mut request = request;
                        request.enable_resume(connection.sftp_resume.as_ref());
                        let transfer_id = request.transfer_id();
                        if transfer_id != root_transfer_id {
                            child_roots.insert(transfer_id, root_transfer_id);
                            directory_transfers
                                .entry(root_transfer_id)
                                .or_default()
                                .children
                                .insert(transfer_id);
                        }
                        controls.register(transfer_id, (transfer_id != root_transfer_id).then_some(root_transfer_id));
                        let event = SftpTransferEvent::Queued {
                            transfer_id,
                            root_transfer_id: (transfer_id != root_transfer_id).then_some(root_transfer_id),
                            remote_path: request.remote_path().to_owned(),
                            local_path: request.local_path(),
                            upload: false,
                            name: request.name().to_owned(),
                            total_bytes: request.total_bytes(),
                        };
                        if send_sftp_transfer_event(&event_tx, event, session_id).await {
                            send_control_state(&event_tx, session_id, transfer_id, &controls).await;
                            queued_requests.push_back(request);
                        }
                    }
                    SftpDiscoveredDownload::Finished {
                        root_transfer_id,
                        name,
                        outcome,
                        recoverable,
                    } => {
                        let recoverable = recoverable && connection.is_closed();
                        let Some(mut discovery) = discovery_by_transfer.remove(&root_transfer_id) else {
                            continue;
                        };
                        discovery.cancelled |= controls.get(root_transfer_id).is_cancelled();
                        let aggregate = directory_transfers
                            .entry(root_transfer_id)
                            .or_default();
                        if discovery.cancelled {
                            aggregate.cancelled = true;
                            aggregate.discovery_finished = true;
                            if let Some(event) =
                                finish_directory_transfer(&mut directory_transfers, root_transfer_id)
                            {
                                let _ = send_sftp_transfer_event(&event_tx, event, session_id).await;
                            }
                        } else {
                            match outcome {
                                Ok(summary) if !summary.is_directory => {
                                    directory_transfers.remove(&root_transfer_id);
                                    let _ = send_sftp_transfer_event(
                                        &event_tx,
                                        SftpTransferEvent::DiscoveryFinished {
                                            transfer_id: root_transfer_id,
                                            discovered_files: summary.discovered_files,
                                            skipped_entries: summary.skipped_entries,
                                            filtered_entries: summary.filtered_entries,
                                            skipped_files: 0,
                                            failed_files: 0,
                                            cancelled: false,
                                            message: summary.first_issue,
                                        },
                                        session_id,
                                    )
                                    .await;
                                }
                                Ok(summary) => {
                                    aggregate.is_directory = Some(true);
                                    aggregate.discovered_files = summary.discovered_files;
                                    aggregate.skipped_entries = summary.skipped_entries;
                                    aggregate.filtered_entries = summary.filtered_entries;
                                    aggregate.message = summary.first_issue;
                                    aggregate.discovery_finished = true;
                                    if let Some(event) = finish_directory_transfer(
                                        &mut directory_transfers,
                                        root_transfer_id,
                                    ) {
                                        let _ = send_sftp_transfer_event(&event_tx, event, session_id).await;
                                    }
                                }
                                Err(_message) if aggregate.cancelled => {
                                    aggregate.discovery_finished = true;
                                    if let Some(event) = finish_directory_transfer(
                                        &mut directory_transfers,
                                        root_transfer_id,
                                    ) {
                                        let _ = send_sftp_transfer_event(&event_tx, event, session_id).await;
                                    }
                                }
                                Err(message) if recoverable => {
                                    directory_transfers.remove(&root_transfer_id);
                                    report_discovery_failure(
                                        &event_tx,
                                        session_id,
                                        &discovery.root,
                                        name,
                                        message,
                                        true,
                                    )
                                    .await;
                                }
                                Err(message) if aggregate.children.is_empty() => {
                                    directory_transfers.remove(&root_transfer_id);
                                    report_discovery_failure(
                                        &event_tx,
                                        session_id,
                                        &discovery.root,
                                        name,
                                        message,
                                        recoverable,
                                    )
                                    .await;
                                }
                                Err(message) => {
                                    aggregate.is_directory = Some(true);
                                    aggregate.failed_files =
                                        aggregate.failed_files.saturating_add(1);
                                    aggregate.message.get_or_insert(message);
                                    aggregate.discovery_finished = true;
                                    if let Some(event) = finish_directory_transfer(
                                        &mut directory_transfers,
                                        root_transfer_id,
                                    ) {
                                        let _ = send_sftp_transfer_event(&event_tx, event, session_id).await;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            probe = release_probes.join_next(), if !release_probes.is_empty() => {
                if let Some(Ok(release)) = probe {
                    let _ = send_event(
                        &event_tx,
                        SshSessionEvent::SystemRelease(release),
                        session_id,
                    )
                    .await;
                }
            }
            opening = pending_openings.join_next_with_id(), if !pending_openings.is_empty() => {
                let Some(opening) = opening else {
                    continue;
                };
                let task_id = match &opening {
                    Ok((task_id, _)) => *task_id,
                    Err(error) => error.id(),
                };
                let Some((transfer_id, mut pending)) = take_pending_sftp_open(
                    &mut pending_by_transfer,
                    task_id,
                ) else {
                    warn!(%session_id, ?task_id, "completed an untracked SFTP subsystem opening task");
                    let _ = opening;
                    continue;
                };

                if pending.cancelled {
                    let _ = opening;
                    continue;
                }

                if controls.get(transfer_id).is_cancelled() {
                    send_transfer_event_with_directory_state(&event_tx, SftpTransferEvent::Cancelled { transfer_id }, session_id, &mut directory_transfers, &mut child_roots).await;
                    continue;
                }
                match opening {
                    Ok((_, Ok(stream))) => {
                        download_conflicts.start(&mut pending.request);
                        let retry_connection = connection.clone();
                        transfers.push(ActiveSftpTransfer::Download(SftpDownloadHandle::spawn(
                            &Handle::current(),
                            stream,
                            move || {
                                let connection = retry_connection.clone();
                                async move { connection.open_sftp_session().await }
                            },
                            pending.request,
                            transfer_event_tx.clone(),
                            controls.get(transfer_id),
                        )));
                    }
                    Ok((_, Err(error))) => {
                        send_transfer_event_with_directory_state(
                            &event_tx,
                            SftpTransferEvent::Failed {
                                transfer_id,
                                message: bounded_error_message(&error),
                                recoverable: connection.is_closed(),
                            },
                            session_id,
                            &mut directory_transfers,
                            &mut child_roots,
                        )
                        .await;
                    }
                    Err(error) => {
                        warn!(%session_id, %transfer_id, %error, "SFTP subsystem opening task failed");
                        send_transfer_event_with_directory_state(
                            &event_tx,
                            SftpTransferEvent::Failed {
                                transfer_id,
                                message: bounded_text("SFTP subsystem opening task failed"),
                                recoverable: connection.is_closed(),
                            },
                            session_id,
                            &mut directory_transfers,
                            &mut child_roots,
                        )
                        .await;
                    }
                }
            }
            command = async {
                match control_commands.pop_front() { Some(command) => Some(command), None => command_rx.recv().await }
            } => {
                reap_finished_sftp_transfers(&mut transfers, &transfer_event_tx, session_id).await;
                let result = match command {
                    Some(SshCommand::ReadSystemRelease) => {
                        if release_probe_started {
                            continue;
                        }
                        release_probe_started = true;
                        let connection = connection.clone();
                        release_probes.spawn(async move { connection.read_system_release().await });
                        Ok(())
                    }
                    Some(SshCommand::ListSftp { request_id, path }) => {
                        if let Err(error) = browser.request_list(Some(request_id), path) {
                            send_sftp_event(&event_tx, SftpBrowserEvent::Failed {
                                request_id: Some(request_id),
                                message: bounded_error_message(&error),
                            }, session_id).await;
                        }
                        Ok(())
                    }
                    Some(SshCommand::LoadMoreSftp { request_id }) => {
                        if let Err(error) = browser.request_load_more(request_id) {
                            send_sftp_event(&event_tx, SftpBrowserEvent::Failed {
                                request_id: Some(request_id),
                                message: bounded_error_message(&error),
                            }, session_id).await;
                        }
                        Ok(())
                    }
                    Some(SshCommand::OpenSftpFile { root }) => {
                        let transfer_id = root.transfer_id();
                        let control = controls.register(transfer_id, None);
                        if control.is_cancelled() {
                            send_sftp_transfer_event(&event_tx, SftpTransferEvent::Cancelled { transfer_id }, session_id).await;
                            continue;
                        }
                        send_control_state(&event_tx, session_id, transfer_id, &controls).await;
                        tracing::info!(target: "ax_ssh::ssh::worker::sftp", %transfer_id, "SFTP download request received");
                        let expected_directory = root.expected_directory();
                        let single_file_request = match root.single_file_request() {
                            Ok(request) => request,
                            Err(error) => {
                                send_sftp_transfer_event(&event_tx, SftpTransferEvent::Failed {
                                    transfer_id,
                                    message: bounded_error_message(&error),
                                    recoverable: false,
                                }, session_id).await;
                                continue;
                            }
                        };
                        let already_active = transfers.iter().any(|transfer| transfer.transfer_id() == transfer_id)
                            || pending_by_transfer.contains_key(&transfer_id)
                            || discovery_by_transfer.contains_key(&transfer_id)
                            || directory_transfers.contains_key(&transfer_id)
                            || queued_discovery_roots.iter().any(|queued| queued.transfer_id() == transfer_id)
                            || queued_requests.iter().any(|request| request.transfer_id() == transfer_id)
                            || download_conflicts.contains(transfer_id);
                        if already_active {
                            send_sftp_transfer_event(
                                &event_tx,
                                SftpTransferEvent::Failed {
                                    transfer_id,
                                    message: "SFTP transfer is already active".to_owned(),
                                    recoverable: false,
                                },
                                session_id,
                            )
                            .await;
                            Ok(())
                        } else if let Some(mut request) = single_file_request {
                            request.enable_resume(connection.sftp_resume.as_ref());
                            if available_sftp_transfer_slots(&transfers, &pending_by_transfer, &queued_requests)
                                <= download_conflicts.pending_len() {
                                send_sftp_transfer_event(&event_tx, SftpTransferEvent::Failed {
                                    transfer_id,
                                    message: "SFTP download queue is full".to_owned(),
                                    recoverable: false,
                                }, session_id).await;
                            } else {
                                let event = SftpTransferEvent::Queued {
                                    transfer_id,
                                    root_transfer_id: None,
                                    remote_path: request.remote_path().to_owned(),
                                    local_path: request.local_path(),
                                    upload: false,
                                    name: request.name().to_owned(),
                                    total_bytes: request.total_bytes(),
                                };
                                if send_sftp_transfer_event(&event_tx, event, session_id).await {
                                    queued_requests.push_back(request);
                                }
                            }
                            Ok(())
                        } else if queued_discovery_roots.len() < SFTP_TRANSFER_QUEUE_WINDOW {
                            if expected_directory {
                                directory_transfers.insert(
                                    transfer_id,
                                    DirectoryTransferAggregate {
                                        is_directory: Some(true),
                                        ..DirectoryTransferAggregate::default()
                                    },
                                );
                            }
                            queued_discovery_roots.push_back(root);
                            Ok(())
                        } else {
                            send_sftp_transfer_event(
                                &event_tx,
                                SftpTransferEvent::Failed {
                                    transfer_id,
                                    message: "SFTP recursive discovery queue is full".to_owned(),
                                    recoverable: false,
                                },
                                session_id,
                            )
                            .await;
                            Ok(())
                        }
                    }
                    Some(SshCommand::OpenSftpFileAtLocalPath { mut request, resume }) => {
                        if resume {
                            request.enable_resume(connection.sftp_resume.as_ref());
                        }
                        let transfer_id = request.transfer_id();
                        let control = controls.register(transfer_id, None);
                        if control.is_cancelled() {
                            send_sftp_transfer_event(&event_tx, SftpTransferEvent::Cancelled { transfer_id }, session_id).await;
                            continue;
                        }
                        send_control_state(&event_tx, session_id, transfer_id, &controls).await;
                        let already_active = transfers.iter().any(|transfer| transfer.transfer_id() == transfer_id)
                            || pending_by_transfer.contains_key(&transfer_id)
                            || discovery_by_transfer.contains_key(&transfer_id)
                            || queued_requests.iter().any(|queued| queued.transfer_id() == transfer_id);
                        if already_active {
                            send_sftp_transfer_event(
                                &event_tx,
                                SftpTransferEvent::Failed {
                                    transfer_id,
                                    message: "SFTP transfer is already active".to_owned(),
                                    recoverable: false,
                                },
                                session_id,
                            )
                            .await;
                        } else if available_sftp_transfer_slots(&transfers, &pending_by_transfer, &queued_requests) == 0 {
                            send_sftp_transfer_event(
                                &event_tx,
                                SftpTransferEvent::Failed {
                                    transfer_id,
                                    message: "SFTP transfer queue is full".to_owned(),
                                    recoverable: false,
                                },
                                session_id,
                            )
                            .await;
                        } else {
                            let event = SftpTransferEvent::Queued {
                                transfer_id,
                                root_transfer_id: None,
                                remote_path: request.remote_path().to_owned(),
                                local_path: request.local_path(),
                                upload: false,
                                name: request.name().to_owned(),
                                total_bytes: request.total_bytes(),
                            };
                            if send_sftp_transfer_event(&event_tx, event, session_id).await {
                                queued_requests.push_back(request);
                            }
                        }
                        Ok(())
                    }
                    Some(SshCommand::OpenSftpUpload { mut request, queue_slot, accepted }) => {
                        request.enable_resume(connection.sftp_resume.as_ref());
                        let transfer_id = request.transfer_id();
                        let control = controls.register(transfer_id, None);
                        if control.is_cancelled() {
                            send_sftp_transfer_event(&event_tx, SftpTransferEvent::Cancelled { transfer_id }, session_id).await;
                            let _ = accepted.send(Ok(()));
                            continue;
                        }
                        send_control_state(&event_tx, session_id, transfer_id, &controls).await;
                        let already_active = transfers.iter().any(|transfer| transfer.transfer_id() == transfer_id)
                            || pending_by_transfer.contains_key(&transfer_id)
                            || discovery_by_transfer.contains_key(&transfer_id)
                            || queued_requests.iter().any(|queued| queued.transfer_id() == transfer_id)
                            || queued_uploads.iter().any(|queued| queued.transfer_id() == transfer_id)
                            || pending_upload_conflicts.contains_key(&transfer_id)
                            || upload_queue_slots.contains_key(&transfer_id);
                        if already_active {
                            let message = "SFTP transfer is already active".to_owned();
                            send_sftp_transfer_event(
                                &event_tx,
                                SftpTransferEvent::Failed { transfer_id, message: message.clone(), recoverable: false },
                                session_id,
                            ).await;
                            let _ = accepted.send(Err(message));
                        } else {
                            if let Some(&choice) = batch_policies.get(&request.batch_id()) {
                                request.set_conflict_choice(choice);
                            }
                            if send_sftp_transfer_event(&event_tx, upload_queued_event(&request), session_id).await {
                                upload_queue_slots.insert(transfer_id, queue_slot);
                                queued_uploads.push_back(request);
                                let _ = accepted.send(Ok(()));
                            } else {
                                let _ = accepted.send(Err("SFTP event receiver stopped".to_owned()));
                            }
                        }
                        Ok(())
                    }
                    Some(SshCommand::ResolveSftpConflict { transfer_id, choice, apply_to_batch }) => {
                        if let Some(mut request) = pending_upload_conflicts.remove(&transfer_id) {
                            let batch_id = request.batch_id();
                            if apply_to_batch {
                                if !batch_policies.contains_key(&batch_id) {
                                    if recent_policy_batches.len() >= 32
                                        && let Some(oldest) = recent_policy_batches.pop_front()
                                    {
                                        batch_policies.remove(&oldest);
                                    }
                                    recent_policy_batches.push_back(batch_id);
                                }
                                batch_policies.insert(batch_id, choice);
                            }
                            request.set_conflict_choice(choice);
                            let mut resolved = vec![request];
                            if apply_to_batch {
                                let ids = pending_upload_conflicts.iter()
                                    .filter_map(|(id, pending)| (pending.batch_id() == batch_id).then_some(*id))
                                    .collect::<Vec<_>>();
                                for id in ids {
                                    if let Some(mut pending) = pending_upload_conflicts.remove(&id) {
                                        pending.set_conflict_choice(choice);
                                        resolved.push(pending);
                                    }
                                }
                            }
                            for request in resolved {
                                if send_sftp_transfer_event(&event_tx, upload_queued_event(&request), session_id).await {
                                    queued_uploads.push_back(request);
                                }
                            }
                        } else {
                            for request in download_conflicts.resolve(transfer_id, choice, apply_to_batch) {
                                let root = child_roots.get(&request.transfer_id()).copied();
                                if send_sftp_transfer_event(&event_tx, download_queued_event(&request, root), session_id).await {
                                    queued_requests.push_back(request);
                                }
                            }
                        }
                        Ok(())
                    }
                    Some(SshCommand::CancelSftpTransfer { transfer_id }) => {
                        controls.apply(SftpTransferAction::Cancel, false, vec![transfer_id]);
                        if !transfers.iter().any(|task| task.transfer_id() == transfer_id) {
                            discard_transfer_checkpoints(&connection, &writes, vec![transfer_id]).await;
                        }
                        if directory_transfers.contains_key(&transfer_id) {
                            cancel_directory_download(
                                transfer_id,
                                DirectoryCancellationContext {
                                    directory_transfers: &mut directory_transfers,
                                    child_roots: &mut child_roots,
                                    discovery_by_transfer: &mut discovery_by_transfer,
                                    queued_discovery_roots: &mut queued_discovery_roots,
                                    deferred_discovered: &mut deferred_discovered,
                                    queued_requests: &mut queued_requests,
                                    download_conflicts: &mut download_conflicts,
                                    pending_by_transfer: &mut pending_by_transfer,
                                    transfers: &transfers,
                                    event_tx: &event_tx,
                                    session_id,
                                },
                            )
                            .await;
                            Ok(())
                        } else if let Some(transfer) = transfers
                            .iter()
                            .find(|transfer| transfer.transfer_id() == transfer_id)
                        {
                            transfer.cancel();
                            Ok(())
                        } else if let Some(index) = queued_discovery_roots
                            .iter()
                            .position(|root| root.transfer_id() == transfer_id)
                        {
                            queued_discovery_roots.remove(index);
                            send_sftp_transfer_event(
                                &event_tx,
                                SftpTransferEvent::Cancelled { transfer_id },
                                session_id,
                            ).await;
                            Ok(())
                        } else if cancel_pending_discovery(&mut discovery_by_transfer, transfer_id) {
                            send_sftp_transfer_event(
                                &event_tx,
                                SftpTransferEvent::Cancelled { transfer_id },
                                session_id,
                            ).await;
                            Ok(())
                        } else if let Some(index) = queued_requests
                            .iter()
                            .position(|request| request.transfer_id() == transfer_id)
                        {
                            queued_requests.remove(index);
                            send_transfer_event_with_directory_state(
                                &event_tx,
                                SftpTransferEvent::Cancelled { transfer_id },
                                session_id,
                                &mut directory_transfers,
                                &mut child_roots,
                            ).await;
                            Ok(())
                        } else if download_conflicts.cancel(transfer_id) {
                            send_transfer_event_with_directory_state(
                                &event_tx, SftpTransferEvent::Cancelled { transfer_id }, session_id,
                                &mut directory_transfers, &mut child_roots,
                            ).await;
                            Ok(())
                        } else if let Some(index) = queued_uploads.iter().position(|request| request.transfer_id() == transfer_id) {
                            queued_uploads.remove(index);
                            upload_queue_slots.remove(&transfer_id);
                            send_sftp_transfer_event(&event_tx, SftpTransferEvent::Cancelled { transfer_id }, session_id).await;
                            Ok(())
                        } else if pending_upload_conflicts.remove(&transfer_id).is_some() {
                            upload_queue_slots.remove(&transfer_id);
                            send_sftp_transfer_event(&event_tx, SftpTransferEvent::Cancelled { transfer_id }, session_id).await;
                            Ok(())
                        } else {
                            match cancel_pending_sftp_open(
                                &mut pending_by_transfer,
                                transfer_id,
                            ) {
                                PendingSftpCancellation::Requested => {
                                    send_transfer_event_with_directory_state(
                                        &event_tx,
                                        SftpTransferEvent::Cancelled { transfer_id },
                                        session_id,
                                        &mut directory_transfers,
                                        &mut child_roots,
                                    )
                                    .await;
                                }
                                PendingSftpCancellation::AlreadyRequested => {}
                                PendingSftpCancellation::Missing => {
                                    send_sftp_transfer_event(&event_tx, SftpTransferEvent::Cancelled { transfer_id }, session_id).await;
                                }
                            }
                            Ok(())
                        }
                    }
                    Some(SshCommand::PauseSftpTransfer { transfer_id }) => {
                        control_commands.push_back(SshCommand::ControlSftpTransfers { action: SftpTransferAction::Pause, all: false, transfer_ids: vec![transfer_id] });
                        Ok(())
                    }
                    Some(SshCommand::ResumeSftpTransfer { transfer_id }) => {
                        control_commands.push_back(SshCommand::ControlSftpTransfers { action: SftpTransferAction::Resume, all: false, transfer_ids: vec![transfer_id] });
                        Ok(())
                    }
                    Some(SshCommand::ControlSftpTransfers { action, all, transfer_ids }) => {
                        let targets = controls.apply(action, all, transfer_ids);
                        if action == SftpTransferAction::Cancel {
                            for transfer_id in &targets { if let Some(aggregate) = directory_transfers.get_mut(transfer_id) { aggregate.cancelled = true; } }
                        }
                        for transfer_id in targets {
                            if action == SftpTransferAction::Cancel {
                                control_commands.push_back(SshCommand::CancelSftpTransfer { transfer_id });
                            } else {
                                send_control_state(&event_tx, session_id, transfer_id, &controls).await;
                            }
                        }
                        Ok(())
                    }
                    Some(SshCommand::SftpWrite { operation_id, operation }) => {
                        if let Err(error) = writes.request(operation_id, operation) {
                            send_event(&event_tx, SshSessionEvent::SftpWrite(SftpWriteEvent::Failed {
                                operation_id,
                                message: bounded_error_message(&error),
                            }), session_id).await;
                        }
                        Ok(())
                    }
                    Some(SshCommand::Disconnect) => {
                        info!(%session_id, "SFTP disconnect requested by controller");
                        break;
                    }
                    None => {
                        info!(%session_id, "SFTP controller command channel closed");
                        break;
                    }
                    Some(SshCommand::Tool { reply, .. }) => {
                        if reply.send(Err(anyhow::anyhow!("SSH tools require an SSH terminal pane"))).is_err() {
                            debug!("SSH tool requester cancelled");
                        }
                        Ok(())
                    }
                    Some(SshCommand::ClipboardImage { reply, .. }) => {
                        if reply.send(Err(anyhow::anyhow!("paste images into an SSH terminal pane"))).is_err() { debug!("attachment requester cancelled"); }
                        Ok(())
                    }
                    Some(SshCommand::Microphone { ready, finished, .. }) => {
                        if ready.send(Err(anyhow::anyhow!("microphone requires an SSH terminal pane"))).is_err() { debug!("microphone requester cancelled"); }
                        if finished.send(Ok(())).is_err() { debug!("microphone requester cancelled"); }
                        Ok(())
                    }
                    Some(SshCommand::Send { .. }) => {
                        Err(anyhow::anyhow!("SFTP-only session cannot accept terminal input"))
                    }
                };
                if let Err(error) = result {
                    failed = true;
                    send_event(
                        &event_tx,
                        SshSessionEvent::Failed(bounded_error_message(&error)),
                        session_id,
                    ).await;
                    break;
                }
            }
            transfer_event = transfer_events.recv() => {
                let Some(mut transfer_event) = transfer_event else {
                    failed = true;
                    send_event(
                        &event_tx,
                        SshSessionEvent::Failed("SFTP transfer event channel closed".to_owned()),
                        session_id,
                    )
                    .await;
                    break;
                };
                // A failed file stream does not prove loss of the SSH transport.
                // Exhausted local retries finish just this file while siblings run.
                if let SftpTransferEvent::Failed { recoverable, .. } = &mut transfer_event {
                    *recoverable &= connection.is_closed();
                }
                let conflict_id = match &transfer_event {
                    SftpTransferEvent::DownloadConflict { transfer_id, .. }
                    | SftpTransferEvent::UploadConflict { transfer_id, .. } => Some(*transfer_id),
                    _ => None,
                };
                if let Some(transfer_id) = conflict_id
                    && controls.get(transfer_id).is_cancelled()
                {
                    // A decision cannot revive a file cancelled while its
                    // conflict event was waiting in the bounded channel.
                    transfer_event = SftpTransferEvent::Cancelled { transfer_id };
                }
                let terminal_transfer_id = match &transfer_event {
                    SftpTransferEvent::Completed { transfer_id, .. }
                    | SftpTransferEvent::Cancelled { transfer_id }
                    | SftpTransferEvent::Failed { transfer_id, .. }
                    | SftpTransferEvent::Skipped { transfer_id }
                    | SftpTransferEvent::DownloadConflict { transfer_id, .. }
                    | SftpTransferEvent::UploadConflict { transfer_id, .. } => Some(*transfer_id),
                    SftpTransferEvent::Queued { .. }
                    | SftpTransferEvent::Started { .. }
                    | SftpTransferEvent::Progress { .. }
                    | SftpTransferEvent::CheckingPartial { .. }
                    | SftpTransferEvent::ContinuedFromPartial { .. }
                    | SftpTransferEvent::ControlState { .. }
                    | SftpTransferEvent::Paused { .. }
                    | SftpTransferEvent::Resumed { .. }
                    | SftpTransferEvent::DiscoveryFailed { .. }
                    | SftpTransferEvent::DiscoveryFinished { .. } => None,
                };
                let upload_terminal_id = match &transfer_event {
                    SftpTransferEvent::Completed { transfer_id, .. }
                    | SftpTransferEvent::Cancelled { transfer_id }
                    | SftpTransferEvent::Failed { transfer_id, .. }
                    | SftpTransferEvent::Skipped { transfer_id } => Some(*transfer_id),
                    _ => None,
                };
                if let Some(transfer_id) = terminal_transfer_id
                    && let Some(index) = transfers
                        .iter()
                        .position(|transfer| transfer.transfer_id() == transfer_id)
                {
                    let transfer = transfers.swap_remove(index);
                    if let Err(error) = transfer.shutdown().await {
                        warn!(%session_id, %transfer_id, %error, "failed to join completed SFTP transfer");
                    }
                }
                if let SftpTransferEvent::Cancelled { transfer_id }
                    | SftpTransferEvent::Skipped { transfer_id }
                    | SftpTransferEvent::Failed { transfer_id, recoverable: false, .. } = &transfer_event
                {
                    discard_transfer_checkpoints(&connection, &writes, vec![*transfer_id]).await;
                }
                let mut forward_event = true;
                if let SftpTransferEvent::DownloadConflict { transfer_id, local, .. } = &transfer_event {
                    if let Some(request) = download_conflicts.conflict(*transfer_id, local.clone()) {
                        let root = child_roots.get(transfer_id).copied();
                        if send_sftp_transfer_event(&event_tx, download_queued_event(&request, root), session_id).await {
                            queued_requests.push_back(request);
                        }
                        forward_event = false;
                    }
                } else if let Some(transfer_id) = terminal_transfer_id {
                    download_conflicts.finish(transfer_id);
                }
                if let SftpTransferEvent::UploadConflict {
                    transfer_id, batch_id, remote_size, remote_modified, ..
                } = &transfer_event
                    && let Some(mut request) = active_upload_requests.remove(transfer_id)
                {
                    request.set_expected_remote(*remote_size, *remote_modified);
                    if let Some(&choice) = batch_policies.get(batch_id) {
                        request.set_conflict_choice(choice);
                        if send_sftp_transfer_event(&event_tx, upload_queued_event(&request), session_id).await {
                            queued_uploads.push_back(request);
                        }
                        forward_event = false;
                    } else {
                        pending_upload_conflicts.insert(*transfer_id, request);
                    }
                } else if let Some(transfer_id) = terminal_transfer_id {
                    active_upload_requests.remove(&transfer_id);
                }
                if forward_event
                    && !send_transfer_event_with_directory_state(
                        &event_tx,
                        transfer_event,
                        session_id,
                        &mut directory_transfers,
                        &mut child_roots,
                    )
                    .await
                {
                    break;
                }
                if let Some(transfer_id) = upload_terminal_id {
                    upload_queue_slots.remove(&transfer_id);
                }
            }
            event = browser_events.recv() => {
                let Some(event) = event else {
                    failed = true;
                    send_event(
                        &event_tx,
                        SshSessionEvent::Failed("SFTP browser event channel closed".to_owned()),
                        session_id,
                    ).await;
                    break;
                };
                let closed = matches!(event, SftpBrowserEvent::Closed);
                let initial_page_ready = !connected && initial_sftp_directory_ready(&event);
                if let SftpBrowserEvent::Failed {
                    request_id: None,
                    message,
                } = &event
                {
                    browser_error = Some(message.clone());
                }
                if let SftpBrowserEvent::DirectoryPage { path, .. } = &event {
                    browser_path = path.clone();
                    browser_error = None;
                    browser_ready_since.get_or_insert_with(Instant::now);
                }
                if !send_sftp_event(&event_tx, event, session_id).await {
                    break;
                }
                if initial_page_ready {
                    if let Some(store) = connection.sftp_resume.clone() {
                        match tokio::task::spawn_blocking(move || Ok::<_, anyhow::Error>((store.recoveries()?, store.abandoned_ids()?))).await {
                            Ok(Ok((recoveries, abandoned))) => {
                                discard_transfer_checkpoints(&connection, &writes, abandoned).await;
                                if !recoveries.is_empty() && !send_event(&event_tx, SshSessionEvent::SftpRecovery(recoveries), session_id).await {
                                    break;
                                }
                            }
                            Ok(Err(error)) => warn!(%error, "cannot load SFTP recovery records"),
                            Err(error) => warn!(%error, "SFTP recovery record task failed"),
                        }
                    }
                    if !send_event(&event_tx, SshSessionEvent::Connected, session_id).await {
                        break;
                    }
                    connected = true;
                    if let Some(rx) = latency_foreground_rx.take() {
                        latency = Some(LatencyMonitor::new(connection.clone(), rx));
                    }
                }
                if closed {
                    if connection.is_closed() {
                        failed = true;
                        let message = browser_error
                            .take()
                            .unwrap_or_else(|| "SFTP subsystem channel closed unexpectedly".to_owned());
                        send_event(&event_tx, SshSessionEvent::Failed(message), session_id).await;
                        break;
                    }
                    if browser_reopen.is_empty() {
                        if browser_ready_since.take()
                            .is_some_and(|started| started.elapsed() >= BROWSER_REOPEN_STABILITY_WINDOW)
                        {
                            browser_reopen_attempts = 0;
                        }
                        browser_reopen_attempts = browser_reopen_attempts.saturating_add(1);
                        if browser_reopen_attempts > MAX_BROWSER_REOPEN_ATTEMPTS {
                            failed = true;
                            let message = browser_error
                                .take()
                                .map(|reason| format!(
                                    "{reason}; SFTP browser channel closed repeatedly on an otherwise live SSH connection"
                                ))
                                .unwrap_or_else(|| {
                                    "SFTP browser channel closed repeatedly on an otherwise live SSH connection".to_owned()
                                });
                            warn!(%session_id, error = %message, "SFTP browser channel reopen limit reached");
                            send_event(&event_tx, SshSessionEvent::Failed(message), session_id).await;
                            break;
                        }
                        let connection = connection.clone();
                        let path = browser_path.clone();
                        let reopen_attempt = browser_reopen_attempts;
                        let reason = browser_error.as_deref().unwrap_or("browser closed without a reported error");
                        info!(%session_id, %reopen_attempt, path = %path, %reason, "SFTP browser channel closed; reopening on existing SSH transport");
                        browser_reopen.spawn(async move {
                            tokio::time::sleep(BROWSER_REOPEN_DELAY * u32::from(reopen_attempt)).await;
                            connection
                                .open_browser_sftp_stream()
                                .await
                                .context("cannot reopen SFTP subsystem")
                        });
                    }
                }
            }
        }
    }

    browser_reopen.abort_all();
    while let Some(reopened) = browser_reopen.join_next().await {
        match reopened {
            Err(error) if !error.is_cancelled() => {
                warn!(%session_id, %error, "SFTP browser reopen task failed during shutdown");
            }
            Ok(Err(error)) => {
                debug!(%session_id, %error, "SFTP browser reopening ended during shutdown");
            }
            _ => {}
        }
    }
    if connection.is_closed() || preserve_sftp_transfers.load(Ordering::Acquire) {
        controls.suspend();
    } else {
        controls.apply(SftpTransferAction::Cancel, true, Vec::new());
    }
    shutdown_pending_sftp_discoveries(&mut discoveries, &mut discovery_by_transfer, session_id)
        .await;
    release_probes.abort_all();
    while release_probes.join_next().await.is_some() {}
    shutdown_pending_sftp_opens(&mut pending_openings, &mut pending_by_transfer, session_id).await;
    if let Err(error) = writes.shutdown().await {
        warn!(%session_id, %error, "SFTP write worker shutdown failed");
    }
    shutdown_sftp_transfers(transfers, session_id).await;
    if let Err(error) = browser.shutdown().await {
        warn!(session_id = %session_id, %error, "failed to shut down SFTP-only browser");
    }
    disconnect_sftp_connection(&connection, session_id).await;
    if !failed {
        send_event(&event_tx, SshSessionEvent::Disconnected, session_id).await;
    }
}

async fn discard_transfer_checkpoints(
    connection: &SshConnection,
    writes: &SftpWriteWorker,
    ids: Vec<Uuid>,
) {
    let Some(store) = connection.sftp_resume.clone() else {
        return;
    };
    if ids.is_empty() {
        return;
    }
    match tokio::task::spawn_blocking(move || {
        ids.into_iter()
            .filter_map(|id| match store.discard(id) {
                Ok(path) => path,
                Err(error) => {
                    warn!(transfer_id = %id, %error, "cannot discard SFTP checkpoint");
                    None
                }
            })
            .collect::<Vec<_>>()
    })
    .await
    {
        Ok(paths) => {
            for path in paths {
                if let Err(error) = writes.request(
                    Uuid::new_v4(),
                    SftpWriteOperation::Remove {
                        path,
                        directory: false,
                    },
                ) {
                    warn!(%error, "cannot queue cleanup of a partial SFTP upload");
                }
            }
        }
        Err(error) => warn!(%error, "SFTP checkpoint cleanup task failed"),
    }
}

fn initial_sftp_directory_ready(event: &SftpBrowserEvent) -> bool {
    matches!(
        event,
        SftpBrowserEvent::DirectoryPage {
            request_id: None,
            append: false,
            ..
        }
    )
}

async fn wait_for_transport_close(is_closed: impl Fn() -> bool) {
    let mut interval = interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        if is_closed() {
            return;
        }
    }
}

async fn open_initial_sftp_stream(
    connection: &SshConnection,
    command_rx: &mut mpsc::Receiver<SshCommand>,
    session_id: Uuid,
) -> Option<Result<BrowserChannelStream>> {
    let opening = connection.open_browser_sftp_stream();
    tokio::pin!(opening);
    loop {
        tokio::select! {
            result = &mut opening => return Some(result),
            command = command_rx.recv() => match command {
                Some(SshCommand::Disconnect) | None => {
                    debug!(%session_id, "SFTP subsystem opening cancelled by session close");
                    return None;
                }
                Some(_) => {
                    debug!(%session_id, "ignoring SFTP command while the initial subsystem is opening");
                }
            },
        }
    }
}

async fn disconnect_sftp_connection(connection: &SshConnection, session_id: Uuid) {
    match timeout(DISCONNECT_TIMEOUT, connection.disconnect()).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => warn!(%session_id, %error, "SFTP transport disconnect failed"),
        Err(_) => warn!(%session_id, "SFTP transport disconnect timed out"),
    }
}

fn spawn_pending_sftp_open(
    pending_openings: &mut JoinSet<Result<SftpChannelStream>>,
    pending_by_transfer: &mut HashMap<Uuid, PendingSftpOpen>,
    connection: &SshConnection,
    request: SftpDownloadRequest,
    control: TransferCancellation,
) {
    let transfer_id = request.transfer_id();
    let (cancellation, cancelled) = oneshot::channel();
    let connection = connection.clone();
    let task = pending_openings.spawn(async move {
        let started = Instant::now();
        let opening = async {
            let mut retries = 0_u32;
            loop {
                control.wait_until_running().await?;
                match connection.open_sftp_session().await {
                    Err(error) if crate::sftp::transfer_error_is_recoverable(&error) && retries < 2 => {
                        retries += 1;
                        warn!(%transfer_id, retries, error = %bounded_error_message(&error), "retrying SFTP download session initialization");
                        tokio::time::sleep(Duration::from_secs(u64::from(retries))).await;
                    }
                    result => break result,
                }
            }
        };
        let session = tokio::select! {
            result = opening => result,
            _ = cancelled => Err(anyhow::anyhow!("SFTP subsystem opening cancelled")),
            _ = control.cancelled() => Err(anyhow::anyhow!("SFTP subsystem opening cancelled")),
        }?;
        control.wait_until_running().await?;
        tracing::info!(target: "ax_ssh::ssh::worker::sftp", %transfer_id, reused = session.was_reused(), elapsed_ms = started.elapsed().as_millis(), "SFTP download session ready");
        Ok(session)
    });
    pending_by_transfer.insert(
        transfer_id,
        PendingSftpOpen {
            task_id: task.id(),
            cancellation: Some(cancellation),
            cancelled: false,
            request,
        },
    );
}

fn spawn_pending_sftp_discovery(
    discoveries: &mut JoinSet<Result<SftpDiscoverySummary>>,
    discovery_by_transfer: &mut HashMap<Uuid, PendingDiscovery>,
    connection: &SshConnection,
    root: SftpDownloadRoot,
    discovered_download_tx: mpsc::Sender<SftpDiscoveredDownload>,
    control: TransferCancellation,
) {
    let transfer_id = root.transfer_id();
    let (cancellation, cancelled) = oneshot::channel();
    let connection = connection.clone();
    let discovery_root = root.clone();
    let root_for_discovery = discovery_root.clone();
    let final_tx = discovered_download_tx.clone();
    discoveries.spawn(async move {
        let result = tokio::select! {
            result = discover_download_requests(
                || {
                    let connection = connection.clone();
                    async move { connection.open_sftp_session().await }
                },
                root_for_discovery,
                discovered_download_tx,
                control.clone(),
            ) => result,
            _ = control.cancelled() => Err(anyhow::anyhow!("SFTP recursive discovery cancelled")),
            _ = cancelled => Err(anyhow::anyhow!("SFTP recursive discovery cancelled")),
        };
        let recoverable = result
            .as_ref()
            .is_err_and(crate::sftp::transfer_error_is_recoverable);
        let outcome = result.as_ref().cloned().map_err(bounded_error_message);
        let _ = final_tx
            .send(SftpDiscoveredDownload::Finished {
                root_transfer_id: transfer_id,
                name: discovery_root.name().to_owned(),
                outcome,
                recoverable,
            })
            .await;
        result
    });
    discovery_by_transfer.insert(
        transfer_id,
        PendingDiscovery {
            cancellation: Some(cancellation),
            cancelled: false,
            root,
        },
    );
}

async fn report_discovery_failure(
    event_tx: &mpsc::Sender<SshSessionEvent>,
    session_id: Uuid,
    root: &SftpDownloadRoot,
    name: String,
    message: String,
    recoverable: bool,
) {
    if !send_sftp_transfer_event(
        event_tx,
        SftpTransferEvent::Queued {
            transfer_id: root.transfer_id(),
            root_transfer_id: None,
            remote_path: root.remote_path().to_owned(),
            local_path: Some(root.local_path()),
            upload: false,
            name: name.clone(),
            total_bytes: 0,
        },
        session_id,
    )
    .await
    {
        return;
    }
    let _ = send_sftp_transfer_event(
        event_tx,
        SftpTransferEvent::DiscoveryFailed {
            transfer_id: root.transfer_id(),
            name,
            message,
            recoverable,
        },
        session_id,
    )
    .await;
}

fn cancel_pending_discovery(
    discovery_by_transfer: &mut HashMap<Uuid, PendingDiscovery>,
    transfer_id: Uuid,
) -> bool {
    let Some(discovery) = discovery_by_transfer.get_mut(&transfer_id) else {
        return false;
    };
    if discovery.cancelled {
        return true;
    }
    discovery.cancelled = true;
    if let Some(cancellation) = discovery.cancellation.take() {
        let _ = cancellation.send(());
    }
    true
}

fn start_queued_sftp_transfers(
    queued_requests: &mut VecDeque<SftpDownloadRequest>,
    pending_openings: &mut JoinSet<Result<SftpChannelStream>>,
    pending_by_transfer: &mut HashMap<Uuid, PendingSftpOpen>,
    connection: &SshConnection,
    active_downloads: usize,
    limit: usize,
    controls: &TransferControls,
) {
    while !sftp_transfer_limit_reached(active_downloads, pending_by_transfer.len(), limit) {
        let Some(index) = queued_requests
            .iter()
            .position(|request| controls.runnable(request.transfer_id()))
        else {
            break;
        };
        let Some(request) = queued_requests.remove(index) else {
            break;
        };
        let control = controls.get(request.transfer_id());
        spawn_pending_sftp_open(
            pending_openings,
            pending_by_transfer,
            connection,
            request,
            control,
        );
    }
}

fn download_queued_event(
    request: &SftpDownloadRequest,
    root_transfer_id: Option<Uuid>,
) -> SftpTransferEvent {
    SftpTransferEvent::Queued {
        transfer_id: request.transfer_id(),
        root_transfer_id,
        remote_path: request.remote_path().to_owned(),
        local_path: request.local_path(),
        upload: false,
        name: request.name().to_owned(),
        total_bytes: request.total_bytes(),
    }
}

fn upload_queued_event(request: &SftpUploadRequest) -> SftpTransferEvent {
    SftpTransferEvent::Queued {
        transfer_id: request.transfer_id(),
        root_transfer_id: None,
        remote_path: request.remote_path().to_owned(),
        local_path: Some(request.local_path().to_owned()),
        upload: true,
        name: request.name().to_owned(),
        total_bytes: request.total_bytes(),
    }
}

fn start_queued_uploads(
    queued_uploads: &mut VecDeque<SftpUploadRequest>,
    active_upload_requests: &mut HashMap<Uuid, SftpUploadRequest>,
    transfers: &mut Vec<ActiveSftpTransfer>,
    pending_downloads: &HashMap<Uuid, PendingSftpOpen>,
    context: &SftpUploadStartContext<'_>,
    per_tab_limit: usize,
    controls: &TransferControls,
) {
    while !sftp_transfer_limit_reached(transfers.len(), pending_downloads.len(), per_tab_limit) {
        let Some(index) = queued_uploads
            .iter()
            .position(|request| controls.runnable(request.transfer_id()))
        else {
            break;
        };
        let Some(request) = queued_uploads.remove(index) else {
            break;
        };
        let transfer_id = request.transfer_id();
        let slot = match SftpUploadHandle::reserve_global_slot() {
            Ok(slot) => slot,
            Err(_) => {
                queued_uploads.push_front(request);
                break;
            }
        };
        let connection = context.connection.clone();
        active_upload_requests.insert(transfer_id, request.clone());
        transfers.push(ActiveSftpTransfer::Upload(SftpUploadHandle::spawn(
            &Handle::current(),
            move || {
                let connection = connection.clone();
                async move { connection.open_sftp_stream().await }
            },
            request,
            context.transfer_event_tx.clone(),
            slot,
            controls.get(transfer_id),
        )));
    }
}

async fn shutdown_pending_sftp_discoveries(
    discoveries: &mut JoinSet<Result<SftpDiscoverySummary>>,
    discovery_by_transfer: &mut HashMap<Uuid, PendingDiscovery>,
    session_id: Uuid,
) {
    for discovery in discovery_by_transfer.values_mut() {
        discovery.cancelled = true;
        if let Some(cancellation) = discovery.cancellation.take() {
            let _ = cancellation.send(());
        }
    }

    let drain = async {
        while let Some(result) = discoveries.join_next().await {
            if let Err(error) = result
                && !error.is_cancelled()
            {
                warn!(%session_id, %error, "SFTP recursive discovery task failed during shutdown");
            }
        }
    };
    if timeout(SFTP_OPEN_SHUTDOWN_TIMEOUT, drain).await.is_err() {
        warn!(%session_id, "SFTP recursive discovery shutdown timed out");
        discoveries.abort_all();
        while discoveries.join_next().await.is_some() {}
    }
    discovery_by_transfer.clear();
}

fn take_pending_sftp_open(
    pending_by_transfer: &mut HashMap<Uuid, PendingSftpOpen>,
    task_id: tokio::task::Id,
) -> Option<(Uuid, PendingSftpOpen)> {
    let transfer_id = pending_by_transfer
        .iter()
        .find_map(|(transfer_id, pending)| (pending.task_id == task_id).then_some(*transfer_id))?;
    pending_by_transfer
        .remove(&transfer_id)
        .map(|pending| (transfer_id, pending))
}

fn cancel_pending_sftp_open(
    pending_by_transfer: &mut HashMap<Uuid, PendingSftpOpen>,
    transfer_id: Uuid,
) -> PendingSftpCancellation {
    let Some(pending) = pending_by_transfer.get_mut(&transfer_id) else {
        return PendingSftpCancellation::Missing;
    };
    if pending.cancelled {
        return PendingSftpCancellation::AlreadyRequested;
    }
    pending.cancelled = true;
    if let Some(cancellation) = pending.cancellation.take() {
        let _ = cancellation.send(());
    }
    PendingSftpCancellation::Requested
}

fn sftp_transfer_limit_reached(
    active_downloads: usize,
    pending_openings: usize,
    limit: usize,
) -> bool {
    active_downloads.saturating_add(pending_openings) >= limit.max(1)
}

fn available_sftp_transfer_slots(
    transfers: &[ActiveSftpTransfer],
    pending_by_transfer: &HashMap<Uuid, PendingSftpOpen>,
    queued_requests: &VecDeque<SftpDownloadRequest>,
) -> usize {
    SFTP_TRANSFER_QUEUE_WINDOW.saturating_sub(
        transfers
            .len()
            .saturating_add(pending_by_transfer.len())
            .saturating_add(queued_requests.len()),
    )
}

async fn shutdown_pending_sftp_opens(
    pending_openings: &mut JoinSet<Result<SftpChannelStream>>,
    pending_by_transfer: &mut HashMap<Uuid, PendingSftpOpen>,
    session_id: Uuid,
) {
    for pending in pending_by_transfer.values_mut() {
        pending.cancelled = true;
        if let Some(cancellation) = pending.cancellation.take() {
            let _ = cancellation.send(());
        }
    }

    let drain = async {
        while let Some(result) = pending_openings.join_next().await {
            match result {
                Ok(Ok(_stream)) => {}
                Ok(Err(_)) => {}
                Err(error) if error.is_cancelled() => {}
                Err(error) => {
                    warn!(%session_id, %error, "SFTP subsystem opening task failed during shutdown");
                }
            }
        }
    };
    if timeout(SFTP_OPEN_SHUTDOWN_TIMEOUT, drain).await.is_err() {
        warn!(session_id = %session_id, "SFTP subsystem opening shutdown timed out");
        pending_openings.abort_all();
        while pending_openings.join_next().await.is_some() {}
    }
    pending_by_transfer.clear();
}

async fn reap_finished_sftp_transfers(
    transfers: &mut Vec<ActiveSftpTransfer>,
    transfer_event_tx: &mpsc::Sender<SftpTransferEvent>,
    session_id: Uuid,
) {
    let mut index = 0;
    while index < transfers.len() {
        if !transfers[index].is_finished() {
            index += 1;
            continue;
        }
        let transfer = transfers.swap_remove(index);
        let transfer_id = transfer.transfer_id();
        if let Err(error) = transfer.shutdown().await {
            warn!(%session_id, %transfer_id, %error, "SFTP transfer task stopped unexpectedly");
            if transfer_event_tx
                .send(SftpTransferEvent::Failed {
                    transfer_id,
                    message: bounded_error_message(&error),
                    recoverable: true,
                })
                .await
                .is_err()
            {
                warn!(%session_id, %transfer_id, "SFTP transfer event channel closed while reporting task failure");
            }
        }
    }
}

async fn shutdown_sftp_transfers(transfers: Vec<ActiveSftpTransfer>, session_id: Uuid) {
    let mut shutdowns = JoinSet::new();
    for transfer in transfers {
        shutdowns.spawn(async move {
            let transfer_id = transfer.transfer_id();
            let result = match transfer {
                ActiveSftpTransfer::Download(transfer) => transfer.shutdown().await,
                ActiveSftpTransfer::Upload(transfer) => transfer.shutdown().await,
            };
            (transfer_id, result)
        });
    }
    while let Some(result) = shutdowns.join_next().await {
        match result {
            Ok((_, Ok(()))) => {}
            Ok((transfer_id, Err(error))) => {
                warn!(%session_id, %transfer_id, %error, "failed to shut down SFTP transfer");
            }
            Err(error) if error.is_cancelled() => {}
            Err(error) => warn!(%session_id, %error, "SFTP transfer shutdown task failed"),
        }
    }
}

pub(super) async fn send_sftp_event(
    event_tx: &mpsc::Sender<SshSessionEvent>,
    event: SftpBrowserEvent,
    session_id: Uuid,
) -> bool {
    send_event(event_tx, SshSessionEvent::Sftp(event), session_id).await
}

pub(super) async fn send_sftp_transfer_event(
    event_tx: &mpsc::Sender<SshSessionEvent>,
    event: SftpTransferEvent,
    session_id: Uuid,
) -> bool {
    match &event {
        SftpTransferEvent::Failed {
            transfer_id,
            message,
            recoverable,
        }
        | SftpTransferEvent::DiscoveryFailed {
            transfer_id,
            message,
            recoverable,
            ..
        } => {
            warn!(%session_id, %transfer_id, %message, %recoverable, "SFTP transfer reported failure");
        }
        _ => {}
    }
    send_event(event_tx, SshSessionEvent::SftpTransfer(event), session_id).await
}

async fn send_control_state(
    event_tx: &mpsc::Sender<SshSessionEvent>,
    session_id: Uuid,
    transfer_id: Uuid,
    controls: &TransferControls,
) {
    let control = controls.get(transfer_id);
    let _ = send_sftp_transfer_event(
        event_tx,
        SftpTransferEvent::ControlState {
            transfer_id,
            paused: control.is_paused(),
            inherited: control.inherits_pause(),
        },
        session_id,
    )
    .await;
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn idle_sftp_transport_closure_wakes_the_worker() {
        let closed = Arc::new(AtomicBool::new(false));
        let observed = closed.clone();
        let watcher = tokio::spawn(wait_for_transport_close(move || {
            observed.load(Ordering::Acquire)
        }));
        tokio::task::yield_now().await;
        assert!(!watcher.is_finished());

        closed.store(true, Ordering::Release);
        tokio::time::advance(Duration::from_secs(1)).await;
        watcher
            .await
            .expect("closed transport watcher should finish");
    }

    #[test]
    fn sftp_reports_connected_only_after_initial_directory_page() {
        assert!(!initial_sftp_directory_ready(&SftpBrowserEvent::Opened {
            home: "/home/alice".to_owned(),
        }));
        let initial = SftpBrowserEvent::DirectoryPage {
            request_id: None,
            path: "/home/alice".to_owned(),
            entries: Vec::new(),
            append: false,
            has_more: false,
            truncated: false,
        };
        assert!(initial_sftp_directory_ready(&initial));
        let later = SftpBrowserEvent::DirectoryPage {
            request_id: Some(1),
            path: "/home/alice".to_owned(),
            entries: Vec::new(),
            append: false,
            has_more: false,
            truncated: false,
        };
        assert!(!initial_sftp_directory_ready(&later));
    }

    #[test]
    fn sftp_transfer_limit_counts_pending_subsystem_openings() {
        assert!(!sftp_transfer_limit_reached(0, 0, 2));
        assert!(!sftp_transfer_limit_reached(1, 0, 2));
        assert!(sftp_transfer_limit_reached(1, 1, 2));
        assert!(sftp_transfer_limit_reached(0, 2, 2));
    }

    #[tokio::test]
    async fn recursive_discoveries_reserve_global_transfer_slots() {
        let mut openings = JoinSet::<Result<SftpChannelStream>>::new();
        let task = openings.spawn(std::future::pending());
        let pending = HashMap::from([(
            Uuid::new_v4(),
            PendingSftpOpen {
                task_id: task.id(),
                cancellation: None,
                cancelled: false,
                request: SftpDownloadRequest::new(Uuid::new_v4(), "/srv/file.txt".to_owned())
                    .expect("test request should validate"),
            },
        )]);
        let queued = VecDeque::from([
            SftpDownloadRequest::new(Uuid::new_v4(), "/srv/one.txt".to_owned())
                .expect("test request should validate"),
            SftpDownloadRequest::new(Uuid::new_v4(), "/srv/two.txt".to_owned())
                .expect("test request should validate"),
        ]);

        assert_eq!(available_sftp_transfer_slots(&[], &pending, &queued), 509);
        openings.abort_all();
    }

    #[tokio::test]
    async fn pending_sftp_open_can_be_cancelled_before_a_transfer_starts() {
        let transfer_id = Uuid::new_v4();
        let cancelled = Arc::new(AtomicBool::new(false));
        let observed = cancelled.clone();
        let (cancellation, cancellation_rx) = oneshot::channel();
        let mut openings = JoinSet::<Result<SftpChannelStream>>::new();
        let task = openings.spawn(async move {
            let _ = cancellation_rx.await;
            observed.store(true, Ordering::Release);
            Err(anyhow::anyhow!("cancelled test opening"))
        });
        let mut pending = HashMap::from([(
            transfer_id,
            PendingSftpOpen {
                task_id: task.id(),
                cancellation: Some(cancellation),
                cancelled: false,
                request: SftpDownloadRequest::new(transfer_id, "/srv/file.txt".to_owned())
                    .expect("test request should validate"),
            },
        )]);

        assert_eq!(
            cancel_pending_sftp_open(&mut pending, transfer_id),
            PendingSftpCancellation::Requested
        );
        assert_eq!(
            cancel_pending_sftp_open(&mut pending, transfer_id),
            PendingSftpCancellation::AlreadyRequested
        );
        let completed = openings
            .join_next_with_id()
            .await
            .expect("cancelled opening should complete")
            .expect("cancelled opening task should join");
        let (_, pending_open) = take_pending_sftp_open(&mut pending, completed.0)
            .expect("completed opening should remain tracked until joined");

        assert!(pending_open.cancelled);
        assert!(completed.1.is_err());
        assert!(cancelled.load(Ordering::Acquire));
        assert!(pending.is_empty());
    }

    #[tokio::test]
    async fn sftp_tab_shutdown_cancels_and_joins_pending_openings() {
        let transfer_id = Uuid::new_v4();
        let cancelled = Arc::new(AtomicBool::new(false));
        let observed = cancelled.clone();
        let (cancellation, cancellation_rx) = oneshot::channel();
        let mut openings = JoinSet::<Result<SftpChannelStream>>::new();
        let task = openings.spawn(async move {
            let _ = cancellation_rx.await;
            observed.store(true, Ordering::Release);
            Err(anyhow::anyhow!("cancelled by tab shutdown"))
        });
        let mut pending = HashMap::from([(
            transfer_id,
            PendingSftpOpen {
                task_id: task.id(),
                cancellation: Some(cancellation),
                cancelled: false,
                request: SftpDownloadRequest::new(transfer_id, "/srv/file.txt".to_owned())
                    .expect("test request should validate"),
            },
        )]);

        shutdown_pending_sftp_opens(&mut openings, &mut pending, Uuid::new_v4()).await;

        assert!(openings.is_empty());
        assert!(pending.is_empty());
        assert!(cancelled.load(Ordering::Acquire));
    }
}
