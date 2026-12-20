use super::*;
use tokio::task::JoinHandle;

fn update_latency_foreground(
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
    profile_id: Uuid,
    attempt_id: Uuid,
) {
    let foreground =
        global_window_router().is_some_and(|router| router.latency_probe_is_foreground(tab_id));
    mutate_terminal_attempt(state, tab_id, profile_id, attempt_id, |terminal| {
        if let Some(state::TerminalWorker::Ssh(worker)) = &terminal.worker {
            worker.set_latency_foreground(foreground);
        }
    });
}

fn persist_system_detection(
    runtime: &Handle,
    state: Arc<Mutex<AppState>>,
    ui: slint::Weak<AppWindow>,
    profile_id: Uuid,
    system: ax_ssh::config::SystemDetection,
) {
    let persistence = match state.lock() {
        Ok(app) => app.persistence_coordinator.clone(),
        Err(_) => return,
    };
    runtime.spawn(async move {
        for _ in 0..300 {
            let guard = persistence.gate.lock().await;
            let state_for_save = state.clone();
            let system_for_save = system.clone();
            let result = tokio::task::spawn_blocking(move || {
                state_for_save
                    .lock()
                    .map_err(|_| anyhow::anyhow!("state lock poisoned"))?
                    .save_system_detection(profile_id, &system_for_save)
            })
            .await;
            drop(guard);
            match result {
                Ok(Ok(true)) => {
                    refresh_session_models(&ui, &state);
                    return;
                }
                Ok(Ok(false)) => tokio::time::sleep(Duration::from_millis(100)).await,
                Ok(Err(error)) => {
                    warn!(%error, %profile_id, "could not persist system icon discovery");
                    set_status(&ui, &format!("Cannot save system icon: {error}"));
                    return;
                }
                Err(error) => {
                    warn!(%error, "system icon persistence task failed");
                    return;
                }
            }
        }
        warn!(%profile_id, "system icon persistence deferred beyond 30 seconds");
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_session_monitor(
    runtime: &Handle,
    state: Arc<Mutex<AppState>>,
    ui: slint::Weak<AppWindow>,
    tab_id: Uuid,
    profile: SessionProfile,
    attempt_id: Uuid,
    mut events: mpsc::Receiver<SshSessionEvent>,
    mut credential_to_store: Option<PendingCredentialStore>,
    used_stored_credential: bool,
    target: ConnectionTarget,
) -> Option<JoinHandle<()>> {
    let Some(ssh) = profile.ssh().cloned() else {
        error!(session_id = %profile.id, "SSH monitor received a non-SSH profile");
        return None;
    };
    let runtime_for_monitor = runtime.clone();
    Some(runtime.spawn(async move {
        #[cfg(target_os = "macos")]
        let mut promise_attempt = super::macos_file_drag::FilePromiseAttemptGuard::new(tab_id, attempt_id);
        let mut terminal_event = false;
        let mut presentation =
            crate::app::terminal_presentation::TerminalPresentation::new();
        let mut route_changes = global_window_router().map(|router| router.subscribe_terminal_presentation_changes());
        update_latency_foreground(&state, tab_id, profile.id, attempt_id);
        loop {
            let event = if let Some(event) = presentation.try_recv_before_present(&mut events).await {
                event
            } else {
                tokio::select! {
                    biased;
                    ready = presentation.wait_until_ready(tab_id), if presentation.has_pending_output() => {
                        if prepare_terminal_output_snapshot(&state, tab_id) {
                            if let Some(received_at) = ready.output_received_at {
                                dispatch_terminal_output_snapshot(&ui, &state, tab_id, received_at);
                            } else {
                                dispatch_terminal_snapshot(&ui, &state, tab_id);
                            }
                        }
                        continue;
                    }
                    changed = async {
                        match route_changes.as_mut() {
                            Some(rx) => rx.changed().await,
                            None => std::future::pending().await,
                        }
                    } => {
                        if changed.is_err() { route_changes = None; }
                        else { update_latency_foreground(&state, tab_id, profile.id, attempt_id); }
                        continue;
                    }
                    event = events.recv() => {
                        let Some(event) = event else {
                            break;
                        };
                        event
                    }
                }
            };
            match event {
                SshSessionEvent::Authenticated => {
                    if session_attempt_is_active(&state, tab_id, profile.id, attempt_id)
                        && let Some(credential) = credential_to_store.take()
                    {
                        persist_authenticated_credential(
                            &runtime_for_monitor,
                            state.clone(),
                            ui.clone(),
                            tab_id,
                            profile.id,
                            attempt_id,
                            credential,
                        );
                    }
                }
                SshSessionEvent::SftpRecovery(recoveries) => {
                    mutate_terminal_attempt(&state, tab_id, profile.id, attempt_id, |terminal| {
                        for recovery in recoveries {
                            terminal.sftp.offer_recovered_transfer(recovery);
                        }
                    });
                }
                SshSessionEvent::Connected => {
                    let Some(active) = mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| {
                            terminal.connection_latency = Default::default();
                            terminal.connected = true;
                            terminal.worker_running = true;
                            let generation = terminal.reconnect_generation();
                            terminal.mark_reconnect_connected(generation);
                            terminal.status = format!("Connected to {}", profile_endpoint(&profile));
                            if let Err(error) = advance_shell_location(terminal) { terminal.sftp.status = error.to_string(); }
                        },
                    ) else {
                        continue;
                    };
                    if let Ok(app) = state.lock()
                        && let Some(TerminalWorker::Ssh(worker)) = app
                            .terminal(tab_id)
                            .filter(|terminal| terminal.ssh_route() == Some((profile.id, Some(attempt_id))))
                            .and_then(|terminal| terminal.worker.as_ref())
                        && let Some(ssh) = app.sessions.sessions.iter()
                            .find(|saved| saved.id == profile.id)
                            .and_then(SessionProfile::ssh)
                    {
                        for preset in ssh.forwarding_history.iter().filter(|preset| preset.enabled) {
                            let requested = super::ssh_tools::parse_forwarding_preset(preset)
                                .and_then(|rule| worker.request_tool(ax_ssh::ssh::SshTool::EnsureForward(rule)));
                            if let Err(error) = requested {
                                warn!(%error, "could not auto-start enabled forwarding rule");
                            }
                        }
                    }
                    if let Ok(mut app) = state.lock() {
                        app.request_system_detection(&profile, tab_id, attempt_id);
                    }
                    update_latency_foreground(&state, tab_id, profile.id, attempt_id);
                    info!(tab_id = %tab_id, session_id = %profile.id, "SSH worker reported connected");
                    if active {
                        dispatch_active_snapshot(&ui, &state);
                    }
                    refresh_workspace(&ui, &state);
                    if target == ConnectionTarget::Sftp {
                        runtime_for_monitor.spawn(super::sftp_bridge::requeue_transfer_intents(
                            state.clone(),
                            tab_id,
                            profile.id,
                            attempt_id,
                        ));
                    }
                    if let Some(credential) = credential_to_store.take() {
                        persist_authenticated_credential(
                            &runtime_for_monitor,
                            state.clone(),
                            ui.clone(),
                            tab_id,
                            profile.id,
                            attempt_id,
                            credential,
                        );
                    }
                }
                SshSessionEvent::LatencyMeasured { .. }
                | SshSessionEvent::LatencyTimedOut
                | SshSessionEvent::LatencyExpired
                | SshSessionEvent::LatencyUnavailable => {
                    if mutate_terminal_attempt(&state, tab_id, profile.id, attempt_id, |terminal| {
                        match event {
                            SshSessionEvent::LatencyMeasured { round_trip, measured_at } =>
                                terminal.connection_latency.record_sample(round_trip, measured_at),
                            SshSessionEvent::LatencyTimedOut => terminal.connection_latency.record_timeout(),
                            SshSessionEvent::LatencyExpired => terminal.connection_latency.expire(),
                            SshSessionEvent::LatencyUnavailable => terminal.connection_latency.unavailable(),
                            _ => (),
                        }
                    }).is_some() {
                        view::refresh_workspace_tabs(&ui, &state);
                    }
                }
                SshSessionEvent::SystemRelease(release) => {
                    let system = state.lock().ok().and_then(|mut app| {
                        app.accept_system_detection(&profile, tab_id, attempt_id, release.as_deref())
                    });
                    let Some(system) = system else { continue; };
                    persist_system_detection(&runtime_for_monitor, state.clone(), ui.clone(), profile.id, system);
                    let Some(active) = mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| {
                            terminal.system_release = release.clone();
                            if let Some(release) = release.as_deref() {
                                terminal.status = format!(
                                    "Connected to {} · {release}",
                                    profile_endpoint(&profile)
                                );
                            }
                        },
                    ) else {
                        continue;
                    };
                    if active {
                        dispatch_active_snapshot(&ui, &state);
                    }
                    refresh_session_models(&ui, &state);
                    refresh_workspace(&ui, &state);
                }
                SshSessionEvent::Output(output) => {
                    let data = &output.data;
                    super::diagnostics::log_terminal_output_chunk(
                        "ssh",
                        data.len(),
                        output.received_at,
                    );
                    let mut response_error = None;
                    let mut presentation_hold = None;
                    let mut output_effects = TerminalOutputEffects::default();
                    if mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| {
                            match process_terminal_output(terminal, data) {
                                Ok(effects) => {
                                    presentation_hold = effects.presentation_hold;
                                    output_effects = effects;
                                }
                                Err(error) => response_error = Some(error),
                            }
                        },
                    )
                    .is_some()
                        && !data.is_empty()
                    {
                        presentation.record_output(Some(output.received_at), presentation_hold);
                    }
                    apply_terminal_output_effects(&state, &ui, tab_id, output_effects);
                    if let Some(error) = response_error {
                        warn!(
                            tab_id = %tab_id,
                            session_id = %profile.id,
                            %error,
                            "failed to send SSH terminal protocol response"
                        );
                    }
                }
                SshSessionEvent::Sftp(event) => {
                    let icon_keys = match &event {
                        SftpBrowserEvent::DirectoryPage { entries, .. } => sftp_icon_keys(entries),
                        _ => Vec::new(),
                    };
                    let mut refresh_error = None;
                    let Some(active) = mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| {
                            if let SftpBrowserEvent::Failed { message, .. } = &event {
                                terminal.status = format!("SFTP: {message}");
                            } else if matches!(&event, SftpBrowserEvent::DirectoryPage { .. })
                                && terminal.status.starts_with("SFTP: ")
                            {
                                terminal.status =
                                    format!("Connected to {}", profile_endpoint(&profile));
                            }
                            if let SftpBrowserEvent::Failed { request_id: Some(id), .. } = &event
                                && terminal.sftp.shell_location.as_ref().is_some_and(|location| location.request_id == Some(*id)) {
                                terminal.sftp.shell_location = None;
                            }
                            apply_sftp_event(&mut terminal.sftp, event);
                            if let Err(error) = advance_shell_location(terminal) {
                                terminal.sftp.status = error.to_string();
                            }
                            if !terminal.sftp.loading {
                                match terminal.sftp.begin_pending_auto_refresh() {
                                    Ok(Some(request)) => {
                                        if let Err(error) = send_remote_directory_request(terminal, request) {
                                            refresh_error = Some(error);
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(error) => refresh_error = Some(error),
                                }
                            }
                        },
                    ) else {
                        continue;
                    };
                    if active {
                        dispatch_active_snapshot(&ui, &state);
                    }
                    if let Some(error) = refresh_error {
                        warn!(tab_id = %tab_id, session_id = %profile.id, %error, "could not finish pending SFTP directory refresh");
                    }
                    prewarm_file_icons(&runtime_for_monitor, icon_keys, &ui, &state);
                }
                SshSessionEvent::SftpTransfer(event) => {
                    #[cfg(target_os = "macos")]
                    match &event {
                        SftpTransferEvent::Completed { transfer_id, .. } => {
                            let _ = super::macos_file_drag::complete_file_promise_transfer(
                                *transfer_id,
                                true,
                            );
                        }
                        SftpTransferEvent::Cancelled { transfer_id }
                        | SftpTransferEvent::Failed { transfer_id, .. } => {
                            let _ = super::macos_file_drag::complete_file_promise_transfer(
                                *transfer_id,
                                false,
                            );
                        }
                        SftpTransferEvent::DiscoveryFailed {
                            transfer_id,
                            recoverable,
                            ..
                        } if !recoverable => {
                            let _ = super::macos_file_drag::complete_file_promise_transfer(
                                *transfer_id,
                                false,
                            );
                        }
                        SftpTransferEvent::DiscoveryFinished {
                            transfer_id,
                            skipped_entries,
                            skipped_files,
                            failed_files,
                            cancelled,
                            ..
                        } => {
                            let succeeded = !cancelled && *skipped_entries == 0 && *skipped_files == 0 && *failed_files == 0;
                            let _ = super::macos_file_drag::complete_file_promise_transfer(
                                *transfer_id,
                                succeeded,
                            );
                        }
                        _ => {}
                    }
                    let mut refresh_after_upload = None;
                    let mut refresh_after_download = None;
                    let mut local_refresh_error = None;
                    let mut open_downloaded_link = None;
                    let Some(active) = mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| match event {
                            SftpTransferEvent::ControlState { transfer_id, paused, inherited } => {
                                terminal.sftp.apply_transfer_control(transfer_id, paused, inherited);
                            }
                            SftpTransferEvent::Queued {
                                transfer_id,
                                root_transfer_id,
                                remote_path,
                                local_path,
                                upload,
                                name,
                                total_bytes,
                            } => {
                                let _ = terminal
                                    .sftp
                                    .queue_transfer_event(
                                        transfer_id,
                                        name,
                                        total_bytes,
                                        upload,
                                        local_path,
                                        Some(remote_path),
                                    );
                                if let Some(root_transfer_id) = root_transfer_id {
                                    terminal.sftp.register_discovered_download_intent(
                                        root_transfer_id,
                                        transfer_id,
                                    );
                                }
                            }
                            SftpTransferEvent::Started {
                                transfer_id,
                                remote_path,
                                name,
                                total_bytes,
                            } => {
                                terminal
                                    .sftp
                                    .start_transfer(transfer_id, remote_path, name, total_bytes);
                            }
                            SftpTransferEvent::CheckingPartial { transfer_id, total_bytes } => {
                                terminal.sftp.update_transfer_progress(transfer_id, 0, total_bytes);
                                terminal.sftp.set_transfer_status(transfer_id, "Checking saved transfer data…");
                            }
                            SftpTransferEvent::ContinuedFromPartial { transfer_id, offset, total_bytes } => {
                                terminal.sftp.continue_at_checkpoint(transfer_id, offset, total_bytes);
                            }
                            SftpTransferEvent::Progress {
                                transfer_id,
                                downloaded_bytes,
                                total_bytes,
                            } => {
                                terminal.sftp.update_transfer_progress(
                                    transfer_id,
                                    downloaded_bytes,
                                    total_bytes,
                                );
                            }
                            SftpTransferEvent::Paused {
                                transfer_id,
                                downloaded_bytes,
                                total_bytes,
                            } => {
                                terminal.sftp.update_transfer_progress(
                                    transfer_id,
                                    downloaded_bytes,
                                    total_bytes,
                                );

                            }
                            SftpTransferEvent::Resumed {
                                transfer_id,
                                downloaded_bytes,
                                total_bytes,
                            } => {
                                terminal.sftp.update_transfer_progress(
                                    transfer_id,
                                    downloaded_bytes,
                                    total_bytes,
                                );
                            }
                            SftpTransferEvent::DiscoveryFailed {
                                transfer_id,
                                name,
                                message,
                                recoverable,
                            } => {
                                if recoverable && terminal.reconnect_enabled {
                                    terminal.sftp.defer_recoverable_failure(transfer_id, message);
                                } else {
                                    terminal.sftp.fail_download_root(transfer_id, name, message);
                                }
                            }
                            SftpTransferEvent::DiscoveryFinished {
                                transfer_id,
                                discovered_files,
                                skipped_entries,
                                filtered_entries,
                                skipped_files,
                                failed_files,
                                cancelled,
                                message,
                            } => {
                                terminal.sftp.finish_download_root(
                                    transfer_id,
                                    discovered_files,
                                    skipped_entries,
                                    filtered_entries,
                                    skipped_files,
                                    failed_files,
                                    cancelled,
                                    message,
                                );
                            }
                            SftpTransferEvent::UploadConflict {
                                transfer_id, batch_id, name, remote_size, remote_modified,
                            } => {
                                terminal.sftp.record_transfer_conflict(
                                    super::state::PendingSftpConflict {
                                        upload: true,
                                        transfer_id, batch_id, name, target_size: remote_size, target_modified: remote_modified,
                                    },
                                );
                            }
                            SftpTransferEvent::DownloadConflict { transfer_id, batch_id, name, local } => {
                                terminal.sftp.record_transfer_conflict(super::state::PendingSftpConflict {
                                    upload: false, transfer_id, batch_id, name,
                                    target_size: Some(local.size()), target_modified: local.modified(),
                                });
                            }
                            SftpTransferEvent::Skipped { transfer_id } => {
                                terminal.sftp.terminal_link_downloads.remove(&transfer_id);
                                terminal.sftp.finish_transfer(
                                    transfer_id, SftpTransferPhase::Skipped,
                                    "Skipped".to_owned(),
                                );
                            }
                            SftpTransferEvent::Completed {
                                transfer_id,
                                local_path,
                                total_bytes,
                            } => {
                                if local_path.as_os_str().is_empty() {
                                    refresh_after_upload =
                                        terminal.sftp.finish_uploaded_transfer(transfer_id);
                                } else {
                                    let link_open = terminal.sftp.terminal_link_downloads.remove(&transfer_id);
                                    if terminal.sftp.finish_downloaded_transfer(
                                        transfer_id,
                                        total_bytes,
                                        local_path.clone(),
                                    ) {
                                        match terminal.sftp.local.begin_refresh_after_download(&local_path) {
                                            Ok(request) => refresh_after_download = request,
                                            Err(error) => local_refresh_error = Some(error),
                                        }
                                        if link_open {
                                            open_downloaded_link = Some(local_path);
                                        }
                                    }
                                }
                            }
                            SftpTransferEvent::Cancelled { transfer_id } => {
                                terminal.sftp.terminal_link_downloads.remove(&transfer_id);
                                terminal.sftp.finish_transfer(
                                    transfer_id,
                                    SftpTransferPhase::Cancelled,
                                    "Cancelled".to_owned(),
                                );
                            }
                            SftpTransferEvent::Failed {
                                transfer_id,
                                message,
                                recoverable,
                            } => {
                                let link_open = terminal.sftp.terminal_link_downloads.remove(&transfer_id);
                                if link_open {
                                    terminal.sftp.status = format!("Cannot download terminal link: {message}");
                                }
                                if recoverable && terminal.reconnect_enabled && !link_open {
                                    terminal.sftp.defer_recoverable_failure(transfer_id, message);
                                } else {
                                    terminal.sftp.finish_transfer(
                                        transfer_id,
                                        SftpTransferPhase::Failed,
                                        message,
                                    );
                                }
                            }
                        },
                    ) else {
                        continue;
                    };
                    if active {
                        dispatch_active_snapshot(&ui, &state);
                    }
                    if let Some(path) = open_downloaded_link {
                        let ui = ui.clone();
                        runtime_for_monitor.spawn(async move {
                            let result = tokio::task::spawn_blocking(move || {
                                local_files::open_downloaded_terminal_file(&path)
                            }).await;
                            match result {
                                Ok(Ok(())) => {}
                                Ok(Err(error)) => set_status(&ui, &format!("Cannot open downloaded file: {error}")),
                                Err(error) => set_status(&ui, &format!("Downloaded file opener failed: {error}")),
                            }
                        });
                    }
                    if let Some(error) = local_refresh_error {
                        warn!(tab_id = %tab_id, session_id = %profile.id, %error, "could not refresh local directory after download");
                    }
                    if let Some((request_id, path)) = refresh_after_download {
                        super::sftp_bridge::load_local_directory(
                            &runtime_for_monitor,
                            state.clone(),
                            ui.clone(),
                            tab_id,
                            request_id,
                            path,
                        );
                    }
                    if let Some(directory) = refresh_after_upload {
                        let mut refresh_error = None;
                        let refreshed = mutate_terminal_attempt(
                            &state,
                            tab_id,
                            profile.id,
                            attempt_id,
                            |terminal| {
                                let (request_id, request_path) = match terminal
                                    .sftp
                                    .begin_refresh_after_remote_change(directory.as_str())
                                {
                                    Ok(Some(request)) => request,
                                    Ok(None) => return,
                                    Err(error) => {
                                        refresh_error = Some(error);
                                        return;
                                    }
                                };
                                if let Err(error) = send_remote_directory_request(
                                    terminal,
                                    (request_id, request_path),
                                ) {
                                    refresh_error = Some(error);
                                }
                            },
                        );
                        if refreshed == Some(true) {
                            if let Some(error) = refresh_error {
                                warn!(
                                    tab_id = %tab_id,
                                    session_id = %profile.id,
                                    %error,
                                    "could not refresh the current SFTP directory after upload"
                                );
                            }
                            dispatch_active_snapshot(&ui, &state);
                        }
                    }
                }
                SshSessionEvent::SftpWrite(event) => {
                    let changed_path = match &event {
                        ax_ssh::sftp::SftpWriteEvent::Completed { path, .. }
                        | ax_ssh::sftp::SftpWriteEvent::Updated { path, .. } => Some(path.clone()),
                        _ => None,
                    };
                    if matches!(&event, ax_ssh::sftp::SftpWriteEvent::EditFile { .. }) {
                        if session_attempt_is_active(&state, tab_id, profile.id, attempt_id) {
                            super::remote_edit::finish_download(
                                &runtime_for_monitor, state.clone(), ui.clone(), tab_id, attempt_id, event,
                            );
                        }
                        continue;
                    }
                    let mut refresh_error = None;
                    let Some(active) = mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| {
                            match event {
                            ax_ssh::sftp::SftpWriteEvent::Completed { path, .. } => {
                                terminal.sftp.status = format!("Updated {path}");
                            }
                            ax_ssh::sftp::SftpWriteEvent::Updated { ref path, .. } => {
                                terminal.sftp.external_edits.apply_result(&event);
                                terminal.sftp.status = format!("Updated {path}");
                            }
                            ax_ssh::sftp::SftpWriteEvent::Metadata { .. }
                            | ax_ssh::sftp::SftpWriteEvent::EditFile { .. } => {}
                            ax_ssh::sftp::SftpWriteEvent::Failed { ref message, .. } => {
                                terminal.sftp.external_edits.apply_result(&event);
                                terminal.sftp.status = format!("SFTP write failed: {message}");
                            }
                            }
                            if let Some(directory) = changed_path.as_deref().and_then(|path| {
                                terminal.sftp.visible_remote_directory_for_file(path)
                            }) {
                                match terminal.sftp.begin_refresh_after_remote_change(&directory) {
                                    Ok(Some(request)) => {
                                        if let Err(error) = send_remote_directory_request(terminal, request) {
                                            refresh_error = Some(error);
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(error) => refresh_error = Some(error),
                                }
                            }
                        },
                    ) else {
                        continue;
                    };
                    if active {
                        dispatch_active_snapshot(&ui, &state);
                    }
                    if let Some(error) = refresh_error {
                        warn!(tab_id = %tab_id, session_id = %profile.id, %error, "could not refresh remote directory after SFTP write");
                    }
                }
                SshSessionEvent::X11ForwardingEnabled => {
                    if let Some(active) = mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| {
                            terminal.status = format!(
                                "Connected to {} - X11 forwarding enabled",
                                profile_endpoint(&profile)
                            );
                        },
                    ) {
                        if active {
                            dispatch_active_snapshot(&ui, &state);
                        }
                        refresh_workspace(&ui, &state);
                    }
                }
                SshSessionEvent::X11ForwardingUnavailable(message) => {
                    if let Some(active) = mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| {
                            terminal.status = format!(
                                "Connected to {}; X11 unavailable: {message}",
                                profile_endpoint(&profile)
                            );
                        },
                    ) {
                        if active {
                            dispatch_active_snapshot(&ui, &state);
                        }
                        refresh_workspace(&ui, &state);
                    }
                }
                SshSessionEvent::AgentForwardingUnavailable => {
                    if let Some(active) = mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| {
                            terminal.status = format!(
                                "Connected to {}. SSH agent forwarding unavailable",
                                profile_endpoint(&profile)
                            );
                        },
                    ) {
                        if active {
                            dispatch_active_snapshot(&ui, &state);
                        }
                        refresh_workspace(&ui, &state);
                    }
                }
                SshSessionEvent::MicrophoneUnavailable(message) => {
                    if let Some(active) = mutate_terminal_attempt(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        |terminal| {
                            terminal.status = format!(
                                "Connected to {}; microphone unavailable: {message}",
                                profile_endpoint(&profile)
                            );
                        },
                    ) {
                        if active {
                            dispatch_active_snapshot(&ui, &state);
                        }
                        refresh_workspace(&ui, &state);
                    }
                }
                // The resize callback updates the active model immediately after its request is
                // accepted. A delayed worker acknowledgement must not restore an older grid.
                SshSessionEvent::Resized { .. } => {}
                SshSessionEvent::ShellExited => {
                    terminal_event = true;
                    presentation.clear_pending_output();
                    if retire_session_attempt(&state, tab_id, profile.id, attempt_id)
                        && !global_window_router().is_some_and(|router| {
                            close_terminal_child_pane(
                                &router,
                                None,
                                tab_id,
                                &state,
                                &ui,
                                &runtime_for_monitor,
                            )
                        })
                    {
                        close_workspace_tab(
                            tab_id,
                            &state,
                            &ui,
                            &runtime_for_monitor,
                        );
                    }
                    break;
                }
                SshSessionEvent::Disconnected => {
                    terminal_event = true;
                    if retire_session_attempt(&state, tab_id, profile.id, attempt_id) {
                        info!(%tab_id, session_id = %profile.id, %attempt_id, "SSH monitor received worker disconnect");
                        schedule_reconnect(
                            &runtime_for_monitor,
                            state.clone(),
                            ui.clone(),
                            tab_id,
                            profile.id,
                            ReconnectProtocol::Ssh,
                            target,
                        );
                        refresh_workspace(&ui, &state);
                    }
                }
                SshSessionEvent::HostKeyRejected {
                    expected,
                    actual,
                    public_key,
                } => {
                    terminal_event = true;
                    warn!(
                        tab_id = %tab_id,
                        session_id = %profile.id,
                        expected = ?expected,
                        fingerprint = %actual,
                        "SSH worker rejected host key"
                    );
                    let prompt = PendingHostKey {
                        tab_id,
                        profile_id: profile.id,
                        host: ssh.host.clone(),
                        port: ssh.port,
                        fingerprint: actual,
                        public_key,
                        changed: expected.is_some(),
                        revoked: false,
                    };
                    match prepare_host_key_retry(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                        prompt.clone(),
                    ) {
                        Ok(true) => {}
                        Ok(false) => {
                            debug!(tab_id = %tab_id, %attempt_id, "stale host-key rejection ignored");
                            continue;
                        }
                        Err(error) => {
                            error!(tab_id = %tab_id, %error, "cannot prepare host-key retry");
                            continue;
                        }
                    }
                    set_tab_status(
                        &state,
                        &ui,
                        tab_id,
                        "SSH host key changed; verify it before reconnecting",
                    );
                    refresh_workspace(&ui, &state);
                }
                SshSessionEvent::HostKeyRevoked {
                    actual,
                    public_key,
                } => {
                    terminal_event = true;
                    let prompt = PendingHostKey {
                        tab_id,
                        profile_id: profile.id,
                        host: ssh.host.clone(),
                        port: ssh.port,
                        fingerprint: actual,
                        public_key,
                        changed: false,
                        revoked: true,
                    };
                    if prepare_host_key_retry(&state, tab_id, profile.id, attempt_id, prompt).unwrap_or(false) {
                        set_tab_status(&state, &ui, tab_id, "SSH host key is revoked; remove the record explicitly");
                        refresh_workspace(&ui, &state);
                    }
                }
                SshSessionEvent::AuthenticationFailed => {
                    terminal_event = true;
                    if matches!(ssh.auth, AuthMethod::SshAgent) {
                        if retire_session_attempt(&state, tab_id, profile.id, attempt_id) {
                            set_tab_status(
                                &state,
                                &ui,
                                tab_id,
                                "The SSH server rejected the available agent identities",
                            );
                            refresh_workspace(&ui, &state);
                        }
                        continue;
                    }
                    let retry = if used_stored_credential {
                        prepare_stored_credential_retry(&state, tab_id, profile.id, attempt_id)
                            .map(|lookup_id| (lookup_id.is_some(), lookup_id))
                    } else {
                        prepare_authentication_retry(&state, tab_id, profile.id, attempt_id)
                            .map(|current| (current, None))
                    };
                    let (retry_current, cleanup_id) = match retry {
                        Ok(current) => current,
                        Err(error) => {
                            error!(tab_id = %tab_id, %attempt_id, %error, "failed to prepare authentication retry");
                            (false, None)
                        }
                    };
                    if !retry_current {
                        continue;
                    }
                    if let Some(cleanup_id) = cleanup_id {
                        let persistence = match state.lock() {
                            Ok(app) => app.persistence_coordinator.clone(),
                            Err(_) => {
                                set_status(&ui, "Cannot read session state");
                                continue;
                            }
                        };
                        let _persistence_guard = persistence.gate.lock().await;
                        if !session_is_loading_stored_credential(&state, tab_id, profile.id, cleanup_id) {
                            continue;
                        }
                        if let Some(storage) = ssh.credential_storage {
                            match delete_password(
                                profile.id,
                                storage,
                                ssh.credential_vault_key_saved,
                            )
                            .await
                            {
                                Ok(rollback) => {
                                    if !session_is_loading_stored_credential(
                                        &state,
                                        tab_id,
                                        profile.id,
                                        cleanup_id,
                                    ) {
                                        if let Err(error) = rollback.restore().await {
                                            warn!(session_id = %profile.id, %error, "failed to restore stale rejected credential");
                                        }
                                        continue;
                                    }
                                    match set_credential_storage_while_loading(
                                        &state,
                                        tab_id,
                                        profile.id,
                                        None,
                                        Some(&profile),
                                        cleanup_id,
                                    ) {
                                        Ok(true) => {}
                                        Ok(false) => {
                                            if let Err(error) = rollback.restore().await {
                                                warn!(session_id = %profile.id, %error, "failed to restore stale rejected credential");
                                            }
                                            continue;
                                        }
                                        Err(error) => {
                                            warn!(session_id = %profile.id, %error, "failed to clear rejected credential storage reference");
                                            if let Err(restore_error) = rollback.restore().await {
                                                warn!(session_id = %profile.id, %restore_error, "failed to restore rejected credential after storage reference save failure");
                                            }
                                        }
                                    }
                                }
                                Err(error) => {
                                    warn!(session_id = %profile.id, %error, "failed to remove rejected stored credential");
                                }
                            }
                        }
                        if !finish_stored_credential_retry(&state, tab_id, profile.id, cleanup_id) {
                            debug!(tab_id = %tab_id, %attempt_id, "stale saved-credential cleanup ignored");
                            continue;
                        }
                    }
                    set_tab_status(
                        &state,
                        &ui,
                        tab_id,
                        if matches!(ssh.auth, AuthMethod::PrivateKey { .. }) {
                            "The server rejected this private key"
                        } else if used_stored_credential {
                            "Saved password was rejected; enter a new password"
                        } else {
                            "Authentication failed; check the password and try again"
                        },
                    );
                    refresh_workspace(&ui, &state);
                }
                SshSessionEvent::PrivateKeyFailed(message) => {
                    terminal_event = true;
                    let retry_current = prepare_authentication_retry(
                        &state,
                        tab_id,
                        profile.id,
                        attempt_id,
                    )
                    .unwrap_or(false);
                    if retry_current {
                        set_tab_status(
                            &state,
                            &ui,
                            tab_id,
                            &format!("Private key could not be loaded: {message}"),
                        );
                        refresh_workspace(&ui, &state);
                    }
                }
                SshSessionEvent::Failed(message) => {
                    terminal_event = true;
                    if retire_session_attempt(&state, tab_id, profile.id, attempt_id) {
                        warn!(%tab_id, session_id = %profile.id, %attempt_id, %message, "SSH monitor received worker failure");
                        schedule_reconnect(
                            &runtime_for_monitor,
                            state.clone(),
                            ui.clone(),
                            tab_id,
                            profile.id,
                            ReconnectProtocol::Ssh,
                            target,
                        );
                        set_tab_status(
                            &state,
                            &ui,
                            tab_id,
                            &format!("Connection failed: {message}"),
                        );
                        refresh_workspace(&ui, &state);
                    }
                }
            }
            if terminal_event {
                #[cfg(target_os = "macos")]
                promise_attempt.cancel();
                presentation.clear_pending_output();
            }
        }

        presentation.clear_pending_output();
        let retired = retire_session_attempt(&state, tab_id, profile.id, attempt_id);
        if !terminal_event && retired {
            warn!(%tab_id, session_id = %profile.id, %attempt_id, "SSH worker event stream ended without a terminal event");
            schedule_reconnect(
                &runtime_for_monitor,
                state.clone(),
                ui.clone(),
                tab_id,
                profile.id,
                ReconnectProtocol::Ssh,
                target,
            );
            refresh_workspace(&ui, &state);
        }
        debug!(tab_id = %tab_id, session_id = %profile.id, "SSH event monitor stopped");
    }))
}

fn send_remote_directory_request(
    terminal: &mut TerminalTabState,
    (request_id, path): (u64, String),
) -> Result<()> {
    let result = terminal
        .worker
        .as_ref()
        .context("SFTP tab has no worker")
        .and_then(|worker| worker.request_list_sftp(request_id, path));
    if result.is_err() {
        terminal.sftp.cancel_navigation();
    }
    result
}

fn apply_sftp_event(state: &mut super::state::SftpBrowserState, event: SftpBrowserEvent) {
    match event {
        SftpBrowserEvent::Opened { home } => {
            state.reset_navigation();
            state.open = true;
            state.loading = true;
            state.home = home;
            state.status = "Loading directory...".to_owned();
        }
        SftpBrowserEvent::DirectoryPage {
            request_id,
            path,
            entries,
            append,
            has_more,
            truncated,
        } if state.accepts_request(request_id) => {
            state.open = true;
            state.loading = false;
            if !append {
                state.complete_navigation(path.clone());
            } else {
                state.path = path;
            }
            state.apply_entries(entries, append);
            state.has_more = has_more;
            state.truncated = truncated;
            state.status = if truncated {
                "Directory text budget reached".to_owned()
            } else {
                format!("{} items", state.entries.len())
            };
        }
        SftpBrowserEvent::Failed {
            request_id,
            message,
        } if state.accepts_request(request_id) => {
            state.cancel_navigation();
            state.status = message;
        }
        SftpBrowserEvent::DirectoryPage { .. } | SftpBrowserEvent::Failed { .. } => {}
        SftpBrowserEvent::Closed => {
            state.open = false;
            state.loading = false;
            state.has_more = false;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn persist_authenticated_credential(
    runtime: &Handle,
    state: Arc<Mutex<AppState>>,
    ui: slint::Weak<AppWindow>,
    tab_id: Uuid,
    session_id: Uuid,
    attempt_id: Uuid,
    credential: PendingCredentialStore,
) {
    runtime.spawn(async move {
        let persistence = match state.lock() {
            Ok(app) => app.persistence_coordinator.clone(),
            Err(_) => {
                set_status(&ui, "Cannot read session state");
                return;
            }
        };
        let mutation_token = match begin_profile_mutation(
            &state,
            session_id,
            Some(&credential.expected_profile),
        ) {
            Ok(token) => token,
            Err(error) => {
                debug!(session_id = %session_id, %error, "skipping credential persistence for a changed profile");
                return;
            }
        };
        let _mutation_guard = persistence.gate.lock().await;
        if let Err(error) = ensure_profile_mutation_current(
            &state,
            session_id,
            mutation_token,
            Some(&credential.expected_profile),
        ) {
            finish_profile_mutation(&state, session_id, mutation_token);
            debug!(session_id = %session_id, %error, "stale credential persistence ignored");
            return;
        }
        let rollback = match save_password(
            credential.storage,
            session_id,
            credential.secret,
            credential.vault_password,
            credential.vault_password_generated,
            credential.previous_vault_password_generated,
            credential.previous_storage,
        )
        .await {
            Ok(rollback) => rollback,
            Err(error) => {
                warn!(session_id = %session_id, %error, "failed to save authenticated credential");
                if session_attempt_is_active(&state, tab_id, session_id, attempt_id) {
                    set_tab_status(
                        &state,
                        &ui,
                        tab_id,
                        &format!("Connected, but password could not be saved: {error}"),
                    );
                }
                finish_profile_mutation(&state, session_id, mutation_token);
                return;
            }
        };

        if let Err(error) = ensure_profile_mutation_current(
            &state,
            session_id,
            mutation_token,
            Some(&credential.expected_profile),
        ) {
            if let Err(cleanup_error) = rollback.restore().await {
                warn!(session_id = %session_id, %cleanup_error, "failed to restore credential after profile changed");
            }
            finish_profile_mutation(&state, session_id, mutation_token);
            debug!(session_id = %session_id, %error, "stale credential storage update ignored");
            return;
        }
        if let Err(error) = commit_profile_credential_storage(
            &state,
            &credential.expected_profile,
            credential.storage,
            credential.vault_password_generated,
            mutation_token,
        ) {
            warn!(session_id = %session_id, %error, "failed to persist credential storage policy");
            if let Err(cleanup_error) = rollback.restore().await {
                warn!(session_id = %session_id, %cleanup_error, "failed to restore credential after storage reference save failure");
            }
            if session_attempt_is_active(&state, tab_id, session_id, attempt_id) {
                set_tab_status(
                    &state,
                    &ui,
                    tab_id,
                    &format!("Connected, but password preference could not be saved: {error}"),
                );
            }
            return;
        }

        let storage = credential.storage;
        info!(session_id = %session_id, storage = storage.as_setting(), "authenticated password stored");
        if session_attempt_is_active(&state, tab_id, session_id, attempt_id) {
            set_tab_status(
                &state,
                &ui,
                tab_id,
                &format!("Connected; password saved in {}", storage.as_setting()),
            );
        }
    });
}

pub(super) struct PendingCredentialStore {
    pub(super) expected_profile: SessionProfile,
    pub(super) storage: CredentialStorage,
    pub(super) previous_storage: Option<CredentialStorage>,
    pub(super) secret: zeroize::Zeroizing<String>,
    pub(super) vault_password: Option<zeroize::Zeroizing<String>>,
    pub(super) vault_password_generated: bool,
    pub(super) previous_vault_password_generated: bool,
}

pub(super) fn mutate_terminal_attempt(
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
    profile_id: Uuid,
    attempt_id: Uuid,
    action: impl FnOnce(&mut TerminalTabState),
) -> Option<bool> {
    let mut app = state.lock().ok()?;
    let current = app
        .terminal(tab_id)
        .and_then(TerminalTabState::ssh_route)
        .is_some_and(|route| route == (profile_id, Some(attempt_id)));
    if !current {
        return None;
    }
    action(app.terminal_mut(tab_id)?);
    Some(true)
}

fn session_is_loading_stored_credential(
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
    profile_id: Uuid,
    lookup_id: Uuid,
) -> bool {
    state.lock().is_ok_and(|app| {
        app.terminal(tab_id).is_some_and(|terminal| {
            terminal
                .ssh_route()
                .is_some_and(|route| route.0 == profile_id)
                && matches!(
                    terminal.ssh_phase(),
                    Some(SshConnectionPhase::LoadingStoredCredential(current)) if *current == lookup_id
                )
        })
    })
}

#[cfg(test)]
mod behavior_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::SftpBrowserState;
    use std::time::Instant;

    #[test]
    fn latency_events_cannot_mutate_a_replaced_connection_attempt() {
        let state = Arc::new(Mutex::new(AppState::new(
            ConfigStore::new(
                std::env::temp_dir().join(format!("ax-ssh-latency-{}.json", Uuid::new_v4())),
            ),
            SessionStore::default(),
        )));
        let profile = SessionProfile::new("Remote", "remote.example", "alice");
        let attempt = Uuid::new_v4();
        let tab = {
            let mut app = state.lock().unwrap();
            let tab = app.open_terminal_tab(&profile);
            app.terminal_mut(tab)
                .unwrap()
                .set_ssh_attempt(Some(attempt));
            tab
        };
        assert!(
            mutate_terminal_attempt(&state, tab, profile.id, attempt, |terminal| {
                terminal
                    .connection_latency
                    .record_sample(Duration::from_millis(800), Instant::now());
            })
            .is_some()
        );
        state
            .lock()
            .unwrap()
            .terminal_mut(tab)
            .unwrap()
            .set_ssh_attempt(Some(Uuid::new_v4()));
        assert!(
            mutate_terminal_attempt(&state, tab, profile.id, attempt, |terminal| {
                terminal.connection_latency.record_timeout();
            })
            .is_none()
        );
        assert_eq!(
            state.lock().unwrap().tab_summaries()[0].latency.state,
            "measuring"
        );
    }

    fn entry(name: &str) -> SftpEntry {
        SftpEntry {
            name: name.to_owned(),
            path: format!("/home/alice/{name}"),
            is_dir: false,
            is_symlink: false,
            size: 1,
            modified: None,
        }
    }

    #[test]
    fn sftp_events_accept_initial_page_and_reject_stale_requests() {
        let mut state = SftpBrowserState::default();

        apply_sftp_event(
            &mut state,
            SftpBrowserEvent::Opened {
                home: "/home/alice".to_owned(),
            },
        );
        assert!(state.open);
        assert!(state.loading);

        apply_sftp_event(
            &mut state,
            SftpBrowserEvent::DirectoryPage {
                request_id: None,
                path: "/home/alice".to_owned(),
                entries: vec![entry("first")],
                append: false,
                has_more: true,
                truncated: false,
            },
        );
        let request_id = state
            .begin_load_more()
            .expect("the next directory page should be requested");
        apply_sftp_event(
            &mut state,
            SftpBrowserEvent::DirectoryPage {
                request_id: Some(request_id),
                path: "/home/alice".to_owned(),
                entries: vec![entry("second")],
                append: true,
                has_more: false,
                truncated: false,
            },
        );
        assert_eq!(state.entries.len(), 2);
        assert_eq!(state.status, "2 items");

        apply_sftp_event(
            &mut state,
            SftpBrowserEvent::DirectoryPage {
                request_id: Some(1),
                path: "/stale".to_owned(),
                entries: vec![entry("stale")],
                append: false,
                has_more: false,
                truncated: false,
            },
        );
        assert_eq!(state.path, "/home/alice");
        assert_eq!(state.entries.len(), 2);

        apply_sftp_event(
            &mut state,
            SftpBrowserEvent::Failed {
                request_id: Some(request_id),
                message: "permission denied".to_owned(),
            },
        );
        assert!(!state.loading);
        assert_eq!(state.status, "permission denied");

        apply_sftp_event(&mut state, SftpBrowserEvent::Closed);
        assert!(!state.open);
        assert!(!state.has_more);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn normal_ssh_shell_exit_closes_the_workspace_tab_and_selects_following_tab() {
        let state = Arc::new(Mutex::new(AppState::new(
            ConfigStore::new(
                std::env::temp_dir().join(format!("axssh-ssh-exit-{}.json", Uuid::new_v4())),
            ),
            SessionStore::default(),
        )));
        let profile = SessionProfile::new("Remote", "example.com", "alice");
        let attempt_id = Uuid::new_v4();
        let (exited_tab_id, following_tab_id) = {
            let mut app = state.lock().expect("state should lock");
            let _preceding_tab_id = app.open_terminal_tab(&profile);
            let exited_tab_id = app.open_terminal_tab(&profile);
            let following_tab_id = app.open_terminal_tab(&profile);
            assert!(app.activate_tab(exited_tab_id));
            app.terminal_mut(exited_tab_id)
                .expect("SSH terminal should exist")
                .set_ssh_attempt(Some(attempt_id));
            (exited_tab_id, following_tab_id)
        };
        let (events_tx, events_rx) = tokio::sync::mpsc::channel(1);
        let _monitor = spawn_session_monitor(
            &Handle::current(),
            state.clone(),
            slint::Weak::<AppWindow>::default(),
            exited_tab_id,
            profile,
            attempt_id,
            events_rx,
            None,
            false,
            ConnectionTarget::Terminal,
        );
        events_tx
            .send(SshSessionEvent::ShellExited)
            .await
            .expect("normal shell exit should reach monitor");

        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let closed_and_focused = state.lock().is_ok_and(|app| {
                    app.terminal(exited_tab_id).is_none()
                        && app.active_tab_id() == Some(following_tab_id)
                });
                if closed_and_focused {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("normal SSH shell exit should close its tab and focus the following tab");
    }
}
