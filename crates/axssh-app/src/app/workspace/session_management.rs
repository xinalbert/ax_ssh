use super::*;
use crate::app::state::PersistenceCoordinator;
use crate::session_transfer::{
    MAX_SESSION_TRANSFER_BYTES, SessionTransferKind, duplicate_group, duplicate_group_name,
    duplicate_profile, export_session_group, normalized_transfer_group_name,
    parse_session_transfer, sanitize_transferred_profile, validate_transferred_profile,
};
use ax_ssh::config::{ForwardingPreset, ForwardingPresetMode};

#[derive(Clone, Copy)]
pub(super) enum SessionImportMode {
    SingleServer,
    IntoGroup,
    Automatic,
}

pub(in crate::app) fn wire_session_management(
    ui: &AppWindow,
    state: Arc<Mutex<AppState>>,
    runtime: Handle,
    persistence: Arc<PersistenceCoordinator>,
) {
    wire_openssh_import(ui, state.clone(), runtime.clone(), persistence.clone());
    let ui_for_duplicate = ui.as_weak();
    let state_for_duplicate = state.clone();
    let runtime_for_duplicate = runtime.clone();
    let persistence_for_duplicate = persistence.clone();
    ui.on_duplicate_session(move |id| {
        log_ui_action("session.duplicate");
        let id = match parse_uuid(id.as_str(), "session", &ui_for_duplicate) {
            Some(id) => id,
            None => return,
        };
        let ui = ui_for_duplicate.clone();
        let state = state_for_duplicate.clone();
        let persistence = persistence_for_duplicate.clone();
        runtime_for_duplicate.spawn(async move {
            match duplicate_session_profile(&state, &persistence, id).await {
                Ok(message) => {
                    refresh_session_models(&ui, &state);
                    refresh_workspace(&ui, &state);
                    set_status(&ui, &message);
                }
                Err(error) => {
                    set_status(&ui, &format!("Cannot duplicate session: {error}"));
                }
            }
        });
    });

    let ui_for_transfer = ui.as_weak();
    let state_for_transfer = state.clone();
    let runtime_for_transfer = runtime.clone();
    let persistence_for_transfer = persistence.clone();
    ui.on_session_transfer_action(move |action, target| {
        let action = action.as_str();
        let target = target.as_str().to_owned();
        match action {
            "copy-server" | "copy-group" => {
                log_ui_action(if action == "copy-server" {
                    "session.copy-config"
                } else {
                    "group.copy-config"
                });
                let export = match state_for_transfer.lock() {
                    Ok(app) if action == "copy-server" => {
                        export_session_profile(&app.sessions, &target)
                    }
                    Ok(app) => export_session_group(&app.sessions, &target),
                    Err(_) => Err(anyhow::anyhow!("state lock poisoned")),
                };
                match export {
                    Ok(text) => {
                        if let Some(ui) = ui_for_transfer.upgrade() {
                            if !set_platform_clipboard_text(&ui, &text) {
                                return;
                            }
                            set_status(
                                &ui_for_transfer,
                                if action == "copy-server" {
                                    "Server copied as AxSSH JSON"
                                } else {
                                    "Group copied as AxSSH JSON"
                                },
                            );
                        }
                    }
                    Err(error) => set_status(
                        &ui_for_transfer,
                        &format!("Cannot copy session configuration: {error}"),
                    ),
                }
            }
            "duplicate-group" => {
                log_ui_action("group.duplicate");
                let ui = ui_for_transfer.clone();
                let state = state_for_transfer.clone();
                let persistence = persistence_for_transfer.clone();
                runtime_for_transfer.spawn(async move {
                    match duplicate_session_group(&state, &persistence, &target).await {
                        Ok(message) => {
                            refresh_session_models(&ui, &state);
                            refresh_workspace(&ui, &state);
                            set_status(&ui, &message);
                        }
                        Err(error) => {
                            set_status(&ui, &format!("Cannot duplicate group: {error}"));
                        }
                    }
                });
            }
            "import-server" | "import-group" | "import-any" => {
                log_ui_action(match action {
                    "import-server" => "session.import-config",
                    "import-group" => "group.import-config",
                    _ => "session-list.import-config",
                });
                let Some(ui) = ui_for_transfer.upgrade() else {
                    return;
                };
                let clipboard = match platform_clipboard_text(&ui) {
                    Ok(text) => text,
                    Err(error) => {
                        ui.set_status(format!("Cannot read clipboard: {error}").into());
                        return;
                    }
                };
                let mode = match action {
                    "import-server" => SessionImportMode::SingleServer,
                    "import-group" => SessionImportMode::IntoGroup,
                    _ => SessionImportMode::Automatic,
                };
                let ui = ui_for_transfer.clone();
                let state = state_for_transfer.clone();
                let persistence = persistence_for_transfer.clone();
                runtime_for_transfer.spawn(async move {
                    match import_session_transfer(&state, &persistence, &clipboard, mode, &target)
                        .await
                    {
                        Ok(message) => {
                            refresh_session_models(&ui, &state);
                            refresh_workspace(&ui, &state);
                            set_status(&ui, &message);
                        }
                        Err(error) => {
                            set_status(&ui, &format!("Cannot import sessions: {error}"));
                        }
                    }
                });
            }
            "export-none" => {
                log_ui_action("session.export-without-selection");
                set_status(
                    &ui_for_transfer,
                    "Select a group or server before exporting",
                );
            }
            _ => set_status(&ui_for_transfer, "Unknown session transfer action"),
        }
    });

    let ui_for_action = ui.as_weak();
    let persistence_for_action = persistence;
    ui.on_manage_session_action(move |action, target, value| {
        log_ui_action("session-management.execute");
        let action = action.as_str().to_owned();
        let target = target.as_str().to_owned();
        let value = value.as_str().to_owned();
        let ui = ui_for_action.clone();
        let state = state.clone();
        let persistence = persistence_for_action.clone();
        if action == "clear-saved-password" {
            set_status(&ui, "Clearing saved password...");
        }
        runtime.spawn(async move {
            let result = if action == "delete-session" {
                delete_session_profile(&state, &persistence, &target).await
            } else if action == "clear-saved-password" {
                clear_saved_password(&state, &persistence, &target).await
            } else {
                update_session_group(&state, &persistence, &action, &target, &value).await
            };
            match result {
                Ok(message) => {
                    if action == "delete-session"
                        && !state.lock().is_ok_and(|app| app.has_session_editor_tab())
                    {
                        clear_session_editor_resources(&ui);
                    }
                    refresh_session_models(&ui, &state);
                    refresh_workspace(&ui, &state);
                    set_status(&ui, &message);
                }
                Err(error) => {
                    if action == "clear-saved-password" {
                        set_status(&ui, &format!("Cannot clear saved password: {error}"));
                    } else {
                        set_status(&ui, &format!("Cannot update sessions: {error}"));
                    }
                }
            }
        });
    });
}

fn wire_openssh_import(
    ui: &AppWindow,
    state: Arc<Mutex<AppState>>,
    runtime: Handle,
    persistence: Arc<PersistenceCoordinator>,
) {
    let weak = ui.as_weak();
    // The callback and the completion both run on the UI thread. The mutex
    // lets the completion carry this state through invoke_from_event_loop.
    let pending = Arc::new(Mutex::new(OpenSshPreview::default()));
    ui.on_openssh_import_action(move |action, path, request| {
        let Ok(mut preview) = pending.lock() else {
            return;
        };
        match action.as_str() {
            "preview" => {
                preview.revision = Some(request);
                preview.profiles.clear();
                let weak = weak.clone();
                let pending = pending.clone();
                let path = PathBuf::from(path.trim());
                runtime.spawn(async move {
                    let result = tokio::task::spawn_blocking(move || {
                        ax_ssh::config::read_openssh_import(&path)
                    })
                    .await
                    .context("OpenSSH configuration read failed")
                    .and_then(|result| result);
                    if let Err(error) = slint::invoke_from_event_loop(move || {
                        let Ok(mut preview) = pending.lock() else {
                            return;
                        };
                        if preview.revision != Some(request) {
                            return;
                        }
                        let (text, ready) = match result {
                            Ok(import) => {
                                let text = describe_openssh_import(&import);
                                preview.profiles = import.profiles;
                                (text, !preview.profiles.is_empty())
                            }
                            Err(error) => (format!("{error:#}"), false),
                        };
                        drop(preview);
                        if let Some(ui) = weak.upgrade() {
                            ui.invoke_finish_openssh_import(request, text.into(), ready);
                        }
                    }) {
                        debug!(%error, "cannot publish OpenSSH import preview");
                    }
                });
            }
            "apply" if preview.revision == Some(request) && !preview.profiles.is_empty() => {
                let profiles = std::mem::take(&mut preview.profiles);
                let state = state.clone();
                let persistence = persistence.clone();
                let weak = weak.clone();
                runtime.spawn(async move {
                    let result = update_session_store(&state, &persistence, move |candidate| {
                        let count = profiles.len();
                        for mut profile in profiles {
                            profile.name = unique_imported_session_name(candidate, &profile.name)?;
                            candidate.upsert(profile);
                        }
                        Ok(count)
                    })
                    .await;
                    let message = match result {
                        Ok(count) => {
                            refresh_session_models(&weak, &state);
                            refresh_workspace(&weak, &state);
                            format!("Imported {count} OpenSSH configurations")
                        }
                        Err(error) => format!("Cannot import sessions: {error:#}"),
                    };
                    if let Err(error) = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = weak.upgrade() {
                            ui.invoke_finish_openssh_import(request, message.into(), false);
                        }
                    }) {
                        debug!(%error, "cannot publish OpenSSH import result");
                    }
                });
            }
            "close" => *preview = OpenSshPreview::default(),
            _ => {}
        }
    });
}

#[derive(Default)]
struct OpenSshPreview {
    revision: Option<i32>,
    profiles: Vec<SessionProfile>,
}

fn describe_openssh_import(import: &ax_ssh::config::OpenSshImport) -> String {
    let mut lines = Vec::new();
    for profile in &import.profiles {
        if let Some(ssh) = profile.ssh() {
            let auth = match ssh.auth {
                AuthMethod::PrivateKey { .. } => "private key",
                AuthMethod::SshAgent => "SSH agent",
                AuthMethod::Password => "password",
            };
            lines.push(format!(
                "{} → {}@{}:{} ({auth})",
                profile.name, ssh.username, ssh.host, ssh.port
            ));
        }
    }
    if !import.notes.is_empty() {
        lines.push(String::new());
        lines.extend(import.notes.iter().cloned());
    }
    lines.join("\n")
}

pub(super) async fn duplicate_session_profile(
    state: &Arc<Mutex<AppState>>,
    persistence: &PersistenceCoordinator,
    session_id: Uuid,
) -> Result<String> {
    let message = update_session_store(state, persistence, move |candidate| {
        let source = candidate
            .sessions
            .iter()
            .find(|profile| profile.id == session_id)
            .cloned()
            .context("session not found")?;
        duplicate_profile(candidate, &source, &source.group_name)?;
        Ok(format!("Session {} duplicated", source.name))
    })
    .await?;
    info!(source_session_id = %session_id, "session profile duplicated");
    Ok(message)
}

pub(in crate::app) async fn record_forwarding_preset(
    state: &Arc<Mutex<AppState>>,
    persistence: &PersistenceCoordinator,
    profile_id: Uuid,
    mode: &str,
    listen: &str,
    target: &str,
) -> Result<bool> {
    let mode = ForwardingPresetMode::from_setting(mode)
        .ok_or_else(|| anyhow::anyhow!("unknown forwarding mode"))?;
    let listen = listen.to_owned();
    let target = target.to_owned();
    update_session_store(state, persistence, move |candidate| {
        let profile = candidate
            .sessions
            .iter_mut()
            .find(|profile| profile.id == profile_id)
            .context("session profile not found")?;
        let ssh = profile
            .ssh_mut()
            .context("forwarding history requires an SSH profile")?;
        let preset = ForwardingPreset::new(mode, listen, target)?;
        ssh.record_forwarding_preset(preset)
    })
    .await
}

pub(in crate::app) async fn set_forwarding_preset_enabled(
    state: &Arc<Mutex<AppState>>,
    persistence: &PersistenceCoordinator,
    profile_id: Uuid,
    expected: ForwardingPreset,
    enabled: bool,
) -> Result<bool> {
    update_session_store(state, persistence, move |candidate| {
        let profile = candidate
            .sessions
            .iter_mut()
            .find(|profile| profile.id == profile_id)
            .context("session profile not found")?;
        let ssh = profile
            .ssh_mut()
            .context("forwarding history requires an SSH profile")?;
        let index = ssh
            .forwarding_history
            .iter()
            .position(|preset| preset == &expected)
            .context("forwarding rule changed; reopen the rule and try again")?;
        ssh.set_forwarding_preset_enabled(index, enabled)
    })
    .await
}

pub(in crate::app) async fn save_forwarding_rule(
    state: &Arc<Mutex<AppState>>,
    persistence: &PersistenceCoordinator,
    profile_id: Uuid,
    original: Option<ForwardingPreset>,
    replacement: Option<ForwardingPreset>,
) -> Result<()> {
    let parsed = replacement
        .as_ref()
        .map(super::super::ssh_tools::parse_forwarding_preset)
        .transpose()?;
    update_session_store(state, persistence, move |candidate| {
        let history = &mut candidate
            .sessions
            .iter_mut()
            .find(|profile| profile.id == profile_id)
            .and_then(SessionProfile::ssh_mut)
            .context("saved SSH server not found")?
            .forwarding_history;
        let existing = original
            .as_ref()
            .map(|original| {
                history
                    .iter()
                    .position(|preset| preset == original)
                    .context("forwarding rule changed; reopen the rule and try again")
            })
            .transpose()?;
        if let Some(replacement) = replacement {
            anyhow::ensure!(
                !history.iter().enumerate().any(|(index, preset)| {
                    Some(index) != existing
                        && (preset.same_endpoints(&replacement)
                            || super::super::ssh_tools::parse_forwarding_preset(preset)
                                .ok()
                                .as_ref()
                                == parsed.as_ref())
                }),
                "this server already has the same forwarding rule"
            );
            if let Some(index) = existing {
                history[index] = replacement;
            } else {
                let capacity = ax_ssh::config::MAX_FORWARDING_HISTORY;
                anyhow::ensure!(
                    history.len() < capacity,
                    "this server already has {capacity} saved forwarding rules"
                );
                history.push(replacement);
            }
        } else if let Some(index) = existing {
            history.remove(index);
        }
        Ok(())
    })
    .await
}

pub(super) async fn duplicate_session_group(
    state: &Arc<Mutex<AppState>>,
    persistence: &PersistenceCoordinator,
    group_name: &str,
) -> Result<String> {
    let source_group = normalized_transfer_group_name(group_name)?;
    let message = update_session_store(state, persistence, move |candidate| {
        let duplicate_group = duplicate_group(candidate, &source_group)?;
        Ok(format!(
            "Group {source_group} duplicated as {duplicate_group}"
        ))
    })
    .await?;
    info!("session group duplicated");
    Ok(message)
}

async fn import_session_transfer(
    state: &Arc<Mutex<AppState>>,
    persistence: &PersistenceCoordinator,
    text: &str,
    mode: SessionImportMode,
    target_group: &str,
) -> Result<String> {
    if text.len() > MAX_SESSION_TRANSFER_BYTES {
        anyhow::bail!("session import exceeds the {MAX_SESSION_TRANSFER_BYTES} byte limit");
    }
    let text = text.to_owned();
    let target_group = target_group.to_owned();
    let (message, profile_count) = update_session_store(state, persistence, move |candidate| {
        let (profile_count, imported_group) =
            import_session_transfer_into_store(candidate, &text, mode, &target_group)?;
        let message = if profile_count == 0 {
            format!(
                "Group {} imported",
                imported_group.context("import did not create a group")?
            )
        } else if profile_count == 1 {
            "Imported 1 server".to_owned()
        } else {
            format!("Imported {profile_count} servers")
        };
        Ok((message, profile_count))
    })
    .await?;
    info!(profile_count, "session configuration imported");
    Ok(message)
}

pub(super) fn import_session_transfer_into_store(
    sessions: &mut SessionStore,
    text: &str,
    mode: SessionImportMode,
    target_group: &str,
) -> Result<(usize, Option<String>)> {
    let envelope = parse_session_transfer(text)?;
    let target_group = normalize_group_name(target_group);
    let imported_group = match mode {
        SessionImportMode::SingleServer => {
            if envelope.kind != SessionTransferKind::Server {
                anyhow::bail!("Import Server requires a single-server export");
            }
            if !target_group.is_empty() {
                ensure_session_group(sessions, &target_group)?;
            }
            Some(target_group)
        }
        SessionImportMode::IntoGroup => {
            let target_group = normalized_transfer_group_name(&target_group)?;
            if envelope.profiles.is_empty() {
                anyhow::bail!("clipboard export contains no servers");
            }
            ensure_session_group(sessions, &target_group)?;
            Some(target_group)
        }
        SessionImportMode::Automatic => match envelope.kind {
            SessionTransferKind::Group => {
                let source_group = envelope
                    .group_name
                    .as_deref()
                    .context("group export is missing its group name")?;
                let group = unique_imported_group_name(sessions, source_group)?;
                sessions.add_group(&group)?;
                Some(group)
            }
            SessionTransferKind::Server => None,
        },
    };

    let profile_count = envelope.profiles.len();
    for mut profile in envelope.profiles {
        let destination_group = imported_group
            .clone()
            .unwrap_or_else(|| normalize_group_name(&profile.group_name));
        if !destination_group.is_empty() {
            ensure_session_group(sessions, &destination_group)?;
        }
        profile.id = Uuid::new_v4();
        profile.group_name = destination_group;
        profile.name = unique_imported_session_name(sessions, &profile.name)?;
        sanitize_imported_profile(&mut profile);
        validate_transferred_profile(&profile)?;
        sessions.upsert(profile);
    }
    Ok((
        profile_count,
        imported_group.filter(|group| !group.is_empty()),
    ))
}

fn sanitize_imported_profile(profile: &mut SessionProfile) {
    let id = profile.id;
    let group_name = profile.group_name.clone();
    sanitize_transferred_profile(profile);
    profile.id = id;
    profile.group_name = group_name;
}

fn ensure_session_group(sessions: &mut SessionStore, group_name: &str) -> Result<()> {
    if group_name.is_empty() || sessions.groups.iter().any(|group| group == group_name) {
        return Ok(());
    }
    sessions.add_group(group_name)?;
    Ok(())
}

fn unique_imported_group_name(sessions: &SessionStore, name: &str) -> Result<String> {
    let name = normalized_transfer_group_name(name)?;
    if !sessions.groups.iter().any(|group| group == &name) {
        return Ok(name);
    }
    duplicate_group_name(sessions, &name)
}

fn unique_imported_session_name(sessions: &SessionStore, name: &str) -> Result<String> {
    if !sessions.sessions.iter().any(|profile| profile.name == name) {
        return Ok(name.to_owned());
    }
    let mut copy_number = 1u32;
    loop {
        let suffix = if copy_number == 1 {
            " Copy".to_owned()
        } else {
            format!(" Copy {copy_number}")
        };
        let stem_limit = MAX_SESSION_NAME_CHARS.saturating_sub(suffix.chars().count());
        let stem = name.chars().take(stem_limit).collect::<String>();
        let candidate = format!("{}{suffix}", stem.trim_end());
        if !sessions
            .sessions
            .iter()
            .any(|profile| profile.name == candidate)
        {
            return Ok(candidate);
        }
        copy_number = copy_number
            .checked_add(1)
            .context("too many imported session name conflicts")?;
    }
}

pub(super) async fn update_session_group(
    state: &Arc<Mutex<AppState>>,
    persistence: &PersistenceCoordinator,
    action: &str,
    target: &str,
    value: &str,
) -> Result<String> {
    let action = action.to_owned();
    let target = target.to_owned();
    let value = value.to_owned();
    update_session_store(state, persistence, move |candidate| {
        let (changed, message) = match action.as_str() {
            "new-group" => {
                let group_name = normalize_group_name(&value);
                let changed = candidate.add_group(&group_name)?;
                (changed, format!("Group {group_name} created"))
            }
            "rename-group" => {
                let old_name = normalize_group_name(&target);
                let new_name = normalize_group_name(&value);
                let changed = candidate.rename_group(&old_name, &new_name)?;
                (changed, format!("Group renamed to {new_name}"))
            }
            "delete-group" => {
                let group_name = normalize_group_name(&target);
                let changed = candidate.remove_group(&group_name);
                (changed, format!("Group {group_name} removed"))
            }
            _ => anyhow::bail!("unknown session action"),
        };
        if !changed {
            anyhow::bail!("group was not changed");
        }
        Ok(message)
    })
    .await
}

async fn update_session_store<T: Send + 'static>(
    state: &Arc<Mutex<AppState>>,
    persistence: &PersistenceCoordinator,
    update: impl FnOnce(&mut SessionStore) -> Result<T> + Send + 'static,
) -> Result<T> {
    update_session_store_with(state, persistence, update, ConfigStore::save).await
}

async fn update_session_store_with<T: Send + 'static>(
    state: &Arc<Mutex<AppState>>,
    persistence: &PersistenceCoordinator,
    update: impl FnOnce(&mut SessionStore) -> Result<T> + Send + 'static,
    save: impl FnOnce(&ConfigStore, &SessionStore) -> Result<()> + Send + 'static,
) -> Result<T> {
    let guard = persistence.gate.clone().lock_owned().await;
    let state = state.clone();
    tokio::task::spawn_blocking(move || {
        // Keep serialization even if the async caller is cancelled during fsync.
        let _guard = guard;
        let (config, groups, profiles) = {
            let app = state
                .lock()
                .map_err(|_| anyhow::anyhow!("state lock poisoned"))?;
            (
                app.config.clone(),
                app.sessions.groups.clone(),
                app.sessions.sessions.clone(),
            )
        };
        // Do not persist transient Settings previews as a side effect of CRUD.
        let mut candidate = config
            .load()
            .context("failed to reload committed session store")?;
        candidate.groups = groups;
        candidate.sessions = profiles;
        let result = update(&mut candidate)?;
        save(&config, &candidate)?;
        let mut app = state
            .lock()
            .map_err(|_| anyhow::anyhow!("state lock poisoned"))?;
        // Only these fields belong to this transaction. UI previews may change
        // while disk I/O is in progress; keep them and recent-workspace state.
        app.sessions.groups = candidate.groups;
        app.sessions.sessions = candidate.sessions;
        Ok(result)
    })
    .await
    .context("session management persistence task failed")?
}

#[cfg(test)]
mod tests;

pub(super) fn export_session_profile(sessions: &SessionStore, session_id: &str) -> Result<String> {
    let session_id = Uuid::parse_str(session_id).context("invalid session id")?;
    crate::session_transfer::export_session_profile(sessions, session_id)
}
