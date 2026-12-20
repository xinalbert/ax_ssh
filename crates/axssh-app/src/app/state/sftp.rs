use super::*;

const LOCAL_DIRECTORY_PAGE_SIZE: usize = 250;

impl SftpBrowserState {
    pub(super) fn for_standalone_tab(local_path: &str) -> Self {
        let local_path = local_path.trim();
        Self {
            local: LocalDirectoryState {
                path: if local_path.is_empty() {
                    default_local_directory()
                } else {
                    local_path.to_owned()
                },
                status: "Local directory ready".to_owned(),
                ..LocalDirectoryState::default()
            },
            ..Self::default()
        }
    }

    pub(super) fn snapshot(&self, available: bool) -> SftpBrowserSnapshot {
        let (editor_path, editor_local_path, editor_status, editor_can_upload) =
            self.external_edits.presentation();
        let transfer_selected_active_count =
            self.selected_transfer_ids(SftpTransferPhase::active).len();
        let transfer_selected_pausable_count = self
            .transfers
            .iter()
            .filter(|transfer| {
                self.selected_transfers.contains(&transfer.id)
                    && transfer.pausable
                    && transfer.phase.pausable()
            })
            .count();
        let transfer_selected_resumable_count = self
            .transfers
            .iter()
            .filter(|transfer| {
                self.selected_transfers.contains(&transfer.id)
                    && transfer.pausable
                    && !transfer.inherited_pause
                    && transfer.phase.resumable()
            })
            .count();
        SftpBrowserSnapshot {
            available,
            open: self.open,
            loading: self.loading,
            upload_ready: available && self.upload_directory().is_some(),
            home: self.home.clone(),
            path: self.path.clone(),
            entries: self.entries.clone(),
            sort: self.sort,
            has_more: self.has_more,
            truncated: self.truncated,
            status: self.status.clone(),
            can_go_back: !self.loading && !self.back_history.is_empty(),
            can_go_forward: !self.loading && !self.forward_history.is_empty(),
            can_go_up: !self.loading && remote_directory_parent(&self.path).is_some(),
            selected_count: self.selected_count(),
            all_selected: self.all_selected(),
            selected: self.selected.clone(),
            local: self.local.snapshot(),
            transfers: self
                .transfers
                .iter()
                .map(|transfer| transfer.snapshot(self.selected_transfers.contains(&transfer.id)))
                .collect(),
            transfer_conflict: self.transfer_conflicts.front().cloned(),
            transfers_paused: self.transfers_paused,
            transfer_selected_active_count,
            transfer_selected_pausable_count,
            transfer_selected_resumable_count,
            editor_path,
            editor_local_path,
            editor_status,
            editor_can_upload,
            rename_name: self.rename_name.clone(),
            editor_auto_upload: self.external_edits.auto_upload,
        }
    }

    pub(in crate::app) fn toggle_sort(&mut self, column: &str) -> bool {
        if !self.sort.toggle_column(column) {
            return false;
        }
        sort_remote_entries(Arc::make_mut(&mut self.entries).as_mut_slice(), self.sort);
        true
    }

    pub(in crate::app) fn toggle_local_sort(&mut self, column: &str) -> bool {
        if !self.local.sort.toggle_column(column) {
            return false;
        }
        self.local.resort();
        true
    }

    pub(in crate::app) fn queue_transfer(
        &mut self,
        id: Uuid,
        name: String,
        total_bytes: u64,
    ) -> Result<()> {
        self.queue_transfer_with_pause(
            id,
            name,
            total_bytes,
            SftpTransferDirection::Download,
            None,
            None,
        )
    }

    pub(in crate::app) fn queue_upload_transfer(
        &mut self,
        id: Uuid,
        name: String,
        total_bytes: u64,
        local_path: std::path::PathBuf,
        remote_path: String,
    ) -> Result<()> {
        self.queue_transfer_with_pause(
            id,
            name,
            total_bytes,
            SftpTransferDirection::Upload,
            Some(local_path),
            Some(remote_path),
        )
    }

    pub(in crate::app) fn queue_transfer_event(
        &mut self,
        id: Uuid,
        name: String,
        total_bytes: u64,
        upload: bool,
        local_path: Option<std::path::PathBuf>,
        remote_path: Option<String>,
    ) -> Result<()> {
        self.queue_transfer_with_pause(
            id,
            name,
            total_bytes,
            if upload {
                SftpTransferDirection::Upload
            } else {
                SftpTransferDirection::Download
            },
            local_path,
            remote_path,
        )
    }

    pub(in crate::app) fn reserve_download_root(&mut self, id: Uuid) -> bool {
        if self.pending_download_roots.contains(&id) {
            return false;
        }
        self.pending_download_roots.insert(id);
        true
    }

    pub(in crate::app) fn begin_download_discovery(
        &mut self,
        id: Uuid,
        name: String,
        local_path: PathBuf,
        remote_path: String,
    ) -> Result<()> {
        self.queue_transfer_event(id, name, 0, false, Some(local_path), Some(remote_path))?;
        self.scanning_download_roots.insert(id);
        self.set_transfer_status(id, "Scanning directory…");
        Ok(())
    }

    pub(in crate::app) fn register_download_root_intent(
        &mut self,
        transfer_id: Uuid,
        conflict_batch: Option<Uuid>,
        remote_path: String,
        local_directory: PathBuf,
        filter_patterns: Vec<String>,
        expected_directory: bool,
    ) {
        if !self.transfer_intents.contains_key(&transfer_id) {
            self.transfer_intent_order.push_back(transfer_id);
        }
        self.transfer_intents.insert(
            transfer_id,
            SftpTransferIntent::DownloadRoot {
                transfer_id,
                conflict_batch,
                remote_path,
                local_directory,
                filter_patterns,
                expected_directory,
                completed_children: HashSet::new(),
            },
        );
        self.transfer_intent_revision = self.transfer_intent_revision.wrapping_add(1);
    }

    #[cfg(target_os = "macos")]
    pub(in crate::app) fn register_download_file_intent(
        &mut self,
        transfer_id: Uuid,
        remote_path: String,
        local_path: PathBuf,
        total_bytes: u64,
        replay_on_reconnect: bool,
    ) {
        if !self.transfer_intents.contains_key(&transfer_id) {
            self.transfer_intent_order.push_back(transfer_id);
        }
        self.transfer_intents.insert(
            transfer_id,
            SftpTransferIntent::DownloadFile {
                transfer_id,
                remote_path,
                local_path,
                total_bytes,
                replay_on_reconnect,
            },
        );
        self.transfer_intent_revision = self.transfer_intent_revision.wrapping_add(1);
    }

    pub(in crate::app) fn register_upload_intent(
        &mut self,
        transfer_id: Uuid,
        batch_id: Uuid,
        remote_path: String,
        local_path: PathBuf,
        total_bytes: u64,
        remote_directories: Vec<String>,
    ) {
        if !self.transfer_intents.contains_key(&transfer_id) {
            self.transfer_intent_order.push_back(transfer_id);
        }
        self.transfer_intents.insert(
            transfer_id,
            SftpTransferIntent::Upload {
                transfer_id,
                batch_id,
                remote_path,
                local_path,
                total_bytes,
                remote_directories,
            },
        );
        self.transfer_intent_revision = self.transfer_intent_revision.wrapping_add(1);
    }

    pub(in crate::app) fn offer_recovered_transfer(
        &mut self,
        recovery: ax_ssh::sftp::SftpRecovery,
    ) {
        let id = recovery.transfer_id;
        if self.transfer_intents.contains_key(&id) || self.transfers.iter().any(|row| row.id == id)
        {
            return;
        }
        let Some(parent) = recovery.local_path.parent().map(PathBuf::from) else {
            return;
        };
        let Some(name) = recovery.local_path.file_name() else {
            return;
        };
        if self
            .queue_transfer_event(
                id,
                name.to_string_lossy().into_owned(),
                recovery.total_bytes,
                recovery.upload,
                Some(recovery.local_path.clone()),
                Some(recovery.remote_path.clone()),
            )
            .is_err()
        {
            return;
        }
        if recovery.publication_uncertain {
            self.finish_transfer(
                id,
                SftpTransferPhase::Failed,
                "Publication was interrupted. Check the destination before retrying.".into(),
            );
            return;
        }
        let batch_id = Uuid::new_v4();
        if recovery.upload {
            self.register_upload_intent(
                id,
                batch_id,
                recovery.remote_path,
                recovery.local_path,
                recovery.total_bytes,
                Vec::new(),
            );
        } else {
            self.register_download_root_intent(
                id,
                Some(batch_id),
                recovery.remote_path,
                parent,
                Vec::new(),
                false,
            );
        }
        self.apply_transfer_control(id, true, self.transfers_paused);
        self.update_transfer_progress(id, recovery.offset, recovery.total_bytes);
        if let Some(row) = self.transfers.iter_mut().find(|row| row.id == id) {
            row.status = "Ready to resume".to_owned();
        }
        self.reconnect_replay_pending = true;
    }

    pub(in crate::app) fn continue_at_checkpoint(&mut self, id: Uuid, offset: u64, total: u64) {
        self.update_transfer_progress(id, offset, total);
        if let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id)
            && transfer.phase == transfer.direction.active_phase()
        {
            transfer.started_at = Some(Instant::now());
            transfer.progress_baseline = offset;
            transfer.bytes_per_second = 0;
            transfer.status = format!("Resumed at {offset} bytes");
        }
    }

    pub(in crate::app) fn remove_transfer_intent(&mut self, transfer_id: Uuid) {
        let removed = self.transfer_intents.remove(&transfer_id).is_some();
        self.transfer_intent_order.retain(|id| *id != transfer_id);
        self.directory_children.remove(&transfer_id);
        self.directory_children
            .retain(|_, root_id| *root_id != transfer_id);
        if removed {
            self.transfer_intent_revision = self.transfer_intent_revision.wrapping_add(1);
        }
    }

    fn mark_directory_child_completed(&mut self, transfer_id: Uuid) {
        let Some(root_id) = self.directory_children.get(&transfer_id).copied() else {
            return;
        };
        let remote_path = self
            .transfers
            .iter()
            .find(|transfer| transfer.id == transfer_id)
            .and_then(|transfer| transfer.remote_path.clone());
        let Some(remote_path) = remote_path else {
            return;
        };
        if let Some(SftpTransferIntent::DownloadRoot {
            completed_children, ..
        }) = self.transfer_intents.get_mut(&root_id)
        {
            completed_children.insert(remote_path);
            self.transfer_intent_revision = self.transfer_intent_revision.wrapping_add(1);
        }
    }

    pub(in crate::app) fn transfer_intents(&self) -> Vec<SftpTransferIntent> {
        self.transfer_intent_order
            .iter()
            .filter_map(|id| self.transfer_intents.get(id).cloned())
            .collect()
    }

    pub(in crate::app) fn transfer_intents_with_revision(&self) -> (u64, Vec<SftpTransferIntent>) {
        (self.transfer_intent_revision, self.transfer_intents())
    }

    pub(in crate::app) fn has_transfer_intent(&self, intent: &SftpTransferIntent) -> bool {
        let transfer_id = match intent {
            SftpTransferIntent::DownloadRoot { transfer_id, .. }
            | SftpTransferIntent::Upload { transfer_id, .. } => *transfer_id,
            #[cfg(target_os = "macos")]
            SftpTransferIntent::DownloadFile { transfer_id, .. } => *transfer_id,
        };
        self.transfer_intents
            .get(&transfer_id)
            .is_some_and(|current| current == intent)
    }

    pub(in crate::app) fn completed_directory_child_paths(&self, root_id: Uuid) -> HashSet<String> {
        let Some(SftpTransferIntent::DownloadRoot {
            completed_children, ..
        }) = self.transfer_intents.get(&root_id)
        else {
            return HashSet::new();
        };
        completed_children.clone()
    }

    pub(in crate::app) fn prepare_for_reconnect(&mut self) {
        self.shell_location = None;
        self.terminal_link_downloads.clear();
        self.reset_navigation();
        self.open = false;
        self.loading = false;
        self.pending_download_roots.clear();
        self.scanning_download_roots.clear();
        self.transfer_conflicts.clear();
        self.selected_transfers.clear();
        self.reconnect_replay_pending = true;
        #[cfg(target_os = "macos")]
        {
            let intent_count = self.transfer_intents.len();
            self.transfer_intents.retain(|_, intent| {
                !matches!(
                    intent,
                    SftpTransferIntent::DownloadFile {
                        replay_on_reconnect: false,
                        ..
                    }
                )
            });
            self.transfer_intent_order
                .retain(|id| self.transfer_intents.contains_key(id));
            if self.transfer_intents.len() != intent_count {
                self.transfer_intent_revision = self.transfer_intent_revision.wrapping_add(1);
            }
        }
        let intents = &self.transfer_intents;
        self.transfers
            .retain(|transfer| !transfer.phase.active() || intents.contains_key(&transfer.id));
        for transfer in &mut self.transfers {
            if transfer.phase.active() {
                let paused = self.transfers_paused
                    || matches!(
                        transfer.phase,
                        SftpTransferPhase::Paused | SftpTransferPhase::Pausing
                    );
                transfer.phase = if paused {
                    SftpTransferPhase::Paused
                } else {
                    SftpTransferPhase::Queued
                };
                transfer.downloaded_bytes = 0;
                transfer.bytes_per_second = 0;
                transfer.started_at = None;
                transfer.status = "Waiting for reconnection".to_owned();
                transfer.pause_previous = paused.then(|| {
                    (
                        SftpTransferPhase::Queued,
                        "Waiting for reconnection".to_owned(),
                    )
                });
                transfer.inherited_pause = self.transfers_paused;
                if paused {
                    transfer.status = "Paused".to_owned();
                }
            }
        }
        for intent in self.transfer_intents.values() {
            let SftpTransferIntent::DownloadRoot {
                transfer_id,
                expected_directory,
                ..
            } = intent
            else {
                continue;
            };
            self.pending_download_roots.insert(*transfer_id);
            if *expected_directory {
                self.scanning_download_roots.insert(*transfer_id);
            }
        }
    }

    pub(in crate::app) fn clear_transfer_intents(&mut self) {
        self.terminal_link_downloads.clear();
        self.submission_generation = self.submission_generation.wrapping_add(1);
        self.transfers_paused = false;
        if !self.transfer_intents.is_empty() {
            self.transfer_intent_revision = self.transfer_intent_revision.wrapping_add(1);
        }
        self.transfer_intents.clear();
        self.transfer_intent_order.clear();
        self.directory_children.clear();
        self.reconnect_replay_pending = false;
        self.transfers.clear();
        self.pending_download_roots.clear();
        self.scanning_download_roots.clear();
        self.transfer_conflicts.clear();
        self.selected_transfers.clear();
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn finish_download_root(
        &mut self,
        id: Uuid,
        discovered_files: usize,
        skipped_entries: usize,
        filtered_entries: usize,
        skipped_files: usize,
        failed_files: usize,
        cancelled: bool,
        message: Option<String>,
    ) {
        self.pending_download_roots.remove(&id);
        if !self.scanning_download_roots.remove(&id) {
            return;
        }
        let mut details = vec![format!("Scanned {discovered_files} files")];
        if failed_files > 0 {
            details.push(format!("{failed_files} failed"));
        }
        let skipped = skipped_entries
            .saturating_add(skipped_files)
            .saturating_add(filtered_entries);
        if skipped > 0 {
            details.push(format!("{skipped} skipped"));
        }
        if let Some(message) = message {
            details.push(message);
        } else if discovered_files == 0 && !cancelled && failed_files == 0 {
            details.push("No regular files were eligible for download".to_owned());
        }
        if cancelled {
            details.insert(0, "Cancelled".to_owned());
        }
        let status = details.join("; ");
        let phase = if cancelled {
            SftpTransferPhase::Cancelled
        } else if skipped_entries == 0
            && failed_files == 0
            && skipped > 0
            && skipped_files == discovered_files
        {
            SftpTransferPhase::Skipped
        } else if skipped_entries == 0 && failed_files == 0 {
            SftpTransferPhase::Completed
        } else {
            SftpTransferPhase::Failed
        };
        self.finish_transfer(id, phase, status);
    }

    pub(in crate::app) fn register_discovered_download_intent(
        &mut self,
        root_transfer_id: Uuid,
        transfer_id: Uuid,
    ) {
        if self.transfer_intents.contains_key(&root_transfer_id) {
            self.directory_children
                .insert(transfer_id, root_transfer_id);
        }
    }

    pub(in crate::app) fn fail_download_root(&mut self, id: Uuid, name: String, message: String) {
        self.pending_download_roots.remove(&id);
        self.scanning_download_roots.remove(&id);
        self.remove_transfer_intent(id);
        self.record_transfer_failure(id, name, message);
    }

    pub(in crate::app) fn set_transfer_status(&mut self, id: Uuid, status: &str) {
        if let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id) {
            if let Some((_, previous_status)) = transfer.pause_previous.as_mut() {
                *previous_status = status.to_owned();
            } else {
                transfer.status = status.to_owned();
            }
        }
    }

    fn queue_transfer_with_pause(
        &mut self,
        id: Uuid,
        name: String,
        total_bytes: u64,
        direction: SftpTransferDirection,
        local_path: Option<std::path::PathBuf>,
        remote_path: Option<String>,
    ) -> Result<()> {
        self.transfer_conflicts
            .retain(|conflict| conflict.transfer_id != id);
        if let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id) {
            if transfer.phase == SftpTransferPhase::Queued
                || (transfer.direction == SftpTransferDirection::Upload
                    && matches!(
                        transfer.phase,
                        SftpTransferPhase::AwaitingConflict | SftpTransferPhase::Uploading
                    ))
            {
                transfer.phase = SftpTransferPhase::Queued;
                transfer.status = "Queued".to_owned();
                transfer.name = name;
                transfer.total_bytes = total_bytes;
                if local_path.is_some() {
                    transfer.local_path = local_path;
                }
                if remote_path.is_some() {
                    transfer.remote_path = remote_path;
                }
            }
            return Ok(());
        }
        self.transfers.push_back(SftpTransferState {
            id,
            name,
            direction,
            phase: if self.transfers_paused {
                SftpTransferPhase::Paused
            } else {
                SftpTransferPhase::Queued
            },
            pausable: true,
            pause_previous: self
                .transfers_paused
                .then(|| (SftpTransferPhase::Queued, "Queued".to_owned())),
            inherited_pause: self.transfers_paused,
            downloaded_bytes: 0,
            total_bytes,
            bytes_per_second: 0,
            started_at: None,
            progress_baseline: 0,
            status: if self.transfers_paused {
                "Paused"
            } else {
                "Queued"
            }
            .to_owned(),
            local_path,
            remote_path,
        });
        Ok(())
    }

    pub(in crate::app) fn record_transfer_failure(
        &mut self,
        id: Uuid,
        name: String,
        message: String,
    ) {
        if self.transfers.iter().any(|transfer| transfer.id == id) {
            self.finish_transfer(id, SftpTransferPhase::Failed, message);
            return;
        }
        if self.queue_transfer(id, name, 0).is_ok() {
            self.finish_transfer(id, SftpTransferPhase::Failed, message);
        }
    }

    pub(in crate::app) fn start_transfer(
        &mut self,
        id: Uuid,
        remote_path: String,
        name: String,
        total_bytes: u64,
    ) {
        let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id) else {
            return;
        };
        if !matches!(
            transfer.phase,
            SftpTransferPhase::Queued
                | SftpTransferPhase::AwaitingConflict
                | SftpTransferPhase::Resuming
                | SftpTransferPhase::Pausing
                | SftpTransferPhase::Paused
        ) {
            return;
        }
        transfer.name = name;
        if !remote_path.is_empty() {
            transfer.remote_path = Some(remote_path);
        }
        if matches!(
            transfer.phase,
            SftpTransferPhase::Paused | SftpTransferPhase::Pausing
        ) {
            transfer.pause_previous = Some((
                transfer.direction.active_phase(),
                transfer.direction.active_status().to_owned(),
            ));
        } else {
            transfer.pause_previous = None;
            transfer.phase = transfer.direction.active_phase();
            transfer.status = transfer.direction.active_status().to_owned();
        }
        transfer.total_bytes = total_bytes;
        transfer.started_at = Some(Instant::now());
        transfer.progress_baseline = 0;
    }

    pub(in crate::app) fn record_transfer_conflict(&mut self, conflict: PendingSftpConflict) {
        let Some(transfer) = self
            .transfers
            .iter_mut()
            .find(|item| item.id == conflict.transfer_id)
        else {
            return;
        };
        if (transfer.direction == SftpTransferDirection::Upload) != conflict.upload
            || !matches!(
                transfer.phase,
                SftpTransferPhase::Queued
                    | SftpTransferPhase::Uploading
                    | SftpTransferPhase::Downloading
                    | SftpTransferPhase::Paused
                    | SftpTransferPhase::Pausing
                    | SftpTransferPhase::Resuming
            )
        {
            return;
        }
        if matches!(
            transfer.phase,
            SftpTransferPhase::Paused | SftpTransferPhase::Pausing
        ) {
            transfer.pause_previous = Some((
                SftpTransferPhase::AwaitingConflict,
                "Waiting for file conflict decision".to_owned(),
            ));
        } else {
            transfer.pause_previous = None;
            transfer.phase = SftpTransferPhase::AwaitingConflict;
            transfer.status = "Waiting for file conflict decision".to_owned();
        }
        self.transfer_conflicts.push_back(conflict);
    }

    pub(in crate::app) fn resolve_transfer_conflict(&mut self, id: Uuid, apply_to_batch: bool) {
        let batch_id = self
            .transfer_conflicts
            .iter()
            .find(|item| item.transfer_id == id)
            .map(|item| (item.batch_id, item.upload));
        let resolved = self
            .transfer_conflicts
            .iter()
            .filter(|item| {
                item.transfer_id == id
                    || (apply_to_batch && Some((item.batch_id, item.upload)) == batch_id)
            })
            .map(|item| item.transfer_id)
            .collect::<HashSet<_>>();
        self.transfer_conflicts
            .retain(|item| !resolved.contains(&item.transfer_id));
        for transfer in &mut self.transfers {
            if resolved.contains(&transfer.id) {
                if transfer.phase == SftpTransferPhase::AwaitingConflict {
                    transfer.phase = SftpTransferPhase::Queued;
                    transfer.status = "Queued".to_owned();
                } else if transfer
                    .pause_previous
                    .as_ref()
                    .is_some_and(|(phase, _)| *phase == SftpTransferPhase::AwaitingConflict)
                {
                    transfer.pause_previous =
                        Some((SftpTransferPhase::Queued, "Queued".to_owned()));
                }
            }
        }
    }

    pub(in crate::app) fn update_transfer_progress(
        &mut self,
        id: Uuid,
        downloaded_bytes: u64,
        total_bytes: u64,
    ) {
        let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id) else {
            return;
        };
        if transfer.phase != transfer.direction.active_phase()
            && !matches!(
                transfer.phase,
                SftpTransferPhase::Pausing
                    | SftpTransferPhase::Paused
                    | SftpTransferPhase::Resuming
            )
        {
            return;
        }
        let paused = matches!(
            transfer.phase,
            SftpTransferPhase::Pausing | SftpTransferPhase::Paused | SftpTransferPhase::Resuming
        );
        transfer.downloaded_bytes = downloaded_bytes.min(total_bytes);
        transfer.total_bytes = total_bytes;
        if paused {
            transfer.bytes_per_second = 0;
            return;
        }
        if let Some(started_at) = transfer.started_at {
            let elapsed = started_at.elapsed().as_secs_f64();
            if elapsed > 0.0 {
                transfer.bytes_per_second = (transfer
                    .downloaded_bytes
                    .saturating_sub(transfer.progress_baseline)
                    as f64
                    / elapsed)
                    .min(u64::MAX as f64) as u64;
            }
        }
        transfer.status = if total_bytes == 0 {
            transfer.direction.active_status().to_owned()
        } else {
            format!(
                "{:.0}%",
                100.0 * transfer.downloaded_bytes as f64 / total_bytes as f64
            )
        };
    }

    pub(in crate::app) fn finish_downloaded_transfer(
        &mut self,
        id: Uuid,
        total_bytes: u64,
        local_path: std::path::PathBuf,
    ) -> bool {
        let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id) else {
            return false;
        };
        if transfer.direction != SftpTransferDirection::Download
            || !matches!(
                transfer.phase,
                SftpTransferPhase::Downloading
                    | SftpTransferPhase::Pausing
                    | SftpTransferPhase::Paused
                    | SftpTransferPhase::Resuming
            )
        {
            return false;
        }
        transfer.phase = SftpTransferPhase::Completed;
        transfer.downloaded_bytes = total_bytes;
        transfer.total_bytes = total_bytes;
        transfer.bytes_per_second = 0;
        transfer.status = "Downloaded".to_owned();
        transfer.local_path = Some(local_path);
        self.mark_directory_child_completed(id);
        self.selected_transfers.remove(&id);
        self.remove_transfer_intent(id);
        true
    }

    pub(in crate::app) fn finish_uploaded_transfer(&mut self, id: Uuid) -> Option<String> {
        let refresh_path = self
            .transfers
            .iter()
            .find(|transfer| {
                transfer.id == id
                    && transfer.direction == SftpTransferDirection::Upload
                    && matches!(
                        transfer.phase,
                        SftpTransferPhase::Uploading
                            | SftpTransferPhase::Pausing
                            | SftpTransferPhase::Paused
                            | SftpTransferPhase::Resuming
                    )
            })
            .and_then(|transfer| transfer.remote_path.as_deref())
            .and_then(|path| self.visible_remote_directory_for_file(path));
        self.finish_transfer(id, SftpTransferPhase::Completed, "Uploaded".to_owned());
        refresh_path
    }

    pub(in crate::app) fn visible_remote_directory_for_file(&self, path: &str) -> Option<String> {
        if !self.open {
            return None;
        }
        let directory = remote_parent(path)?;
        (self.path == directory
            || (self.path == "/" && directory.starts_with('/'))
            || (!self.path.is_empty()
                && directory.starts_with(&format!("{}/", self.path.trim_end_matches('/')))))
        .then(|| self.path.clone())
    }

    pub(in crate::app) fn begin_refresh_after_remote_change(
        &mut self,
        directory: &str,
    ) -> Result<Option<(u64, String)>> {
        if !self.open || self.path != directory {
            return Ok(None);
        }
        if self.loading {
            self.pending_auto_refresh = Some(directory.to_owned());
            return Ok(None);
        }
        self.begin_navigation(SftpNavigation::Direct, Some(directory.to_owned()))
            .map(Some)
    }

    pub(in crate::app) fn begin_pending_auto_refresh(&mut self) -> Result<Option<(u64, String)>> {
        if self.loading {
            return Ok(None);
        }
        if !self.open {
            self.pending_auto_refresh = None;
            return Ok(None);
        }
        let Some(directory) = self.pending_auto_refresh.take() else {
            return Ok(None);
        };
        self.begin_refresh_after_remote_change(&directory)
    }

    pub(in crate::app) fn upload_directory(&self) -> Option<&str> {
        if !self.open || self.path.trim().is_empty() {
            return None;
        }
        if self
            .pending_navigation
            .as_ref()
            .is_some_and(|pending| pending.requested != self.path)
        {
            return None;
        }
        Some(self.path.as_str())
    }

    pub(in crate::app) fn completed_transfer_local_path(
        &self,
        id: Uuid,
    ) -> Option<std::path::PathBuf> {
        self.transfers
            .iter()
            .find(|transfer| transfer.id == id && !transfer.phase.active())
            .and_then(|transfer| transfer.local_path.clone())
    }

    pub(in crate::app) fn remove_finished_transfer(&mut self, id: Uuid) -> bool {
        let Some(index) = self
            .transfers
            .iter()
            .position(|transfer| transfer.id == id && !transfer.phase.active())
        else {
            return false;
        };
        self.transfers.remove(index);
        self.selected_transfers.remove(&id);
        true
    }

    pub(in crate::app) fn request_transfer_pause(&mut self, id: Uuid) -> bool {
        if !self.transfer_is_pausable(id) {
            return false;
        }
        if let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id) {
            transfer.pause_previous = Some((transfer.phase, transfer.status.clone()));
            transfer.phase = SftpTransferPhase::Pausing;
            transfer.status = "Pausing".to_owned();
        }
        true
    }

    pub(in crate::app) fn apply_transfer_control(
        &mut self,
        id: Uuid,
        paused: bool,
        inherited: bool,
    ) -> bool {
        let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id) else {
            return false;
        };
        if !transfer.phase.cancellable() {
            return false;
        }
        transfer.inherited_pause = inherited;
        if paused {
            if !matches!(
                transfer.phase,
                SftpTransferPhase::Paused
                    | SftpTransferPhase::Pausing
                    | SftpTransferPhase::Resuming
            ) {
                transfer.pause_previous = Some((transfer.phase, transfer.status.clone()));
            }
            transfer.phase = SftpTransferPhase::Paused;
            transfer.bytes_per_second = 0;
            if transfer.status != "Ready to resume" {
                transfer.status = "Paused".to_owned();
            }
        } else if matches!(
            transfer.phase,
            SftpTransferPhase::Paused | SftpTransferPhase::Pausing | SftpTransferPhase::Resuming
        ) {
            let (phase, status) = transfer
                .pause_previous
                .take()
                .unwrap_or((SftpTransferPhase::Queued, "Queued".to_owned()));
            transfer.phase = phase;
            transfer.status = status;
            transfer.started_at = Some(Instant::now());
        }
        true
    }

    #[cfg(test)]
    pub(in crate::app) fn pause_transfer(&mut self, id: Uuid) -> bool {
        let inherited = self
            .transfers
            .iter()
            .find(|transfer| transfer.id == id)
            .is_some_and(|transfer| transfer.inherited_pause);
        self.apply_transfer_control(id, true, inherited)
    }

    pub(in crate::app) fn request_transfer_resume(&mut self, id: Uuid) -> bool {
        if !self.transfer_is_resumable(id) {
            return false;
        }
        if let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id) {
            transfer.phase = SftpTransferPhase::Resuming;
            transfer.status = "Resuming".to_owned();
        }
        true
    }

    #[cfg(test)]
    pub(in crate::app) fn resume_transfer(
        &mut self,
        id: Uuid,
        downloaded_bytes: u64,
        total_bytes: u64,
    ) -> bool {
        // Legacy stream acknowledgements may race a newer Pause command.
        if !self
            .transfers
            .iter()
            .any(|transfer| transfer.id == id && transfer.phase == SftpTransferPhase::Resuming)
        {
            return false;
        }
        let changed = self.apply_transfer_control(id, false, false);
        self.update_transfer_progress(id, downloaded_bytes, total_bytes);
        changed
    }

    pub(in crate::app) fn request_transfer_cancel(&mut self, id: Uuid) -> bool {
        {
            let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id)
            else {
                return false;
            };
            if !transfer.phase.can_request_cancel() {
                return false;
            }
            transfer.phase = SftpTransferPhase::Cancelling;
            transfer.status = "Cancelling".to_owned();
        }
        self.remove_transfer_intent(id);
        true
    }

    pub(in crate::app) fn transfer_is_cancellable(&self, id: Uuid) -> bool {
        self.transfers
            .iter()
            .find(|transfer| transfer.id == id)
            .is_some_and(|transfer| transfer.phase.can_request_cancel())
    }

    pub(in crate::app) fn transfer_is_pausable(&self, id: Uuid) -> bool {
        self.transfers
            .iter()
            .find(|transfer| transfer.id == id)
            .is_some_and(|transfer| transfer.pausable && transfer.phase.pausable())
    }

    pub(in crate::app) fn transfer_is_resumable(&self, id: Uuid) -> bool {
        self.transfers
            .iter()
            .find(|transfer| transfer.id == id)
            .is_some_and(|transfer| {
                transfer.pausable
                    && !transfer.inherited_pause
                    && transfer.phase == SftpTransferPhase::Paused
            })
    }

    pub(in crate::app) fn toggle_transfer_selection(&mut self, id: Uuid, selected: bool) -> bool {
        if !self
            .transfers
            .iter()
            .any(|transfer| transfer.id == id && transfer.phase.active())
        {
            return false;
        }
        if selected {
            self.selected_transfers.insert(id);
        } else {
            self.selected_transfers.remove(&id);
        }
        true
    }

    pub(in crate::app) fn selected_transfer_ids(
        &self,
        predicate: impl Fn(SftpTransferPhase) -> bool,
    ) -> Vec<Uuid> {
        self.transfers
            .iter()
            .filter(|transfer| {
                self.selected_transfers.contains(&transfer.id) && predicate(transfer.phase)
            })
            .map(|transfer| transfer.id)
            .collect()
    }

    pub(in crate::app) fn selected_transfer_ids_for_active_page(&self) -> Vec<Uuid> {
        self.selected_transfer_ids(SftpTransferPhase::active)
    }

    pub(in crate::app) fn finish_transfer(
        &mut self,
        id: Uuid,
        phase: SftpTransferPhase,
        status: String,
    ) {
        self.pending_download_roots.remove(&id);
        self.scanning_download_roots.remove(&id);
        self.transfer_conflicts
            .retain(|conflict| conflict.transfer_id != id);
        let completed = {
            let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id)
            else {
                return;
            };
            let allowed = matches!(
                (transfer.phase, phase),
                (SftpTransferPhase::Queued, SftpTransferPhase::Completed)
                    | (SftpTransferPhase::Queued, SftpTransferPhase::Cancelled)
                    | (SftpTransferPhase::Queued, SftpTransferPhase::Failed)
                    | (SftpTransferPhase::Queued, SftpTransferPhase::Skipped)
                    | (
                        SftpTransferPhase::AwaitingConflict,
                        SftpTransferPhase::Cancelled
                    )
                    | (
                        SftpTransferPhase::AwaitingConflict,
                        SftpTransferPhase::Failed
                    )
                    | (SftpTransferPhase::Downloading, SftpTransferPhase::Cancelled)
                    | (SftpTransferPhase::Downloading, SftpTransferPhase::Failed)
                    | (SftpTransferPhase::Downloading, SftpTransferPhase::Skipped)
                    | (
                        SftpTransferPhase::AwaitingConflict,
                        SftpTransferPhase::Skipped
                    )
                    | (SftpTransferPhase::Pausing, SftpTransferPhase::Skipped)
                    | (SftpTransferPhase::Paused, SftpTransferPhase::Skipped)
                    | (SftpTransferPhase::Resuming, SftpTransferPhase::Skipped)
                    | (SftpTransferPhase::Uploading, SftpTransferPhase::Cancelled)
                    | (SftpTransferPhase::Uploading, SftpTransferPhase::Failed)
                    | (SftpTransferPhase::Uploading, SftpTransferPhase::Skipped)
                    | (SftpTransferPhase::Pausing, SftpTransferPhase::Cancelled)
                    | (SftpTransferPhase::Pausing, SftpTransferPhase::Failed)
                    | (SftpTransferPhase::Paused, SftpTransferPhase::Cancelled)
                    | (SftpTransferPhase::Paused, SftpTransferPhase::Failed)
                    | (SftpTransferPhase::Resuming, SftpTransferPhase::Cancelled)
                    | (SftpTransferPhase::Resuming, SftpTransferPhase::Failed)
                    | (SftpTransferPhase::Cancelling, SftpTransferPhase::Cancelled)
                    | (SftpTransferPhase::Cancelling, SftpTransferPhase::Failed)
                    | (SftpTransferPhase::Downloading, SftpTransferPhase::Completed)
                    | (SftpTransferPhase::Uploading, SftpTransferPhase::Completed)
                    | (SftpTransferPhase::Pausing, SftpTransferPhase::Completed)
                    | (SftpTransferPhase::Paused, SftpTransferPhase::Completed)
                    | (SftpTransferPhase::Resuming, SftpTransferPhase::Completed)
            );
            if !allowed {
                return;
            }
            transfer.phase = phase;
            if phase == SftpTransferPhase::Completed {
                transfer.downloaded_bytes = transfer.total_bytes;
            }
            transfer.status = status;
            !transfer.phase.active()
                && matches!(
                    phase,
                    SftpTransferPhase::Completed | SftpTransferPhase::Skipped
                )
        };
        if completed {
            self.mark_directory_child_completed(id);
        }
        if !self
            .transfers
            .iter()
            .any(|transfer| transfer.id == id && transfer.phase.active())
        {
            self.selected_transfers.remove(&id);
            self.remove_transfer_intent(id);
        }
    }

    pub(in crate::app) fn defer_recoverable_failure(&mut self, id: Uuid, message: String) {
        self.pending_download_roots.remove(&id);
        self.scanning_download_roots.remove(&id);
        if let Some(transfer) = self.transfers.iter_mut().find(|transfer| transfer.id == id) {
            let paused = self.transfers_paused
                || matches!(
                    transfer.phase,
                    SftpTransferPhase::Paused | SftpTransferPhase::Pausing
                );
            transfer.phase = if paused {
                SftpTransferPhase::Paused
            } else {
                SftpTransferPhase::Queued
            };
            transfer.downloaded_bytes = 0;
            transfer.bytes_per_second = 0;
            transfer.started_at = None;
            let status = format!("Waiting for reconnection: {message}");
            transfer.pause_previous = paused.then(|| (SftpTransferPhase::Queued, status.clone()));
            transfer.status = if paused { "Paused".to_owned() } else { status };
        }
    }

    pub(in crate::app) fn begin_navigation(
        &mut self,
        kind: SftpNavigation,
        path: Option<String>,
    ) -> Result<(u64, String)> {
        if self.loading {
            anyhow::bail!("SFTP directory request already in progress");
        }
        let requested = match kind {
            SftpNavigation::Direct => super::super::sftp_paths::remote_directory_input(
                path.context("SFTP directory path is missing")?.trim(),
                &self.path,
                &self.home,
            ),
            SftpNavigation::Back => self
                .back_history
                .back()
                .cloned()
                .context("no previous SFTP directory")?,
            SftpNavigation::Forward => self
                .forward_history
                .back()
                .cloned()
                .context("no next SFTP directory")?,
            SftpNavigation::Up => {
                remote_directory_parent(&self.path).context("SFTP directory has no parent")?
            }
        };
        if requested.is_empty() {
            anyhow::bail!("SFTP directory path is empty");
        }
        self.pending_navigation = Some(PendingSftpNavigation {
            kind,
            from: self.path.clone(),
            requested: requested.clone(),
        });
        self.loading = true;
        self.request_id = self.request_id.wrapping_add(1);
        if self.request_id == 0 {
            self.request_id = 1;
        }
        self.status = "Loading directory...".to_owned();
        Ok((self.request_id, requested))
    }

    pub(in crate::app) fn begin_load_more(&mut self) -> Result<u64> {
        if self.loading {
            anyhow::bail!("SFTP directory request already in progress");
        }
        if !self.has_more {
            anyhow::bail!("SFTP directory has no additional page");
        }
        self.loading = true;
        self.request_id = self.request_id.wrapping_add(1).max(1);
        self.status = "Loading more files...".to_owned();
        Ok(self.request_id)
    }

    pub(in crate::app) fn cancel_navigation(&mut self) {
        self.pending_navigation = None;
        self.loading = false;
    }

    pub(in crate::app) fn accepts_request(&self, request_id: Option<u64>) -> bool {
        request_id.is_none_or(|request_id| request_id == self.request_id)
    }

    pub(in crate::app) fn reset_navigation(&mut self) {
        self.request_id = self.request_id.wrapping_add(1).max(1);
        self.path.clear();
        self.entries = Arc::default();
        self.has_more = false;
        self.truncated = false;
        self.selected = Arc::default();
        self.external_edits = super::super::remote_edit::RemoteEdits::default();
        self.rename_name.clear();
        self.back_history.clear();
        self.forward_history.clear();
        self.pending_navigation = None;
        self.pending_auto_refresh = None;
    }

    pub(in crate::app) fn complete_navigation(&mut self, path: String) {
        complete_directory_history(
            self.pending_navigation.take(),
            &path,
            &mut self.back_history,
            &mut self.forward_history,
        );
        self.loading = false;
        self.path = path;
    }

    pub(in crate::app) fn apply_entries(&mut self, mut entries: Vec<SftpEntry>, append: bool) {
        sort_remote_entries(&mut entries, self.sort);
        if append && !self.entries.is_empty() {
            if entries.is_empty() {
                return;
            }
            let previous = Arc::unwrap_or_clone(std::mem::take(&mut self.entries));
            let mut merged = Vec::with_capacity(previous.len() + entries.len());
            let names = FoldedNames::new(previous.iter().chain(&entries).map(|e| e.name.as_str()));
            let mut incoming = entries.into_iter().peekable();
            for entry in previous {
                while let Some(next) =
                    incoming.next_if(|next| remote_order(next, &entry, self.sort, &names).is_lt())
                {
                    merged.push(next);
                }
                merged.push(entry);
            }
            merged.extend(incoming);
            entries = merged;
        } else {
            retain_selection(
                &mut self.selected,
                entries.iter().map(|entry| entry.path.as_str()),
            );
        }
        self.entries = Arc::new(entries);
    }

    pub(in crate::app) fn toggle_selection(&mut self, path: &str, selected: bool) -> bool {
        if !self.entries.iter().any(|entry| entry.path == path) {
            return false;
        }
        if selected {
            Arc::make_mut(&mut self.selected).insert(path.to_owned());
        } else {
            Arc::make_mut(&mut self.selected).remove(path);
        }
        self.rename_name = if self.selected_count() == 1 {
            self.entries
                .iter()
                .find(|entry| self.selected.contains(&entry.path))
                .map(|entry| entry.name.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };
        true
    }

    pub(in crate::app) fn select_all(&mut self, selected: bool) {
        if selected {
            self.selected = Arc::new(
                self.entries
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect(),
            );
        } else {
            self.selected = Arc::default();
        }
        self.rename_name = if self.selected_count() == 1 {
            self.entries
                .first()
                .map(|entry| entry.name.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };
    }

    pub(in crate::app) fn selected_count(&self) -> usize {
        self.selected.len()
    }

    pub(in crate::app) fn all_selected(&self) -> bool {
        !self.entries.is_empty() && self.selected_count() == self.entries.len()
    }

    pub(in crate::app) fn reset(&mut self) {
        let mut local = std::mem::take(&mut self.local);
        local.request_id = local.request_id.wrapping_add(1).max(1);
        local.pending_navigation = None;
        local.pending_auto_refresh = None;
        if local.loading {
            local.loading = false;
            if local.loaded {
                local.update_status();
            } else {
                local.status = "Local directory not loaded".to_owned();
            }
        }
        let generation = self.submission_generation.wrapping_add(1);
        *self = Self::default();
        self.submission_generation = generation;
        self.local = local;
    }
}

fn complete_directory_history(
    pending: Option<PendingSftpNavigation>,
    path: &str,
    back_history: &mut VecDeque<String>,
    forward_history: &mut VecDeque<String>,
) {
    if let Some(pending) = pending {
        match pending.kind {
            SftpNavigation::Direct | SftpNavigation::Up if pending.from != path => {
                push_sftp_history(back_history, pending.from);
                forward_history.clear();
            }
            SftpNavigation::Back => {
                if back_history
                    .back()
                    .is_some_and(|candidate| candidate == &pending.requested)
                {
                    back_history.pop_back();
                    push_sftp_history(forward_history, pending.from);
                }
            }
            SftpNavigation::Forward => {
                if forward_history
                    .back()
                    .is_some_and(|candidate| candidate == &pending.requested)
                {
                    forward_history.pop_back();
                    push_sftp_history(back_history, pending.from);
                }
            }
            SftpNavigation::Direct | SftpNavigation::Up => {}
        }
    }
}

fn push_sftp_history(history: &mut VecDeque<String>, path: String) {
    if path.is_empty() || history.back().is_some_and(|current| current == &path) {
        return;
    }
    if history.len() >= SFTP_HISTORY_LIMIT {
        history.pop_front();
    }
    history.push_back(path);
}

fn remote_directory_parent(path: &str) -> Option<String> {
    if !path.starts_with('/') {
        return None;
    }
    remote_parent(path.trim_end_matches('/')).map(str::to_owned)
}

fn local_directory_parent(path: &str) -> Option<String> {
    std::path::Path::new(path)
        .parent()
        .filter(|parent| parent.is_absolute())
        .map(|parent| parent.to_string_lossy().into_owned())
}

impl LocalDirectoryState {
    pub(in crate::app) fn mark_watcher_running(&mut self) -> bool {
        if self.watcher_running || !self.loaded {
            return false;
        }
        self.watcher_running = true;
        true
    }

    pub(in crate::app) fn mark_watcher_stopped(&mut self) {
        self.watcher_running = false;
    }

    pub(in crate::app) fn begin_refresh_after_download(
        &mut self,
        path: &std::path::Path,
    ) -> Result<Option<(u64, String)>> {
        if (!self.loaded && !self.loading)
            || self.path.is_empty()
            || !path.starts_with(std::path::Path::new(&self.path))
        {
            return Ok(None);
        }
        let directory = self.path.clone();
        self.begin_refresh_after_local_change(&directory)
    }

    pub(in crate::app) fn begin_refresh_after_local_change(
        &mut self,
        directory: &str,
    ) -> Result<Option<(u64, String)>> {
        if (!self.loaded && !self.loading) || self.path != directory {
            return Ok(None);
        }
        if self.loading {
            self.pending_auto_refresh = Some(directory.to_owned());
            return Ok(None);
        }
        self.begin_navigation(SftpNavigation::Direct, Some(directory.to_owned()))
            .map(Some)
    }

    pub(in crate::app) fn begin_pending_auto_refresh(&mut self) -> Result<Option<(u64, String)>> {
        if self.loading {
            return Ok(None);
        }
        let Some(directory) = self.pending_auto_refresh.take() else {
            return Ok(None);
        };
        if self.path != directory {
            return Ok(None);
        }
        self.begin_navigation(SftpNavigation::Direct, Some(directory))
            .map(Some)
    }

    pub(in crate::app) fn begin_navigation(
        &mut self,
        kind: SftpNavigation,
        path: Option<String>,
    ) -> Result<(u64, String)> {
        if self.loading {
            anyhow::bail!("local directory request already in progress");
        }
        let requested = match kind {
            SftpNavigation::Direct => path
                .context("local directory path is missing")?
                .trim()
                .to_owned(),
            SftpNavigation::Back => self
                .back_history
                .back()
                .cloned()
                .context("no previous local directory")?,
            SftpNavigation::Forward => self
                .forward_history
                .back()
                .cloned()
                .context("no next local directory")?,
            SftpNavigation::Up => {
                local_directory_parent(&self.path).context("local directory has no parent")?
            }
        };
        if requested.is_empty() {
            anyhow::bail!("local directory path is empty");
        }
        self.pending_navigation = Some(PendingSftpNavigation {
            kind,
            from: self.path.clone(),
            requested: requested.clone(),
        });
        self.request_id = self.request_id.wrapping_add(1);
        self.loading = true;
        self.status = "Loading local directory...".to_owned();
        Ok((self.request_id, requested))
    }

    pub(in crate::app) fn complete(
        &mut self,
        path: String,
        entries: Vec<LocalDirectoryEntry>,
        truncated: bool,
        skipped_entries: usize,
    ) {
        complete_directory_history(
            self.pending_navigation.take(),
            &path,
            &mut self.back_history,
            &mut self.forward_history,
        );
        if self.path != path {
            self.selected = Arc::default();
        }
        self.loading = false;
        self.loaded = true;
        self.path = path;
        self.entries = Arc::new(entries);
        self.pending_entries.clear();
        self.truncated = truncated;
        self.skipped_entries = skipped_entries;
        self.resort();
        retain_selection(
            &mut self.selected,
            self.entries.iter().map(|entry| entry.path.as_str()),
        );
    }

    pub(in crate::app) fn load_more(&mut self) -> bool {
        if self.loading || self.pending_entries.is_empty() {
            return false;
        }
        let entries = Arc::make_mut(&mut self.entries);
        for _ in 0..LOCAL_DIRECTORY_PAGE_SIZE {
            let Some(entry) = self.pending_entries.pop_front() else {
                break;
            };
            entries.push(entry);
        }
        self.has_more = !self.pending_entries.is_empty();
        self.update_status();
        true
    }

    fn resort(&mut self) {
        let entries = Arc::make_mut(&mut self.entries);
        entries.extend(self.pending_entries.drain(..));
        sort_local_entries(entries, self.sort);
        self.has_more = false;
        self.update_status();
    }

    fn update_status(&mut self) {
        self.status = if self.has_more {
            format!("{} items shown", self.entries.len())
        } else if self.truncated && self.skipped_entries > 0 {
            format!(
                "{} items ({} unavailable; text budget reached)",
                self.entries.len(),
                self.skipped_entries
            )
        } else if self.truncated {
            "Local directory text budget reached".to_owned()
        } else if self.skipped_entries > 0 {
            format!(
                "{} items ({} unavailable)",
                self.entries.len(),
                self.skipped_entries
            )
        } else {
            format!("{} items", self.entries.len())
        };
    }

    pub(in crate::app) fn fail(&mut self, message: String) {
        self.pending_navigation = None;
        self.loading = false;
        self.status = message;
    }

    pub(in crate::app) fn upload_selection_ready(&self) -> bool {
        self.loaded
            && self
                .pending_navigation
                .as_ref()
                .is_none_or(|pending| pending.requested == self.path)
    }

    pub(in crate::app) fn toggle_selection(&mut self, path: &str, selected: bool) -> bool {
        if !self.entries.iter().any(|entry| entry.path == path) {
            return false;
        }
        if selected {
            Arc::make_mut(&mut self.selected).insert(path.to_owned());
        } else {
            Arc::make_mut(&mut self.selected).remove(path);
        }
        true
    }

    pub(in crate::app) fn select_all(&mut self, selected: bool) {
        if selected {
            self.selected = Arc::new(
                self.entries
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect(),
            );
        } else {
            self.selected = Arc::default();
        }
    }

    fn selected_count(&self) -> usize {
        self.selected.len()
    }

    fn all_selected(&self) -> bool {
        !self.entries.is_empty() && self.selected_count() == self.entries.len()
    }

    pub(in crate::app) fn snapshot(&self) -> LocalDirectorySnapshot {
        LocalDirectorySnapshot {
            loaded: self.loaded,
            loading: self.loading,
            upload_selection_ready: self.upload_selection_ready(),
            path: self.path.clone(),
            entries: self.entries.clone(),
            sort: self.sort,
            has_more: self.has_more,
            truncated: self.truncated,
            status: self.status.clone(),
            can_go_back: !self.loading && !self.back_history.is_empty(),
            can_go_forward: !self.loading && !self.forward_history.is_empty(),
            can_go_up: !self.loading && local_directory_parent(&self.path).is_some(),
            selected_count: self.selected_count(),
            all_selected: self.all_selected(),
            selected: self.selected.clone(),
        }
    }
}

// Toggle and select-all only add listed paths. Reconcile once on replacement.
fn retain_selection<'a>(selected: &mut Arc<HashSet<String>>, paths: impl Iterator<Item = &'a str>) {
    if !selected.is_empty() {
        let present: HashSet<_> = paths.collect();
        if !selected.iter().all(|path| present.contains(path.as_str())) {
            Arc::make_mut(selected).retain(|path| present.contains(path.as_str()));
        }
    }
}

fn sort_remote_entries(entries: &mut [SftpEntry], sort: SftpSortState) {
    let names = FoldedNames::new(entries.iter().map(|e| e.name.as_str()));
    entries.sort_by(|left, right| remote_order(left, right, sort, &names));
}

fn remote_order(
    left: &SftpEntry,
    right: &SftpEntry,
    sort: SftpSortState,
    names: &FoldedNames,
) -> std::cmp::Ordering {
    let ordering = match sort.column {
        SftpSortColumn::Name => names.compare(&left.name, &right.name, sort.descending),
        SftpSortColumn::Size => compare_numeric(left.size, right.size, sort.descending),
        SftpSortColumn::Modified => {
            compare_optional_numeric(left.modified, right.modified, sort.descending)
        }
    };
    ordering
        .then_with(|| names.compare(&left.name, &right.name, false))
        .then_with(|| left.path.cmp(&right.path))
}

fn sort_local_entries(entries: &mut [LocalDirectoryEntry], sort: SftpSortState) {
    let names = FoldedNames::new(entries.iter().map(|e| e.name.as_str()));
    entries.sort_by(|left, right| {
        let ordering = match sort.column {
            SftpSortColumn::Name => names.compare(&left.name, &right.name, sort.descending),
            SftpSortColumn::Size => compare_numeric(left.size, right.size, sort.descending),
            SftpSortColumn::Modified => {
                compare_optional_time(left.modified, right.modified, sort.descending)
            }
        };
        ordering
            .then_with(|| names.compare(&left.name, &right.name, false))
            .then_with(|| left.path.cmp(&right.path))
    });
}

struct FoldedNames(HashMap<String, String>);
impl FoldedNames {
    fn new<'a>(names: impl Iterator<Item = &'a str>) -> Self {
        Self(
            names
                .filter(|name| !name.is_ascii())
                .map(|name| (name.to_owned(), name.to_lowercase()))
                .collect(),
        )
    }
    fn key<'a>(&'a self, name: &'a str) -> &'a str {
        if name.is_ascii() {
            name
        } else {
            self.0.get(name).map_or(name, String::as_str)
        }
    }
    fn compare(&self, left: &str, right: &str, descending: bool) -> std::cmp::Ordering {
        let ordering = self
            .key(left)
            .bytes()
            .map(|b| b.to_ascii_lowercase())
            .cmp(self.key(right).bytes().map(|b| b.to_ascii_lowercase()));
        if descending {
            ordering.reverse()
        } else {
            ordering
        }
    }
}

fn compare_numeric(left: u64, right: u64, descending: bool) -> std::cmp::Ordering {
    let ordering = left.cmp(&right);
    if descending {
        ordering.reverse()
    } else {
        ordering
    }
}

fn compare_optional_numeric(
    left: Option<u32>,
    right: Option<u32>,
    descending: bool,
) -> std::cmp::Ordering {
    match (left, right) {
        (Some(left), Some(right)) => compare_numeric(left as u64, right as u64, descending),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

fn compare_optional_time(
    left: Option<std::time::SystemTime>,
    right: Option<std::time::SystemTime>,
    descending: bool,
) -> std::cmp::Ordering {
    match (left, right) {
        (Some(left), Some(right)) => {
            let ordering = left.cmp(&right);
            if descending {
                ordering.reverse()
            } else {
                ordering
            }
        }
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

impl SftpTransferPhase {
    pub(in crate::app) fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::AwaitingConflict => "awaiting-conflict",
            Self::Skipped => "skipped",
            Self::Downloading => "downloading",
            Self::Uploading => "uploading",
            Self::Pausing => "pausing",
            Self::Paused => "paused",
            Self::Resuming => "resuming",
            Self::Cancelling => "cancelling",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    pub(in crate::app) fn cancellable(self) -> bool {
        matches!(
            self,
            Self::Queued
                | Self::AwaitingConflict
                | Self::Downloading
                | Self::Uploading
                | Self::Pausing
                | Self::Paused
                | Self::Resuming
        )
    }

    pub(in crate::app) fn pausable(self) -> bool {
        matches!(self, Self::Queued | Self::Downloading | Self::Uploading)
    }

    pub(in crate::app) fn resumable(self) -> bool {
        self == Self::Paused
    }

    pub(in crate::app) fn active(self) -> bool {
        matches!(
            self,
            Self::Queued
                | Self::AwaitingConflict
                | Self::Downloading
                | Self::Uploading
                | Self::Pausing
                | Self::Paused
                | Self::Resuming
                | Self::Cancelling
        )
    }

    fn can_request_cancel(self) -> bool {
        matches!(
            self,
            Self::Queued
                | Self::AwaitingConflict
                | Self::Downloading
                | Self::Uploading
                | Self::Pausing
                | Self::Paused
                | Self::Resuming
        )
    }
}

impl SftpTransferDirection {
    fn active_phase(self) -> SftpTransferPhase {
        match self {
            Self::Download => SftpTransferPhase::Downloading,
            Self::Upload => SftpTransferPhase::Uploading,
        }
    }

    fn active_status(self) -> &'static str {
        match self {
            Self::Download => "Downloading",
            Self::Upload => "Uploading",
        }
    }

    pub(in crate::app) fn as_str(self) -> &'static str {
        match self {
            Self::Download => "Download",
            Self::Upload => "Upload",
        }
    }
}

impl SftpTransferState {
    fn snapshot(&self, selected: bool) -> SftpTransferSnapshot {
        SftpTransferSnapshot {
            id: self.id,
            name: self.name.clone(),
            direction: self.direction,
            phase: self.phase,
            pausable: self.pausable,
            inherited_pause: self.inherited_pause,
            downloaded_bytes: self.downloaded_bytes,
            total_bytes: self.total_bytes,
            bytes_per_second: self.bytes_per_second,
            status: self.status.clone(),
            selected,
            has_local_path: self.local_path.is_some(),
            local_path: self.local_path.clone(),
            remote_path: self.remote_path.clone(),
        }
    }
}

fn remote_parent(path: &str) -> Option<&str> {
    let (parent, name) = path.rsplit_once('/')?;
    if name.is_empty() {
        return None;
    }
    Some(if parent.is_empty() { "/" } else { parent })
}
