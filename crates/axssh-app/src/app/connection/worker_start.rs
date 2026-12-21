use super::*;

#[derive(Clone, Copy)]
pub(super) enum AuthenticationStart {
    Prompt,
    StoredCredential(Uuid),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn start_session_worker(
    runtime: &Handle,
    state: Arc<Mutex<AppState>>,
    ui: slint::Weak<AppWindow>,
    tab_id: Uuid,
    profile: SessionProfile,
    secret: zeroize::Zeroizing<String>,
    credential_to_store: Option<PendingCredentialStore>,
    used_stored_credential: bool,
    source: AuthenticationStart,
    target: ConnectionTarget,
) -> Result<()> {
    let profile_id = profile.id;
    let attempt_id = Uuid::new_v4();
    let (profile, events, credential_to_store) = {
        let mut app = state
            .lock()
            .map_err(|_| anyhow::anyhow!("state lock poisoned"))?;
        if !terminal_has_phase(&app, tab_id, profile_id, |phase| match source {
            AuthenticationStart::Prompt => {
                matches!(phase, SshConnectionPhase::AwaitingAuthentication { .. })
            }
            AuthenticationStart::StoredCredential(lookup_id) => {
                matches!(phase, SshConnectionPhase::LoadingStoredCredential(current) if *current == lookup_id)
            }
        }) {
            anyhow::bail!("terminal tab is not awaiting authentication");
        }
        let mut profile = profile;
        let current_profile = app
            .sessions
            .sessions
            .iter()
            .find(|candidate| candidate.id == profile_id);
        if current_profile != Some(&profile) {
            anyhow::bail!("session profile changed before the worker started");
        }
        if target == ConnectionTarget::Sftp {
            let initial_path = app.terminal(tab_id).and_then(|terminal| {
                terminal
                    .sftp
                    .shell_location
                    .as_ref()
                    .filter(|location| profile.ssh().is_some_and(|ssh| location.peer.matches(ssh)))
                    .map(|location| location.directory_request())
                    .or_else(|| terminal.sftp_initial_path.clone())
            });
            if let Some(initial_path) = initial_path
                && let Some(ssh) = profile.ssh_mut()
            {
                ssh.sftp_remote_path = initial_path;
            }
        }
        if app.terminal(tab_id).is_none_or(|terminal| {
            terminal.worker.is_some() || terminal.connection_target() != target
        }) {
            anyhow::bail!("terminal tab is missing or already has a worker");
        }
        let columns = u32::from(app.sessions.settings.terminal.default_columns);
        let rows = u32::from(app.sessions.settings.terminal.default_rows);
        let x11_settings = app.sessions.settings.x11.clone();
        let (worker, events) = match target {
            ConnectionTarget::Terminal => SshSessionHandle::spawn_with_terminal_settings(
                runtime,
                tab_id,
                profile.clone(),
                secret,
                columns,
                rows,
                ax_ssh::ssh::SshTerminalSettings {
                    program: axssh_transport::TerminalProgram::KittyGraphics,
                    x11: x11_settings,
                    audio_format: app.sessions.settings.audio.format(),
                },
            ),
            ConnectionTarget::Sftp => {
                let policy = app
                    .sessions
                    .settings
                    .sftp_transfers
                    .policy(profile.ssh().and_then(|ssh| ssh.sftp_transfer_policy));
                ax_ssh::sftp::configure_global_upload_limit(usize::from(
                    app.sessions.settings.sftp_transfers.global_uploads,
                ));
                SshSessionHandle::spawn_sftp_with_recovery(
                    runtime,
                    tab_id,
                    profile.clone(),
                    secret,
                    policy,
                    Some(app.config.sftp_recovery_path(tab_id)),
                )
            }
        };
        let terminal = app
            .terminal_mut(tab_id)
            .context("terminal tab disappeared while starting worker")?;
        if !terminal.set_ssh_attempt(Some(attempt_id)) {
            anyhow::bail!("terminal tab is not an SSH terminal");
        }
        terminal.ssh_peer = profile.ssh().map(state::SshPeer::from_config);
        terminal.worker = Some(TerminalWorker::Ssh(worker));
        terminal.enable_reconnect();
        terminal.worker_running = true;
        terminal.connected = false;
        terminal.status = format!("Connecting to {}...", profile_endpoint(&profile));
        terminal.set_ssh_phase(SshConnectionPhase::Idle);
        (profile, events, credential_to_store)
    };

    refresh_workspace(&ui, &state);
    let _monitor = spawn_session_monitor(
        runtime,
        state,
        ui,
        tab_id,
        profile,
        attempt_id,
        events,
        credential_to_store,
        used_stored_credential,
        target,
    );
    Ok(())
}

pub(super) fn terminal_has_phase(
    app: &AppState,
    tab_id: Uuid,
    profile_id: Uuid,
    predicate: impl FnOnce(&SshConnectionPhase) -> bool,
) -> bool {
    app.terminal(tab_id).is_some_and(|terminal| {
        terminal
            .ssh_route()
            .is_some_and(|route| route.0 == profile_id)
    }) && app
        .terminal(tab_id)
        .and_then(TerminalTabState::ssh_phase)
        .is_some_and(predicate)
}

pub(super) fn set_loading_stored_credential(
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
    profile_id: Uuid,
) -> Option<Uuid> {
    let Ok(mut app) = state.lock() else {
        return None;
    };
    if !terminal_has_phase(&app, tab_id, profile_id, |phase| {
        matches!(phase, SshConnectionPhase::AwaitingAuthentication { .. })
    }) {
        return None;
    }
    let lookup_id = Uuid::new_v4();
    app.terminal_mut(tab_id)?
        .set_ssh_phase(SshConnectionPhase::LoadingStoredCredential(lookup_id))
        .then_some(lookup_id)
}

pub(super) fn set_awaiting_authentication(
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
    profile_id: Uuid,
    vault_unlock_only: bool,
) -> bool {
    let Ok(mut app) = state.lock() else {
        return false;
    };
    if !terminal_has_phase(&app, tab_id, profile_id, |phase| {
        matches!(
            phase,
            SshConnectionPhase::AwaitingAuthentication { .. }
                | SshConnectionPhase::LoadingStoredCredential(_)
        )
    }) {
        return false;
    }
    app.terminal_mut(tab_id).is_some_and(|terminal| {
        terminal.set_ssh_phase(SshConnectionPhase::AwaitingAuthentication { vault_unlock_only })
    })
}

#[cfg(test)]
mod tests;
