use super::*;

#[derive(Clone, Copy, Debug)]
pub(in crate::app) enum TerminalInputKind {
    Key,
    Paste,
    Pointer,
    Focus,
    Protocol,
    Command,
}

impl TerminalInputKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Key => "key",
            Self::Paste => "paste",
            Self::Pointer => "pointer",
            Self::Focus => "focus",
            Self::Protocol => "protocol",
            Self::Command => "command",
        }
    }
}

static NEXT_TERMINAL_INPUT_SEQUENCE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(1);

impl TerminalTabState {
    pub(in crate::app) const MAX_RECONNECT_ATTEMPTS: u8 = 5;

    pub(in crate::app) fn offer_clipboard_read(
        &mut self,
        request: ClipboardReadRequest,
    ) -> Option<(u64, u64)> {
        if !self
            .terminal
            .as_ref()
            .is_some_and(TerminalModel::osc52_clipboard_enabled)
            || !self.connected
            || !self.worker_running
            || self.worker.is_none()
            || (self.pending_clipboard_read.is_some()
                && (matches!(request, ClipboardReadRequest::Mime(_))
                    || self.pending_clipboard_read.as_ref().is_some_and(|pending| {
                        matches!(pending.request, ClipboardReadRequest::Mime(_))
                    })))
        {
            return None;
        }
        self.next_clipboard_read_token = self.next_clipboard_read_token.wrapping_add(1);
        if self.next_clipboard_read_token == 0 {
            self.next_clipboard_read_token = 1;
        }
        let token = self.next_clipboard_read_token;
        let generation = self.reconnect_generation;
        self.pending_clipboard_read = Some(PendingClipboardRead {
            request,
            token,
            generation,
        });
        Some((token, generation))
    }

    pub(in crate::app) fn clipboard_read_key(&self) -> Option<(u64, u64)> {
        let pending = self.pending_clipboard_read.as_ref()?;
        (self
            .terminal
            .as_ref()
            .is_some_and(TerminalModel::osc52_clipboard_enabled)
            && pending.generation == self.reconnect_generation
            && self.connected
            && self.worker_running
            && self.worker.is_some())
        .then_some((pending.token, pending.generation))
    }

    pub(in crate::app) fn take_pending_clipboard_read(&mut self) -> Option<ClipboardReadRequest> {
        let (token, generation) = self.clipboard_read_key()?;
        if generation != self.reconnect_generation
            || !self.connected
            || !self.worker_running
            || self.worker.is_none()
        {
            return None;
        }
        self.pending_clipboard_read.take().and_then(|pending| {
            (pending.token == token && pending.generation == generation).then_some(pending.request)
        })
    }

    pub(in crate::app) fn clipboard_mime_request(
        &self,
    ) -> Option<ax_ssh::terminal::MimeClipboardRead> {
        self.clipboard_read_key()?;
        match self.pending_clipboard_read.as_ref()?.request {
            ClipboardReadRequest::Mime(request) => Some(request),
            ClipboardReadRequest::Text(_) => None,
        }
    }

    pub(in crate::app) fn clear_clipboard_read(&mut self, token: u64, generation: u64) -> bool {
        if self.pending_clipboard_read.as_ref().is_some_and(|pending| {
            pending.token == token
                && pending.generation == generation
                && generation == self.reconnect_generation
        }) {
            self.deny_pending_clipboard_read();
            true
        } else {
            false
        }
    }

    pub(in crate::app) fn clear_pending_clipboard_read(&mut self) -> bool {
        self.pending_clipboard_read.take().is_some()
    }

    pub(in crate::app) fn deny_pending_clipboard_read(&mut self) -> bool {
        if self.clipboard_mime_request().is_some()
            && let Some(worker) = &self.worker
        {
            let reply = ax_ssh::terminal::mime_clipboard_status("read", "EPERM");
            if let Err(error) =
                worker.request_send_kind(reply.into_bytes(), TerminalInputKind::Protocol)
            {
                tracing::debug!(%error, "cannot queue clipboard denial");
            }
        }
        self.clear_pending_clipboard_read()
    }

    #[cfg(test)]
    pub(in crate::app) fn set_test_pending_clipboard_read(
        &mut self,
        formatter: ClipboardLoadFormatter,
    ) {
        self.pending_clipboard_read = Some(PendingClipboardRead {
            request: ClipboardReadRequest::Text(formatter),
            token: 1,
            generation: self.reconnect_generation,
        });
    }

    pub(in crate::app) fn defer_output_presentation(&mut self) {
        self.output_frame_pending = true;
    }

    pub(in crate::app) fn defer_synchronized_presentation(&mut self) {
        self.synchronized_frame_pending = true;
    }

    /// Visible cell coordinates must not resolve against an unpublished synchronized frame.
    pub(in crate::app) fn terminal_for_visible_cells(&self) -> Option<&TerminalModel> {
        let model = self.terminal.as_ref()?;
        (model.synchronized_output_remaining().is_none() && !self.synchronized_frame_pending)
            .then_some(model)
    }

    /// Admit one bounded snapshot at the output frame deadline. Later output
    /// remains private until its own deadline, including during unrelated UI
    /// refreshes. Control-only writes still do not enter the Slint queue.
    pub(in crate::app) fn prepare_terminal_output_snapshot(&mut self) -> bool {
        if self.synchronized_output_pending() {
            return false;
        }
        self.output_frame_pending = false;
        let Some(snapshot) = self.terminal.as_mut().map(TerminalModel::snapshot) else {
            return false;
        };
        let visible_state = TerminalVisibleState::from(&snapshot);
        if self.pending_terminal_snapshot.is_none()
            && snapshot.dirty_rows.is_empty()
            && self
                .published_terminal_state
                .as_ref()
                .is_some_and(|current| current == &visible_state)
        {
            self.synchronized_frame_pending = false;
            return false;
        }
        // A slow UI may still hold an earlier admitted frame. Replace its
        // state with the newest admitted snapshot and retain all pending
        // damage, so later unadmitted output cannot expose that older cursor.
        self.pending_terminal_snapshot = Some(match self.pending_terminal_snapshot.take() {
            Some(pending) => merge_terminal_snapshots(pending, snapshot),
            None => snapshot,
        });
        true
    }

    pub(in crate::app) fn terminal_snapshot_for_ui(&mut self) -> Option<TerminalSnapshot> {
        if self.synchronized_output_pending() {
            return self
                .published_terminal_snapshot
                .clone()
                .or_else(|| self.pending_terminal_snapshot.clone());
        }
        let current_snapshot = if self.output_frame_pending {
            None
        } else {
            self.terminal.as_mut().map(TerminalModel::snapshot)
        };
        let snapshot = match (self.pending_terminal_snapshot.take(), current_snapshot) {
            (Some(pending), Some(current)) => merge_terminal_snapshots(pending, current),
            (Some(pending), None) => pending,
            (None, Some(current)) => current,
            (None, None) => return self.published_terminal_snapshot.clone(),
        };
        self.published_terminal_state = Some(TerminalVisibleState::from(&snapshot));
        self.published_terminal_snapshot = Some(snapshot.clone());
        if !self.output_frame_pending {
            self.synchronized_frame_pending = false;
        }
        Some(snapshot)
    }

    fn synchronized_output_pending(&mut self) -> bool {
        let Some(model) = self.terminal.as_mut() else {
            return false;
        };
        model.expire_synchronized_output();
        model.synchronized_output_remaining().is_some()
    }

    pub(in crate::app) fn discard_pending_terminal_snapshot(&mut self) {
        self.pending_terminal_snapshot = None;
        self.output_frame_pending = false;
    }

    pub(in crate::app) fn invalidate_selection(&mut self) {
        self.selection_revision = if self.selection_revision == i32::MAX {
            1
        } else {
            self.selection_revision + 1
        };
    }

    pub(in crate::app) fn begin_reconnect(&mut self) -> Option<(u64, u8)> {
        if !self.reconnect_enabled || self.reconnecting || self.worker.is_some() {
            return None;
        }
        let attempt = self.reconnect_attempt.checked_add(1)?;
        if attempt > Self::MAX_RECONNECT_ATTEMPTS {
            return None;
        }
        self.reconnect_attempt = attempt;
        self.reconnecting = true;
        Some((self.reconnect_generation, attempt))
    }

    pub(in crate::app) fn reconnect_current(&self, generation: u64) -> bool {
        self.reconnect_enabled && self.reconnect_generation == generation && self.reconnecting
    }

    pub(in crate::app) fn finish_reconnect_attempt(&mut self, generation: u64) -> bool {
        if self.reconnect_generation != generation {
            return false;
        }
        self.reconnecting = false;
        true
    }

    pub(in crate::app) fn mark_reconnect_connected(&mut self, generation: u64) -> bool {
        if self.reconnect_generation != generation {
            return false;
        }
        self.reconnect_attempt = 0;
        self.reconnecting = false;
        self.reconnect_enabled = true;
        true
    }

    pub(in crate::app) fn cancel_reconnect(&mut self) {
        self.reconnect_generation = self.reconnect_generation.wrapping_add(1);
        self.reconnecting = false;
        self.reconnect_enabled = false;
        self.clear_pending_clipboard_read();
        self.media.cancel();
    }

    pub(in crate::app) fn prepare_manual_retry(&mut self) {
        self.reconnect_generation = self.reconnect_generation.wrapping_add(1);
        self.reconnect_attempt = 0;
        self.reconnecting = false;
        self.reconnect_enabled = !self.is_local();
        self.clear_pending_clipboard_read();
        self.media.cancel();
    }

    pub(in crate::app) fn enable_reconnect(&mut self) {
        self.reconnect_enabled = true;
    }

    pub(in crate::app) fn reconnect_generation(&self) -> u64 {
        self.reconnect_generation
    }

    pub(in crate::app) fn connection_id(&self) -> TerminalConnectionId {
        match self.backend {
            TerminalBackend::Ssh { attempt_id, .. }
            | TerminalBackend::Sftp { attempt_id, .. }
            | TerminalBackend::Telnet { attempt_id, .. }
            | TerminalBackend::Serial { attempt_id, .. } => {
                TerminalConnectionId::Remote(attempt_id)
            }
            TerminalBackend::Local => TerminalConnectionId::Local(self.reconnect_generation),
        }
    }

    pub(in crate::app) fn profile_id(&self) -> Option<Uuid> {
        match self.backend {
            TerminalBackend::Ssh { profile_id, .. }
            | TerminalBackend::Sftp { profile_id, .. }
            | TerminalBackend::Telnet { profile_id, .. }
            | TerminalBackend::Serial { profile_id, .. } => Some(profile_id),
            TerminalBackend::Local => None,
        }
    }

    pub(in crate::app) fn ssh_route(&self) -> Option<(Uuid, Option<Uuid>)> {
        match self.backend {
            TerminalBackend::Ssh {
                profile_id,
                attempt_id,
            }
            | TerminalBackend::Sftp {
                profile_id,
                attempt_id,
            } => Some((profile_id, attempt_id)),
            TerminalBackend::Telnet { .. }
            | TerminalBackend::Serial { .. }
            | TerminalBackend::Local => None,
        }
    }

    pub(in crate::app) fn telnet_route(&self) -> Option<(Uuid, Option<Uuid>)> {
        match self.backend {
            TerminalBackend::Telnet {
                profile_id,
                attempt_id,
            } => Some((profile_id, attempt_id)),
            TerminalBackend::Ssh { .. }
            | TerminalBackend::Sftp { .. }
            | TerminalBackend::Serial { .. }
            | TerminalBackend::Local => None,
        }
    }

    pub(in crate::app) fn serial_route(&self) -> Option<(Uuid, Option<Uuid>)> {
        match self.backend {
            TerminalBackend::Serial {
                profile_id,
                attempt_id,
            } => Some((profile_id, attempt_id)),
            TerminalBackend::Ssh { .. }
            | TerminalBackend::Sftp { .. }
            | TerminalBackend::Telnet { .. }
            | TerminalBackend::Local => None,
        }
    }

    pub(in crate::app) fn set_ssh_attempt(&mut self, attempt_id: Option<Uuid>) -> bool {
        match &mut self.backend {
            TerminalBackend::Ssh {
                attempt_id: current,
                ..
            }
            | TerminalBackend::Sftp {
                attempt_id: current,
                ..
            } => {
                if *current != attempt_id {
                    self.ssh_peer = None;
                    if let Some(model) = &mut self.terminal {
                        model.clear_shell_integration();
                    }
                    self.connection_latency = super::ConnectionLatency::default();
                }
                *current = attempt_id;
                true
            }
            TerminalBackend::Telnet { .. }
            | TerminalBackend::Serial { .. }
            | TerminalBackend::Local => false,
        }
    }

    pub(in crate::app) fn set_telnet_attempt(&mut self, attempt_id: Option<Uuid>) -> bool {
        match &mut self.backend {
            TerminalBackend::Telnet {
                attempt_id: current,
                ..
            } => {
                if *current != attempt_id
                    && let Some(model) = &mut self.terminal
                {
                    model.clear_shell_integration();
                }
                *current = attempt_id;
                true
            }
            TerminalBackend::Ssh { .. }
            | TerminalBackend::Sftp { .. }
            | TerminalBackend::Serial { .. }
            | TerminalBackend::Local => false,
        }
    }

    pub(in crate::app) fn set_serial_attempt(&mut self, attempt_id: Option<Uuid>) -> bool {
        match &mut self.backend {
            TerminalBackend::Serial {
                attempt_id: current,
                ..
            } => {
                if *current != attempt_id
                    && let Some(model) = &mut self.terminal
                {
                    model.clear_shell_integration();
                }
                *current = attempt_id;
                true
            }
            TerminalBackend::Ssh { .. }
            | TerminalBackend::Sftp { .. }
            | TerminalBackend::Telnet { .. }
            | TerminalBackend::Local => false,
        }
    }

    pub(in crate::app) fn is_local(&self) -> bool {
        matches!(self.backend, TerminalBackend::Local)
    }

    pub(in crate::app) fn ssh_phase(&self) -> Option<&SshConnectionPhase> {
        matches!(
            self.backend,
            TerminalBackend::Ssh { .. } | TerminalBackend::Sftp { .. }
        )
        .then_some(&self.ssh_phase)
    }

    pub(in crate::app) fn set_ssh_phase(&mut self, phase: SshConnectionPhase) -> bool {
        if !matches!(
            self.backend,
            TerminalBackend::Ssh { .. } | TerminalBackend::Sftp { .. }
        ) {
            return false;
        }
        if matches!(phase, SshConnectionPhase::Idle) {
            self.pending_auth_secret = None;
        }
        self.ssh_phase = phase;
        true
    }

    pub(in crate::app) fn set_pending_auth_secret(
        &mut self,
        secret: zeroize::Zeroizing<String>,
    ) -> bool {
        if !matches!(
            self.backend,
            TerminalBackend::Ssh { .. } | TerminalBackend::Sftp { .. }
        ) {
            return false;
        }
        self.pending_auth_secret = Some(secret);
        true
    }

    pub(in crate::app) fn take_pending_auth_secret(
        &mut self,
    ) -> Option<zeroize::Zeroizing<String>> {
        if !matches!(
            self.backend,
            TerminalBackend::Ssh { .. } | TerminalBackend::Sftp { .. }
        ) {
            return None;
        }
        self.pending_auth_secret.take()
    }

    pub(in crate::app) fn take_pending_probe(&mut self) -> Option<PendingProbe> {
        if !matches!(
            self.backend,
            TerminalBackend::Ssh { .. } | TerminalBackend::Sftp { .. }
        ) {
            return None;
        }
        let phase = std::mem::replace(&mut self.ssh_phase, SshConnectionPhase::Idle);
        match phase {
            SshConnectionPhase::Probing(probe) => Some(probe),
            phase => {
                self.ssh_phase = phase;
                None
            }
        }
    }

    pub(in crate::app) fn connection_target(&self) -> ConnectionTarget {
        if matches!(self.backend, TerminalBackend::Sftp { .. }) {
            ConnectionTarget::Sftp
        } else {
            ConnectionTarget::Terminal
        }
    }

    pub(in crate::app) fn is_sftp(&self) -> bool {
        matches!(self.backend, TerminalBackend::Sftp { .. })
    }

    pub(in crate::app) fn notice_snapshot(&self) -> TerminalNoticeSnapshot {
        if self.connected
            && self.worker_running
            && let Some(key) = self
                .terminal
                .as_ref()
                .and_then(TerminalModel::file_transfer_offer)
        {
            return TerminalNoticeSnapshot::file_receive(key);
        }
        if self.pending_clipboard_read.is_some() {
            return TerminalNoticeSnapshot::osc52_clipboard_read();
        }
        let status = self.status.trim();
        if status.is_empty()
            || self.connected
            || self.worker_running
            || self.security_prompt_pending()
            || self.user_requested_disconnect_status(status)
        {
            return TerminalNoticeSnapshot::default();
        }

        if self.reconnecting || status.starts_with("Connection lost; reconnecting") {
            return TerminalNoticeSnapshot::reconnecting(status);
        }

        let restart = self.is_local();
        if self.failure_status(status) {
            return TerminalNoticeSnapshot::failed(status, restart);
        }
        if self.ended_status(status) {
            return TerminalNoticeSnapshot::ended(status, restart);
        }

        TerminalNoticeSnapshot::default()
    }

    fn security_prompt_pending(&self) -> bool {
        matches!(
            self.ssh_phase,
            SshConnectionPhase::Probing(_)
                | SshConnectionPhase::AwaitingHostKey(_)
                | SshConnectionPhase::ConfirmingHostKey(_)
                | SshConnectionPhase::AwaitingAuthentication { .. }
                | SshConnectionPhase::StoredCredentialUnavailable { .. }
                | SshConnectionPhase::LoadingStoredCredential(_)
        )
    }

    fn user_requested_disconnect_status(&self, status: &str) -> bool {
        !self.reconnect_enabled
            && (status == "Disconnected"
                || status == "Disconnecting..."
                || status.ends_with(" worker stopped"))
    }

    fn failure_status(&self, status: &str) -> bool {
        let status = status.to_ascii_lowercase();
        status.contains("failed")
            || status.contains("cannot ")
            || status.contains("unavailable")
            || status.contains("not found")
            || status.contains("invalid")
    }

    fn ended_status(&self, status: &str) -> bool {
        status == "Disconnected"
            || status.ends_with("disconnected")
            || status.ends_with("worker stopped")
            || status.starts_with("Local shell exited:")
    }
}

fn merge_terminal_snapshots(
    pending: TerminalSnapshot,
    mut current: TerminalSnapshot,
) -> TerminalSnapshot {
    if pending.full_refresh
        || current.full_refresh
        || pending.lines.len() != current.lines.len()
        || pending.max_columns != current.max_columns
    {
        current.full_refresh = true;
        current.dirty_rows = (0..current.lines.len()).collect();
        return current;
    }

    current.dirty_rows.extend(pending.dirty_rows);
    current.dirty_rows.sort_unstable();
    current.dirty_rows.dedup();
    current
}

impl TerminalBackend {
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Self::Sftp { .. } => "sftp",
            Self::Ssh { .. } | Self::Telnet { .. } | Self::Serial { .. } | Self::Local => {
                "terminal"
            }
        }
    }
}

impl TerminalWorker {
    pub(in crate::app) fn preserve_sftp_transfers_on_shutdown(&self) {
        if let Self::Ssh(worker) = self {
            worker.preserve_sftp_transfers_on_shutdown();
        }
    }

    pub(in crate::app) fn sftp_download_submitter(
        &self,
    ) -> Result<ax_ssh::ssh::SftpDownloadSubmitter> {
        match self {
            Self::Ssh(worker) => Ok(worker.sftp_download_submitter()),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    pub(in crate::app) fn sftp_upload_submitter(&self) -> Result<ax_ssh::ssh::SftpUploadSubmitter> {
        match self {
            Self::Ssh(worker) => Ok(worker.sftp_upload_submitter()),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    pub(in crate::app) fn request_disconnect(&self) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_disconnect(),
            Self::Telnet(worker) => worker.request_disconnect(),
            Self::Serial(worker) => worker.request_disconnect(),
            Self::Local(worker) => worker.request_disconnect(),
        }
    }

    pub(in crate::app) fn request_send(&self, data: Vec<u8>) -> Result<()> {
        self.request_send_kind(data, TerminalInputKind::Command)
    }

    pub(in crate::app) fn request_send_kind(
        &self,
        data: Vec<u8>,
        kind: TerminalInputKind,
    ) -> Result<()> {
        let bytes = data.len();
        let input_sequence =
            NEXT_TERMINAL_INPUT_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let started_at = std::time::Instant::now();
        let result = match self {
            Self::Ssh(worker) => worker.request_send(data),
            Self::Telnet(worker) => worker.request_send(data),
            Self::Serial(worker) => worker.request_send(data),
            Self::Local(worker) => worker.request_send(data),
        };
        tracing::debug!(
            target: "ax_ssh::latency",
            event = "terminal-input",
            stage = "worker-request",
            input_sequence,
            kind = kind.as_str(),
            bytes,
            outcome = if result.is_ok() { "queued" } else { "rejected" },
            elapsed_us = u64::try_from(started_at.elapsed().as_micros()).unwrap_or(u64::MAX),
            "terminal input request dispatched to transport"
        );
        result
    }

    /// OSC 52 uses raw protocol bytes, queued atomically through the existing
    /// bounded/chunked transport path. The formatter adds no paste markers.
    pub(in crate::app) fn request_send_clipboard_response(&self, data: Vec<u8>) -> Result<()> {
        const MAX_RESPONSE: usize =
            ax_ssh::terminal::MAX_OSC52_CLIPBOARD_BYTES.div_ceil(3) * 4 + 32;
        anyhow::ensure!(data.len() <= MAX_RESPONSE, "OSC 52 response is too large");
        self.request_send_paste(data)
    }

    pub(in crate::app) fn request_send_paste(&self, data: Vec<u8>) -> Result<()> {
        let bytes = data.len();
        let input_sequence =
            NEXT_TERMINAL_INPUT_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let started_at = std::time::Instant::now();
        let result = match self {
            Self::Ssh(worker) => worker.request_send_paste(data),
            Self::Telnet(worker) => worker.request_send_paste(data),
            Self::Serial(worker) => worker.request_send_paste(data),
            Self::Local(worker) => worker.request_send_paste(data),
        };
        tracing::debug!(
            target: "ax_ssh::latency",
            event = "terminal-input",
            stage = "worker-request",
            input_sequence,
            kind = TerminalInputKind::Paste.as_str(),
            bytes,
            outcome = if result.is_ok() { "queued" } else { "rejected" },
            elapsed_us = u64::try_from(started_at.elapsed().as_micros()).unwrap_or(u64::MAX),
            "terminal paste request dispatched to transport"
        );
        result
    }

    pub(in crate::app) fn request_send_motion_kind(
        &self,
        data: Vec<u8>,
        kind: TerminalInputKind,
    ) -> Result<bool> {
        let bytes = data.len();
        let input_sequence =
            NEXT_TERMINAL_INPUT_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let started_at = std::time::Instant::now();
        let result = match self {
            Self::Ssh(worker) => worker.request_send_motion(data),
            Self::Telnet(worker) => worker.request_send_motion(data),
            Self::Serial(worker) => worker.request_send_motion(data),
            Self::Local(worker) => worker.request_send_motion(data),
        };
        tracing::debug!(
            target: "ax_ssh::latency",
            event = "terminal-input",
            stage = "worker-request",
            input_sequence,
            kind = kind.as_str(),
            bytes,
            outcome = match result {
                Ok(true) => "queued",
                Ok(false) => "dropped",
                Err(_) => "rejected",
            },
            elapsed_us = u64::try_from(started_at.elapsed().as_micros()).unwrap_or(u64::MAX),
            "terminal input motion dispatched to transport"
        );
        result
    }

    pub(in crate::app) fn request_resize_with_pixels(
        &self,
        columns: u32,
        rows: u32,
        pixel_width: u32,
        pixel_height: u32,
    ) -> Result<()> {
        match self {
            Self::Ssh(worker) => {
                worker.request_resize_with_pixels(columns, rows, pixel_width, pixel_height)
            }
            Self::Telnet(worker) => worker.request_resize(columns, rows),
            Self::Serial(_) => Ok(()),
            Self::Local(worker) => {
                worker.request_resize_with_pixels(columns, rows, pixel_width, pixel_height)
            }
        }
    }

    pub(in crate::app) fn request_list_sftp(&self, request_id: u64, path: String) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_list_sftp(request_id, path),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    pub(in crate::app) fn request_load_more_sftp(&self, request_id: u64) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_load_more_sftp(request_id),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    #[cfg(target_os = "macos")]
    pub(in crate::app) fn request_open_sftp_file(
        &self,
        transfer_id: Uuid,
        path: String,
        local_directory: std::path::PathBuf,
        filter_patterns: Vec<String>,
        expected_directory: bool,
    ) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_open_sftp_file(
                transfer_id,
                path,
                local_directory,
                filter_patterns,
                expected_directory,
            ),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn request_open_sftp_file_in_batch(
        &self,
        transfer_id: Uuid,
        batch_id: Uuid,
        path: String,
        local_directory: std::path::PathBuf,
        filter_patterns: Vec<String>,
        expected_directory: bool,
    ) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_open_sftp_file_in_batch(
                transfer_id,
                batch_id,
                path,
                local_directory,
                filter_patterns,
                expected_directory,
            ),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    #[cfg(target_os = "macos")]
    pub(in crate::app) fn request_open_sftp_file_at_local_path(
        &self,
        transfer_id: Uuid,
        path: String,
        local_path: std::path::PathBuf,
        total_bytes: u64,
    ) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_open_sftp_file_at_local_path(
                transfer_id,
                path,
                local_path,
                total_bytes,
            ),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    pub(in crate::app) fn request_resolve_sftp_conflict(
        &self,
        transfer_id: Uuid,
        choice: ax_ssh::sftp::SftpConflictChoice,
        apply_to_batch: bool,
    ) -> Result<()> {
        match self {
            Self::Ssh(worker) => {
                worker.request_resolve_sftp_conflict(transfer_id, choice, apply_to_batch)
            }
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    pub(in crate::app) fn request_cancel_sftp_transfer(&self, transfer_id: Uuid) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_cancel_sftp_transfer(transfer_id),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    pub(in crate::app) fn request_sftp_transfer_action(
        &self,
        action: ax_ssh::sftp::SftpTransferAction,
        all: bool,
        transfer_ids: Vec<Uuid>,
    ) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_sftp_transfer_action(action, all, transfer_ids),
            _ => anyhow::bail!("transfer controls require an SFTP worker"),
        }
    }

    pub(in crate::app) fn request_pause_sftp_transfer(&self, transfer_id: Uuid) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_pause_sftp_transfer(transfer_id),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    pub(in crate::app) fn request_resume_sftp_transfer(&self, transfer_id: Uuid) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_resume_sftp_transfer(transfer_id),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    pub(in crate::app) fn request_sftp_write(
        &self,
        operation_id: Uuid,
        operation: ax_ssh::sftp::SftpWriteOperation,
    ) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.request_sftp_write(operation_id, operation),
            Self::Telnet(_) | Self::Serial(_) | Self::Local(_) => {
                anyhow::bail!("SFTP is available only for SSH sessions")
            }
        }
    }

    pub(in crate::app) async fn shutdown(self) -> Result<()> {
        match self {
            Self::Ssh(worker) => worker.shutdown().await,
            Self::Telnet(worker) => worker.shutdown().await,
            Self::Serial(worker) => worker.shutdown().await,
            Self::Local(worker) => worker.shutdown().await,
        }
    }
}
