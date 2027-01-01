//! Bounded command/event worker for one authenticated SSH transport.

#[cfg(test)]
mod behavior_tests;
mod latency;
mod media;
mod sftp;
mod shell;
mod tools;

pub use self::tools::{SshTool, SshToolResult};

use self::latency::LatencyMonitor;
use self::sftp::run_sftp_session;
use self::shell::{TerminalSessionTask, run_terminal_session, x11_mode_for};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use anyhow::{Context, Result};
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::{Duration, timeout};
use tracing::{Instrument, debug, info, warn};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::sftp::{
    SFTP_TRANSFER_QUEUE_WINDOW, SftpBrowserEvent, SftpConflictChoice, SftpDownloadRequest,
    SftpDownloadRoot, SftpTransferEvent, SftpUploadRequest, SftpWriteEvent, SftpWriteOperation,
    validate_remote_path,
};
use crate::terminal_input::try_queue_tokio_motion;
use axssh_config::config::{SessionProfile, X11Settings};
use axssh_core::TerminalOutputChunk;
use axssh_core::terminal_dimensions::{TerminalSize, validate_backend_size};
use axssh_core::terminal_input::{TERMINAL_INPUT_CHUNK_BYTES, TERMINAL_PASTE_MAX_BYTES};

use super::x11::X11Dispatcher;
use super::{SshConnection, SshError};

const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const WORKER_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(20);
const COMMAND_CAPACITY: usize = 16;
const EVENT_CAPACITY: usize = 32;
const SFTP_EVENT_CAPACITY: usize = 16;
const MAX_X11_RELAYS: usize = 8;
const SFTP_OPEN_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);
const X11_RELAY_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_INPUT_BYTES: usize = 16 * 1024;
const MAX_OUTPUT_BATCH_BYTES: usize = 16 * 1024;
const LATENCY_TARGET: &str = "ax_ssh::latency";
pub(super) const MAX_ERROR_CHARS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SshSessionMode {
    Terminal(crate::TerminalProgram),
    Sftp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SshSessionEvent {
    Authenticated,
    Connected,
    SystemRelease(Option<String>),
    LatencyMeasured {
        round_trip: Duration,
        measured_at: Instant,
    },
    LatencyTimedOut,
    LatencyExpired,
    LatencyUnavailable,
    Resized {
        columns: u32,
        rows: u32,
    },
    Output(TerminalOutputChunk),
    Sftp(SftpBrowserEvent),
    SftpTransfer(SftpTransferEvent),
    SftpRecovery(Vec<crate::sftp::SftpRecovery>),
    SftpWrite(SftpWriteEvent),
    X11ForwardingEnabled,
    X11ForwardingUnavailable(String),
    AgentForwardingUnavailable,
    MicrophoneUnavailable(String),
    ShellExited,
    Disconnected,
    AuthenticationFailed,
    PrivateKeyFailed(String),
    HostKeyRejected {
        expected: Option<String>,
        actual: String,
        public_key: Option<String>,
    },
    HostKeyRevoked {
        actual: String,
        public_key: Option<String>,
    },
    Failed(String),
}

/// Owned connection options, independent of UI components and live devices.
#[derive(Clone)]
pub struct SshTerminalSettings {
    pub program: crate::TerminalProgram,
    pub x11: X11Settings,
    pub audio_format: axssh_media::audio::AudioFormat,
    /// Persist the explicitly confirmed fingerprint's key after the initial handshake.
    pub save_confirmed_host_key: bool,
}

impl Default for SshTerminalSettings {
    fn default() -> Self {
        Self {
            program: crate::TerminalProgram::KittyGraphics,
            x11: X11Settings {
                launch_on_connect: false,
                ..X11Settings::default()
            },
            audio_format: axssh_config::config::AudioSettings::default().format(),
            save_confirmed_host_key: false,
        }
    }
}

pub(crate) enum SshCommand {
    Tool {
        tool: SshTool,
        reply: oneshot::Sender<Result<SshToolResult>>,
    },
    ClipboardImage {
        png: Vec<u8>,
        reply: oneshot::Sender<Result<String>>,
    },
    Microphone {
        format: axssh_media::audio::AudioFormat,
        pcm: mpsc::Receiver<Vec<u8>>,
        stop: watch::Receiver<bool>,
        ready: oneshot::Sender<Result<String>>,
        finished: oneshot::Sender<Result<()>>,
    },
    ReadSystemRelease,
    Send {
        input_sequence: u64,
        queued_at: Instant,
        data: Vec<u8>,
    },
    ListSftp {
        request_id: u64,
        path: String,
    },
    LoadMoreSftp {
        request_id: u64,
    },
    OpenSftpFile {
        root: SftpDownloadRoot,
    },
    OpenSftpFileAtLocalPath {
        request: SftpDownloadRequest,
        resume: bool,
    },
    OpenSftpUpload {
        request: SftpUploadRequest,
        queue_slot: OwnedSemaphorePermit,
        accepted: oneshot::Sender<Result<(), String>>,
    },
    ResolveSftpConflict {
        transfer_id: Uuid,
        choice: SftpConflictChoice,
        apply_to_batch: bool,
    },
    CancelSftpTransfer {
        transfer_id: Uuid,
    },
    ControlSftpTransfers {
        action: crate::sftp::SftpTransferAction,
        all: bool,
        transfer_ids: Vec<Uuid>,
    },
    PauseSftpTransfer {
        transfer_id: Uuid,
    },
    ResumeSftpTransfer {
        transfer_id: Uuid,
    },
    SftpWrite {
        operation_id: Uuid,
        operation: SftpWriteOperation,
    },
    Disconnect,
}

struct SshSessionLaunch {
    session_id: Uuid,
    profile: SessionProfile,
    secret: Zeroizing<String>,
    initial_size: TerminalSize,
    mode: SshSessionMode,
    x11_settings: X11Settings,
    audio_format: axssh_media::audio::AudioFormat,
    sftp_policy: axssh_config::config::SftpTransferPolicy,
    sftp_recovery_directory: Option<std::path::PathBuf>,
    save_confirmed_host_key: bool,
}

struct SshSessionTask {
    session_id: Uuid,
    profile: SessionProfile,
    secret: Zeroizing<String>,
    mode: SshSessionMode,
    x11_settings: X11Settings,
    audio_format: axssh_media::audio::AudioFormat,
    sftp_policy: axssh_config::config::SftpTransferPolicy,
    sftp_recovery_directory: Option<std::path::PathBuf>,
    save_confirmed_host_key: bool,
    preserve_sftp_transfers: Arc<AtomicBool>,
    command_rx: mpsc::Receiver<SshCommand>,
    resize_rx: watch::Receiver<TerminalSize>,
    latency_foreground_rx: watch::Receiver<bool>,
    event_tx: mpsc::Sender<SshSessionEvent>,
}

/// UI-adjacent controller for one worker-owned SSH connection.
pub struct SshSessionHandle {
    session_id: Uuid,
    command_tx: mpsc::Sender<SshCommand>,
    resize_tx: watch::Sender<TerminalSize>,
    latency_foreground_tx: watch::Sender<bool>,
    next_input_sequence: AtomicU64,
    upload_queue_slots: Arc<Semaphore>,
    preserve_sftp_transfers: Arc<AtomicBool>,
    task: JoinHandle<()>,
}

#[derive(Clone)]
pub struct SftpUploadSubmitter {
    command_tx: mpsc::Sender<SshCommand>,
    queue_slots: Arc<Semaphore>,
}

#[derive(Clone)]
pub struct SftpDownloadSubmitter {
    command_tx: mpsc::Sender<SshCommand>,
    batch_id: Option<Uuid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SftpSubmissionError {
    Disconnected,
}

impl std::fmt::Display for SftpSubmissionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disconnected => formatter.write_str("SFTP worker is disconnected"),
        }
    }
}

impl std::error::Error for SftpSubmissionError {}

impl SftpDownloadSubmitter {
    /// Group normal downloads into one decision scope. `None` preserves the
    /// no-overwrite contract used by explicit native file promises on replay.
    pub fn for_batch(mut self, batch_id: Option<Uuid>) -> Self {
        self.batch_id = batch_id;
        self
    }

    pub async fn submit(
        &self,
        transfer_id: Uuid,
        remote_path: String,
        local_directory: std::path::PathBuf,
        filter_patterns: Vec<String>,
        expected_directory: bool,
    ) -> Result<()> {
        let root = SftpDownloadRoot::new(
            transfer_id,
            remote_path,
            local_directory,
            filter_patterns,
            expected_directory,
        )?
        .with_optional_conflict_batch(self.batch_id);
        self.command_tx
            .send(SshCommand::OpenSftpFile { root })
            .await
            .map_err(|_| SftpSubmissionError::Disconnected.into())
    }

    pub async fn submit_with_excluded(
        &self,
        transfer_id: Uuid,
        remote_path: String,
        local_directory: std::path::PathBuf,
        filter_patterns: Vec<String>,
        expected_directory: bool,
        excluded_remote_paths: std::collections::HashSet<String>,
    ) -> Result<()> {
        let root = SftpDownloadRoot::new_with_existing_directories(
            transfer_id,
            remote_path,
            local_directory,
            filter_patterns,
            expected_directory,
            excluded_remote_paths,
        )?
        .with_optional_conflict_batch(self.batch_id);
        self.command_tx
            .send(SshCommand::OpenSftpFile { root })
            .await
            .map_err(|_| SftpSubmissionError::Disconnected.into())
    }

    pub async fn submit_file(
        &self,
        transfer_id: Uuid,
        remote_path: String,
        local_path: std::path::PathBuf,
        total_bytes: u64,
    ) -> Result<()> {
        let request = SftpDownloadRequest::for_explicit_local_path(
            transfer_id,
            remote_path,
            local_path,
            total_bytes,
        )?;
        self.command_tx
            .send(SshCommand::OpenSftpFileAtLocalPath {
                request,
                resume: false,
            })
            .await
            .map_err(|_| SftpSubmissionError::Disconnected.into())
    }
}

impl SftpUploadSubmitter {
    pub async fn submit(
        &self,
        batch_id: Uuid,
        files: Vec<(Uuid, String, std::path::PathBuf, u64, Vec<String>)>,
    ) -> Result<()> {
        for (id, path, local, size, directories) in files {
            let queue_slot = self
                .queue_slots
                .clone()
                .acquire_owned()
                .await
                .map_err(|error| anyhow::anyhow!("SFTP upload queue is closed: {error}"))?;
            let request =
                SftpUploadRequest::from_local_file(id, batch_id, path, local, size, directories)?;
            let (accepted, accepted_rx) = oneshot::channel();
            self.command_tx
                .send(SshCommand::OpenSftpUpload {
                    request,
                    queue_slot,
                    accepted,
                })
                .await
                .map_err(|_| SftpSubmissionError::Disconnected)?;
            accepted_rx
                .await
                .map_err(|_| SftpSubmissionError::Disconnected)?
                .map_err(anyhow::Error::msg)?;
        }
        Ok(())
    }
}

impl SshSessionHandle {
    pub fn request_tool(&self, tool: SshTool) -> Result<oneshot::Receiver<Result<SshToolResult>>> {
        let (reply, receiver) = oneshot::channel();
        self.command_tx
            .try_send(SshCommand::Tool { tool, reply })
            .map_err(|_| anyhow::anyhow!("SSH session is busy or disconnected"))?;
        Ok(receiver)
    }

    pub fn sftp_download_submitter(&self) -> SftpDownloadSubmitter {
        SftpDownloadSubmitter {
            command_tx: self.command_tx.clone(),
            batch_id: Some(Uuid::new_v4()),
        }
    }

    pub fn sftp_upload_submitter(&self) -> SftpUploadSubmitter {
        SftpUploadSubmitter {
            command_tx: self.command_tx.clone(),
            queue_slots: self.upload_queue_slots.clone(),
        }
    }

    #[cfg(test)]
    pub async fn request_open_sftp_upload_batch(
        &self,
        batch_id: Uuid,
        files: Vec<(Uuid, String, std::path::PathBuf, u64, Vec<String>)>,
    ) -> Result<()> {
        self.sftp_upload_submitter().submit(batch_id, files).await
    }
    /// Upload a private session attachment using the current trusted connection.
    pub fn request_clipboard_image(
        &self,
        png: Vec<u8>,
    ) -> Result<oneshot::Receiver<Result<String>>> {
        anyhow::ensure!(
            png.len() <= axssh_media::media::MAX_IMAGE_BYTES
                && png.starts_with(b"\x89PNG\r\n\x1a\n"),
            "invalid or oversized PNG attachment"
        );
        let (reply, result) = oneshot::channel();
        self.command_tx
            .try_send(SshCommand::ClipboardImage { png, reply })
            .map_err(|_| anyhow::anyhow!("attachment queue is busy or disconnected"))?;
        Ok(result)
    }

    /// A bounded PCM receiver and cancellation token, never a device/transport handle.
    pub fn request_microphone(
        &self,
        format: axssh_media::audio::AudioFormat,
        pcm: mpsc::Receiver<Vec<u8>>,
        stop: watch::Receiver<bool>,
    ) -> Result<super::MicrophoneRequest> {
        format.validate()?;
        let (ready, ready_rx) = oneshot::channel();
        let (finished, finished_rx) = oneshot::channel();
        self.command_tx
            .try_send(SshCommand::Microphone {
                format,
                pcm,
                stop,
                ready,
                finished,
            })
            .map_err(|_| anyhow::anyhow!("microphone queue is busy or disconnected"))?;
        Ok(super::MicrophoneRequest {
            ready: ready_rx,
            finished: finished_rx,
        })
    }
    pub fn spawn(
        runtime: &Handle,
        session_id: Uuid,
        profile: SessionProfile,
        secret: Zeroizing<String>,
        columns: u32,
        rows: u32,
    ) -> (Self, mpsc::Receiver<SshSessionEvent>) {
        let x11_settings = X11Settings {
            launch_on_connect: false,
            ..X11Settings::default()
        };
        Self::spawn_with_x11_settings(
            runtime,
            session_id,
            profile,
            secret,
            columns,
            rows,
            x11_settings,
        )
    }

    pub fn spawn_with_x11_settings(
        runtime: &Handle,
        session_id: Uuid,
        profile: SessionProfile,
        secret: Zeroizing<String>,
        columns: u32,
        rows: u32,
        x11_settings: X11Settings,
    ) -> (Self, mpsc::Receiver<SshSessionEvent>) {
        Self::spawn_with_terminal_settings(
            runtime,
            session_id,
            profile,
            secret,
            columns,
            rows,
            SshTerminalSettings {
                x11: x11_settings,
                ..SshTerminalSettings::default()
            },
        )
    }

    pub fn spawn_with_terminal_settings(
        runtime: &Handle,
        session_id: Uuid,
        profile: SessionProfile,
        secret: Zeroizing<String>,
        columns: u32,
        rows: u32,
        settings: SshTerminalSettings,
    ) -> (Self, mpsc::Receiver<SshSessionEvent>) {
        Self::spawn_with_mode(
            runtime,
            SshSessionLaunch {
                session_id,
                profile,
                secret,
                initial_size: TerminalSize::backend(columns, rows),
                mode: SshSessionMode::Terminal(settings.program),
                x11_settings: settings.x11,
                audio_format: settings.audio_format,
                sftp_policy: axssh_config::config::SftpTransferSettings::default().policy(None),
                sftp_recovery_directory: None,
                save_confirmed_host_key: settings.save_confirmed_host_key,
            },
        )
    }

    pub fn spawn_sftp(
        runtime: &Handle,
        session_id: Uuid,
        profile: SessionProfile,
        secret: Zeroizing<String>,
        sftp_policy: axssh_config::config::SftpTransferPolicy,
    ) -> (Self, mpsc::Receiver<SshSessionEvent>) {
        Self::spawn_sftp_with_recovery(runtime, session_id, profile, secret, sftp_policy, None)
    }

    pub fn spawn_sftp_with_recovery(
        runtime: &Handle,
        session_id: Uuid,
        profile: SessionProfile,
        secret: Zeroizing<String>,
        sftp_policy: axssh_config::config::SftpTransferPolicy,
        sftp_recovery_directory: Option<std::path::PathBuf>,
    ) -> (Self, mpsc::Receiver<SshSessionEvent>) {
        Self::spawn_sftp_with_host_key_save(
            runtime,
            session_id,
            profile,
            secret,
            sftp_policy,
            sftp_recovery_directory,
            false,
        )
    }

    /// Persist the explicitly confirmed fingerprint's key after the initial handshake if requested.
    pub fn spawn_sftp_with_host_key_save(
        runtime: &Handle,
        session_id: Uuid,
        profile: SessionProfile,
        secret: Zeroizing<String>,
        sftp_policy: axssh_config::config::SftpTransferPolicy,
        sftp_recovery_directory: Option<std::path::PathBuf>,
        save_confirmed_host_key: bool,
    ) -> (Self, mpsc::Receiver<SshSessionEvent>) {
        Self::spawn_with_mode(
            runtime,
            SshSessionLaunch {
                session_id,
                profile,
                secret,
                initial_size: TerminalSize::backend(1, 1),
                mode: SshSessionMode::Sftp,
                x11_settings: X11Settings::default(),
                audio_format: SshTerminalSettings::default().audio_format,
                sftp_policy,
                sftp_recovery_directory,
                save_confirmed_host_key,
            },
        )
    }

    fn spawn_with_mode(
        runtime: &Handle,
        launch: SshSessionLaunch,
    ) -> (Self, mpsc::Receiver<SshSessionEvent>) {
        let SshSessionLaunch {
            session_id,
            profile,
            secret,
            initial_size,
            mode,
            x11_settings,
            audio_format,
            sftp_policy,
            sftp_recovery_directory,
            save_confirmed_host_key,
        } = launch;
        let (command_tx, command_rx) = mpsc::channel(COMMAND_CAPACITY);
        let (resize_tx, resize_rx) = watch::channel(initial_size);
        let (latency_foreground_tx, latency_foreground_rx) = watch::channel(false);
        let (event_tx, event_rx) = mpsc::channel(EVENT_CAPACITY);
        let upload_queue_slots = Arc::new(Semaphore::new(SFTP_TRANSFER_QUEUE_WINDOW));
        let preserve_sftp_transfers = Arc::new(AtomicBool::new(false));
        let worker_span = tracing::info_span!(
            "ssh_worker",
            worker_session_id = %session_id,
            profile_id = %profile.id,
            mode = ?mode,
            process_id = std::process::id(),
            worker_task_id = tracing::field::Empty,
        );
        let task = runtime.spawn(
            run_session(SshSessionTask {
                session_id,
                profile,
                secret,
                mode,
                x11_settings,
                audio_format,
                sftp_policy,
                sftp_recovery_directory,
                save_confirmed_host_key,
                preserve_sftp_transfers: preserve_sftp_transfers.clone(),
                command_rx,
                resize_rx,
                latency_foreground_rx,
                event_tx,
            })
            .instrument(worker_span),
        );
        (
            Self {
                session_id,
                command_tx,
                resize_tx,
                latency_foreground_tx,
                next_input_sequence: AtomicU64::new(1),
                upload_queue_slots,
                preserve_sftp_transfers,
                task,
            },
            event_rx,
        )
    }

    /// Keep verified work when the application is closing.
    pub fn preserve_sftp_transfers_on_shutdown(&self) {
        self.preserve_sftp_transfers.store(true, Ordering::Release);
    }

    /// Change sampling cadence without queuing commands or cancelling a probe.
    pub fn set_latency_foreground(&self, foreground: bool) {
        self.latency_foreground_tx.send_if_modified(|current| {
            if *current == foreground {
                false
            } else {
                *current = foreground;
                true
            }
        });
    }

    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    pub fn request_disconnect(&self) -> Result<()> {
        info!(session_id = %self.session_id, "SSH controller requested disconnect");
        self.command_tx
            .try_send(SshCommand::Disconnect)
            .map_err(|error| anyhow::anyhow!("cannot request SSH disconnect: {error}"))
    }

    /// Queue the best-effort system label probe, at most once per worker.
    pub fn request_system_release(&self) -> Result<()> {
        self.command_tx
            .try_send(SshCommand::ReadSystemRelease)
            .map_err(|error| anyhow::anyhow!("cannot queue remote system release probe: {error}"))
    }

    pub fn request_send(&self, data: Vec<u8>) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        if data.len() > MAX_INPUT_BYTES {
            anyhow::bail!("terminal input cannot exceed {MAX_INPUT_BYTES} bytes");
        }
        let input_sequence = self.next_input_sequence.fetch_add(1, Ordering::Relaxed);
        let command = SshCommand::Send {
            input_sequence,
            queued_at: Instant::now(),
            data,
        };
        match self.command_tx.try_send(command) {
            Ok(()) => {
                tracing::debug!(
                    target: LATENCY_TARGET,
                    event = "ssh-input",
                    stage = "worker-queued",
                    session_id = %self.session_id,
                    input_sequence,
                    "SSH terminal input queued"
                );
                Ok(())
            }
            Err(error) => {
                tracing::debug!(
                    target: LATENCY_TARGET,
                    event = "ssh-input",
                    stage = "worker-queue-rejected",
                    session_id = %self.session_id,
                    input_sequence,
                    "SSH terminal input queue rejected the command"
                );
                Err(anyhow::anyhow!("cannot queue terminal input: {error}"))
            }
        }
    }

    pub fn request_send_paste(&self, data: Vec<u8>) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        if data.len() > TERMINAL_PASTE_MAX_BYTES {
            anyhow::bail!("terminal paste cannot exceed {TERMINAL_PASTE_MAX_BYTES} bytes");
        }
        let input_sequence = self.next_input_sequence.fetch_add(1, Ordering::Relaxed);
        let command = SshCommand::Send {
            input_sequence,
            queued_at: Instant::now(),
            data,
        };
        self.command_tx
            .try_send(command)
            .map_err(|error| anyhow::anyhow!("cannot queue SSH terminal paste: {error}"))
    }

    /// Returns `false` when a pointer-motion frame is dropped under normal backpressure.
    pub fn request_send_motion(&self, data: Vec<u8>) -> Result<bool> {
        if data.is_empty() {
            return Ok(true);
        }
        if data.len() > MAX_INPUT_BYTES {
            anyhow::bail!("terminal input cannot exceed {MAX_INPUT_BYTES} bytes");
        }
        let input_sequence = self.next_input_sequence.fetch_add(1, Ordering::Relaxed);
        let queued = try_queue_tokio_motion(
            &self.command_tx,
            SshCommand::Send {
                input_sequence,
                queued_at: Instant::now(),
                data,
            },
            "cannot queue SSH mouse motion after worker stopped",
        )?;
        tracing::debug!(
            target: LATENCY_TARGET,
            event = "ssh-input",
            stage = if queued { "worker-queued" } else { "worker-queue-dropped" },
            session_id = %self.session_id,
            input_sequence,
            "SSH terminal mouse motion queue result"
        );
        Ok(queued)
    }

    pub fn request_resize(&self, columns: u32, rows: u32) -> Result<()> {
        self.request_resize_with_pixels(columns, rows, 0, 0)
    }

    pub fn request_resize_with_pixels(
        &self,
        columns: u32,
        rows: u32,
        pixel_width: u32,
        pixel_height: u32,
    ) -> Result<()> {
        validate_terminal_size(columns, rows)?;
        if self.task.is_finished() || self.resize_tx.receiver_count() == 0 {
            anyhow::bail!("cannot update terminal size after SSH worker stopped");
        }
        let size = TerminalSize::backend_with_pixels(columns, rows, pixel_width, pixel_height);
        self.resize_tx.send_if_modified(|current| {
            if *current == size {
                false
            } else {
                *current = size;
                true
            }
        });
        Ok(())
    }

    pub fn request_list_sftp(&self, request_id: u64, path: String) -> Result<()> {
        validate_remote_path(&path)?;
        self.command_tx
            .try_send(SshCommand::ListSftp { request_id, path })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP directory request: {error}"))
    }

    pub fn request_load_more_sftp(&self, request_id: u64) -> Result<()> {
        self.command_tx
            .try_send(SshCommand::LoadMoreSftp { request_id })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP page request: {error}"))
    }

    pub fn request_open_sftp_file(
        &self,
        transfer_id: Uuid,
        path: String,
        local_directory: std::path::PathBuf,
        filter_patterns: Vec<String>,
        expected_directory: bool,
    ) -> Result<()> {
        let root = SftpDownloadRoot::new(
            transfer_id,
            path,
            local_directory,
            filter_patterns,
            expected_directory,
        )?;
        self.command_tx
            .try_send(SshCommand::OpenSftpFile { root })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP download request: {error}"))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn request_open_sftp_file_in_batch(
        &self,
        transfer_id: Uuid,
        batch_id: Uuid,
        path: String,
        local_directory: std::path::PathBuf,
        filter_patterns: Vec<String>,
        expected_directory: bool,
    ) -> Result<()> {
        let root = SftpDownloadRoot::new(
            transfer_id,
            path,
            local_directory,
            filter_patterns,
            expected_directory,
        )?
        .with_conflict_batch(batch_id);
        self.command_tx
            .try_send(SshCommand::OpenSftpFile { root })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP download request: {error}"))
    }

    pub fn request_open_sftp_file_at_local_path(
        &self,
        transfer_id: Uuid,
        path: String,
        local_path: std::path::PathBuf,
        total_bytes: u64,
    ) -> Result<()> {
        self.queue_exact_sftp_download(transfer_id, path, local_path, total_bytes, false)
    }

    /// Requeue a checkpoint using the original transfer ID and exact local destination.
    pub fn request_resume_sftp_download(
        &self,
        transfer_id: Uuid,
        path: String,
        local_path: std::path::PathBuf,
        total_bytes: u64,
    ) -> Result<()> {
        self.queue_exact_sftp_download(transfer_id, path, local_path, total_bytes, true)
    }

    fn queue_exact_sftp_download(
        &self,
        transfer_id: Uuid,
        path: String,
        local_path: std::path::PathBuf,
        total_bytes: u64,
        resume: bool,
    ) -> Result<()> {
        let request = SftpDownloadRequest::for_explicit_local_path(
            transfer_id,
            path,
            local_path,
            total_bytes,
        )?;
        self.command_tx
            .try_send(SshCommand::OpenSftpFileAtLocalPath { request, resume })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP download request: {error}"))
    }

    pub fn request_cancel_sftp_transfer(&self, transfer_id: Uuid) -> Result<()> {
        self.command_tx
            .try_send(SshCommand::CancelSftpTransfer { transfer_id })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP transfer cancellation: {error}"))
    }

    /// Queue a bounded SFTP download destined for the terminal-link cache.
    pub fn request_terminal_link_download(
        &self,
        transfer_id: Uuid,
        path: String,
        settings: axssh_config::config::SftpLinkOpenSettings,
    ) -> Result<()> {
        let request = SftpDownloadRequest::for_link_open(transfer_id, path, settings)?;
        self.command_tx
            .try_send(SshCommand::OpenSftpFileAtLocalPath {
                request,
                resume: false,
            })
            .map_err(|error| anyhow::anyhow!("cannot queue terminal link download: {error}"))
    }

    /// Submit a batch atomically to this SFTP worker's bounded command queue.
    pub fn request_sftp_transfer_action(
        &self,
        action: crate::sftp::SftpTransferAction,
        all: bool,
        transfer_ids: Vec<Uuid>,
    ) -> Result<()> {
        if transfer_ids.len() > SFTP_TRANSFER_QUEUE_WINDOW * 4 {
            anyhow::bail!("too many SFTP transfer controls in one request");
        }
        self.command_tx
            .try_send(SshCommand::ControlSftpTransfers {
                action,
                all,
                transfer_ids,
            })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP transfer controls: {error}"))
    }

    pub fn request_resolve_sftp_conflict(
        &self,
        transfer_id: Uuid,
        choice: SftpConflictChoice,
        apply_to_batch: bool,
    ) -> Result<()> {
        self.command_tx
            .try_send(SshCommand::ResolveSftpConflict {
                transfer_id,
                choice,
                apply_to_batch,
            })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP conflict decision: {error}"))
    }

    pub fn request_pause_sftp_transfer(&self, transfer_id: Uuid) -> Result<()> {
        self.command_tx
            .try_send(SshCommand::PauseSftpTransfer { transfer_id })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP transfer pause: {error}"))
    }

    pub fn request_resume_sftp_transfer(&self, transfer_id: Uuid) -> Result<()> {
        self.command_tx
            .try_send(SshCommand::ResumeSftpTransfer { transfer_id })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP transfer resume: {error}"))
    }

    pub fn request_sftp_write(
        &self,
        operation_id: Uuid,
        operation: SftpWriteOperation,
    ) -> Result<()> {
        self.command_tx
            .try_send(SshCommand::SftpWrite {
                operation_id,
                operation,
            })
            .map_err(|error| anyhow::anyhow!("cannot queue SFTP write request: {error}"))
    }

    pub async fn shutdown(mut self) -> Result<()> {
        if !self.task.is_finished()
            && let Err(error) = queue_disconnect(&self.command_tx)
        {
            debug!(
                ?error,
                "SSH worker disconnect command was not queued during shutdown"
            );
        }

        match timeout(WORKER_SHUTDOWN_TIMEOUT, &mut self.task).await {
            Ok(joined) => joined.context("SSH worker task failed during shutdown"),
            Err(_) => {
                self.task.abort();
                match self.task.await {
                    Err(error) if error.is_cancelled() => {
                        warn!("SSH worker exceeded shutdown timeout and was aborted");
                        Ok(())
                    }
                    Err(error) => Err(error).context("failed to abort SSH worker task"),
                    Ok(()) => Ok(()),
                }
            }
        }
    }
}

#[derive(Debug)]
enum DisconnectQueueError {
    Full,
    Closed,
}

fn queue_disconnect(
    command_tx: &mpsc::Sender<SshCommand>,
) -> std::result::Result<(), DisconnectQueueError> {
    command_tx
        .try_send(SshCommand::Disconnect)
        .map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => DisconnectQueueError::Full,
            mpsc::error::TrySendError::Closed(_) => DisconnectQueueError::Closed,
        })
}

fn validate_terminal_size(columns: u32, rows: u32) -> Result<()> {
    validate_backend_size(columns, rows)
}

async fn run_session(task: SshSessionTask) {
    tracing::Span::current().record("worker_task_id", tracing::field::display(tokio::task::id()));
    let SshSessionTask {
        session_id,
        profile,
        secret,
        mode,
        x11_settings,
        audio_format,
        sftp_policy,
        sftp_recovery_directory,
        save_confirmed_host_key,
        preserve_sftp_transfers,
        mut command_rx,
        resize_rx,
        latency_foreground_rx,
        event_tx,
    } = task;
    let x11_mode = x11_mode_for(mode, &profile);
    let initial_sftp_path = initial_sftp_path(&profile);
    let (x11_dispatcher, x11_requests) = if x11_mode.is_some() {
        let (dispatcher, requests) = X11Dispatcher::channel();
        (Some(dispatcher), Some(requests))
    } else {
        (None, None)
    };
    let (agent_dispatcher, agent_requests) =
        if mode != SshSessionMode::Sftp && profile.ssh().is_some_and(|ssh| ssh.forward_agent) {
            let (dispatcher, receiver) = super::agent_forwarding::Dispatcher::channel();
            (dispatcher, Some(receiver))
        } else {
            (Default::default(), None)
        };
    let remote_forwarding = super::forwarding::RemoteDispatcher::default();
    let dispatchers = super::ForwardingDispatchers {
        x11: x11_dispatcher.clone(),
        agent: agent_dispatcher.clone(),
        remote: remote_forwarding.clone(),
    };
    let connect = async move {
        let known_hosts_to_update = save_confirmed_host_key
            .then(super::known_hosts::default_path)
            .transpose()
            .context("Unable to locate the OpenSSH known_hosts file")?;
        let connection = SshConnection::connect_with_dispatchers(
            &profile,
            secret,
            dispatchers,
            known_hosts_to_update,
        )
        .await?;
        Ok::<_, anyhow::Error>(connection)
    };
    tokio::pin!(connect);
    let connection_result = loop {
        tokio::select! {
            result = &mut connect => break Some(result),
            command = command_rx.recv() => {
                match command {
                    Some(SshCommand::Disconnect) => {
                        info!(session_id = %session_id, "SSH connection attempt cancelled");
                        break None;
                    }
                    Some(SshCommand::Tool { .. })
                    | Some(SshCommand::ClipboardImage { .. })
                    | Some(SshCommand::Microphone { .. })
                    | Some(SshCommand::Send { .. })
                    | Some(SshCommand::ReadSystemRelease)
                    | Some(SshCommand::ListSftp { .. })
                    | Some(SshCommand::LoadMoreSftp { .. })
                    | Some(SshCommand::OpenSftpFile { .. })
                    | Some(SshCommand::OpenSftpFileAtLocalPath { .. })
                    | Some(SshCommand::OpenSftpUpload { .. })
                    | Some(SshCommand::ResolveSftpConflict { .. })
                    | Some(SshCommand::CancelSftpTransfer { .. })
                    | Some(SshCommand::PauseSftpTransfer { .. })
                    | Some(SshCommand::ResumeSftpTransfer { .. })
                    | Some(SshCommand::ControlSftpTransfers { .. })
                    | Some(SshCommand::SftpWrite { .. }) => {
                        debug!(session_id = %session_id, "session command ignored before SSH authentication");
                    }
                    None => {
                        info!(session_id = %session_id, "SSH controller dropped during connection attempt");
                        break None;
                    }
                }
            }
        }
    };
    let Some(connection_result) = connection_result else {
        send_event(&event_tx, SshSessionEvent::Disconnected, session_id).await;
        return;
    };
    let mut connection = match connection_result {
        Ok(connection) => connection,
        Err(error) => {
            if let Some(SshError::HostKeyRevoked { actual, public_key }) =
                error.downcast_ref::<SshError>()
            {
                send_event(
                    &event_tx,
                    SshSessionEvent::HostKeyRevoked {
                        actual: actual.clone(),
                        public_key: public_key.clone(),
                    },
                    session_id,
                )
                .await;
            } else if let Some(SshError::HostKeyRejected {
                expected,
                actual,
                public_key,
            }) = error.downcast_ref::<SshError>()
            {
                send_event(
                    &event_tx,
                    SshSessionEvent::HostKeyRejected {
                        expected: expected.clone(),
                        actual: actual.clone(),
                        public_key: public_key.clone(),
                    },
                    session_id,
                )
                .await;
            } else if matches!(
                error.downcast_ref::<SshError>(),
                Some(SshError::AuthenticationFailed)
            ) {
                warn!(session_id = %session_id, "SSH worker authentication failed");
                send_event(&event_tx, SshSessionEvent::AuthenticationFailed, session_id).await;
            } else if let Some(SshError::PrivateKeyLoad(message)) = error.downcast_ref::<SshError>()
            {
                warn!(session_id = %session_id, "SSH worker could not load private key");
                send_event(
                    &event_tx,
                    SshSessionEvent::PrivateKeyFailed(bounded_text(message)),
                    session_id,
                )
                .await;
            } else {
                warn!(session_id = %session_id, %error, "SSH worker failed to connect");
                send_event(
                    &event_tx,
                    SshSessionEvent::Failed(bounded_error_message(&error)),
                    session_id,
                )
                .await;
            }
            return;
        }
    };

    let SshSessionMode::Terminal(program) = mode else {
        if let Some(directory) = sftp_recovery_directory {
            let origin = connection.sftp_resume_origin.clone();
            match tokio::task::spawn_blocking(move || {
                crate::sftp::ResumeStore::open(directory, origin)
            })
            .await
            {
                Ok(Ok(store)) => connection.sftp_resume = Some(store),
                Ok(Err(error)) => warn!(%error, "SFTP recovery storage unavailable"),
                Err(error) => warn!(%error, "SFTP recovery storage initialization failed"),
            }
        }
        run_sftp_session(
            connection,
            session_id,
            initial_sftp_path,
            command_rx,
            event_tx,
            sftp_policy,
            latency_foreground_rx,
            preserve_sftp_transfers,
        )
        .await;
        return;
    };

    let agent_forwarding = agent_dispatcher.prepare(&connection);
    run_terminal_session(TerminalSessionTask {
        program,
        connection,
        session_id,
        x11_mode,
        x11_settings,
        audio_format,
        x11_dispatcher,
        x11_requests,
        agent_forwarding,
        agent_requests,
        remote_forwarding,
        command_rx,
        resize_rx,
        latency_foreground_rx,
        event_tx,
    })
    .await;
}

fn initial_sftp_path(profile: &SessionProfile) -> String {
    profile
        .ssh()
        .map(|ssh| ssh.sftp_remote_path.trim())
        .filter(|path| !path.is_empty())
        .unwrap_or("~")
        .to_owned()
}

async fn send_event(
    event_tx: &mpsc::Sender<SshSessionEvent>,
    event: SshSessionEvent,
    session_id: Uuid,
) -> bool {
    if let SshSessionEvent::Failed(message) = &event {
        warn!(%session_id, %message, "SSH worker reported failure");
    }
    if event_tx.send(event).await.is_err() {
        debug!(session_id = %session_id, "SSH event receiver dropped");
        false
    } else {
        true
    }
}

pub(super) fn bounded_error_message(error: &anyhow::Error) -> String {
    bounded_text(&format!("{error:#}"))
}

pub(super) fn bounded_text(message: &str) -> String {
    let mut chars = message.chars();
    let mut bounded = chars.by_ref().take(MAX_ERROR_CHARS).collect::<String>();
    if chars.next().is_some() {
        bounded.push_str("...");
    }
    bounded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_size_is_bounded() {
        assert!(validate_terminal_size(80, 24).is_ok());
        assert!(validate_terminal_size(0, 24).is_err());
        assert!(
            validate_terminal_size(
                u32::from(axssh_core::terminal_dimensions::MAX_TERMINAL_COLUMNS) + 1,
                24
            )
            .is_err()
        );
        assert!(
            validate_terminal_size(
                80,
                u32::from(axssh_core::terminal_dimensions::MAX_TERMINAL_ROWS) + 1
            )
            .is_err()
        );
    }

    #[test]
    fn repeated_resize_does_not_notify_ssh_watch_receiver() {
        let initial = TerminalSize::backend(80, 24);
        let (sender, receiver) = watch::channel(initial);
        assert!(!sender.send_if_modified(|current| {
            if *current == initial {
                false
            } else {
                *current = initial;
                true
            }
        }));
        assert!(
            !receiver
                .has_changed()
                .expect("watch receiver should be open")
        );

        let changed = TerminalSize::backend(100, 30);
        assert!(sender.send_if_modified(|current| {
            if *current == changed {
                false
            } else {
                *current = changed;
                true
            }
        }));
        assert!(
            receiver
                .has_changed()
                .expect("watch receiver should be open")
        );
    }

    #[test]
    fn full_command_queue_does_not_block_disconnect_request() {
        let (sender, _receiver) = mpsc::channel(COMMAND_CAPACITY);
        for _ in 0..COMMAND_CAPACITY {
            sender
                .try_send(SshCommand::LoadMoreSftp { request_id: 1 })
                .expect("test command should fill the queue");
        }
        assert!(matches!(
            queue_disconnect(&sender),
            Err(DisconnectQueueError::Full)
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_aborts_a_worker_that_never_returns_with_a_full_queue() {
        let (command_tx, _receiver) = mpsc::channel(COMMAND_CAPACITY);
        for _ in 0..COMMAND_CAPACITY {
            command_tx
                .try_send(SshCommand::LoadMoreSftp { request_id: 1 })
                .expect("test command should fill the queue");
        }
        let (resize_tx, _resize_rx) = watch::channel(TerminalSize::backend(80, 24));
        let task = tokio::spawn(std::future::pending::<()>());
        let handle = SshSessionHandle {
            session_id: Uuid::new_v4(),
            command_tx,
            resize_tx,
            latency_foreground_tx: watch::channel(false).0,
            next_input_sequence: AtomicU64::new(0),
            upload_queue_slots: Arc::new(Semaphore::new(SFTP_TRANSFER_QUEUE_WINDOW)),
            preserve_sftp_transfers: Arc::new(AtomicBool::new(false)),
            task,
        };
        let shutdown = tokio::spawn(handle.shutdown());
        tokio::task::yield_now().await;
        tokio::time::advance(WORKER_SHUTDOWN_TIMEOUT + Duration::from_millis(1)).await;
        assert!(shutdown.await.expect("shutdown task should join").is_ok());
    }

    #[tokio::test]
    async fn transfer_batch_control_uses_one_queue_slot_and_rejects_full_queue_atomically() {
        let (command_tx, mut commands) = mpsc::channel(1);
        let handle = SshSessionHandle {
            session_id: Uuid::new_v4(),
            command_tx,
            resize_tx: watch::channel(TerminalSize::backend(80, 24)).0,
            latency_foreground_tx: watch::channel(false).0,
            next_input_sequence: AtomicU64::new(0),
            upload_queue_slots: Arc::new(Semaphore::new(SFTP_TRANSFER_QUEUE_WINDOW)),
            preserve_sftp_transfers: Arc::new(AtomicBool::new(false)),
            task: tokio::spawn(std::future::pending::<()>()),
        };
        let ids = vec![Uuid::new_v4(), Uuid::new_v4()];
        handle
            .request_sftp_transfer_action(
                crate::sftp::SftpTransferAction::Pause,
                false,
                ids.clone(),
            )
            .expect("batch occupies one slot");
        assert!(
            handle
                .request_sftp_transfer_action(
                    crate::sftp::SftpTransferAction::Cancel,
                    true,
                    ids.clone()
                )
                .is_err()
        );
        match commands.recv().await.expect("one batch") {
            SshCommand::ControlSftpTransfers {
                action,
                all,
                transfer_ids,
            } => {
                assert_eq!(action, crate::sftp::SftpTransferAction::Pause);
                assert!(!all);
                assert_eq!(transfer_ids, ids);
            }
            _ => panic!("one atomic control command"),
        }
        assert!(
            commands.try_recv().is_err(),
            "rejected action enqueues no partial commands"
        );
        handle.task.abort();
    }

    #[test]
    fn sftp_initial_path_comes_from_the_profile() {
        let mut profile = SessionProfile::new("files", "host.example", "alice");
        profile
            .ssh_mut()
            .expect("profile should use SSH")
            .sftp_remote_path = "  /srv/releases  ".into();
        assert_eq!(initial_sftp_path(&profile), "/srv/releases");

        profile
            .ssh_mut()
            .expect("profile should use SSH")
            .sftp_remote_path = String::new();
        assert_eq!(initial_sftp_path(&profile), "~");
    }
}
