//! Terminal targets application boundary.

use super::*;
use crate::app::local_files;
use ax_ssh::terminal::{FileHyperlink, ShellDirectory, TerminalHyperlink};
use std::path::PathBuf;

pub(super) fn terminal_target_modifier_held(control: bool, _meta: bool) -> bool {
    // Slint normalizes the platform primary shortcut modifier into `control`:
    // Cmd on macOS and Ctrl elsewhere.
    control
}

pub(super) fn terminal_semantic_selection(
    range: TerminalSelectionRange,
) -> TerminalSemanticSelection {
    TerminalSemanticSelection {
        active: true,
        anchor_row: range.start_row as i32,
        anchor_column: range.start_column as i32,
        focus_row: range.end_row as i32,
        focus_column: range.end_column as i32,
    }
}

pub(super) fn terminal_url_selection_range(
    terminal: &TerminalModel,
    row: usize,
    column: usize,
) -> Option<TerminalSelectionRange> {
    let context = terminal.visible_logical_line_target_context_at_cell(row, column)?;
    let target_match = terminal_target_match_at_context(&context)?;
    if !matches!(target_match.target, TerminalTarget::Url(_)) {
        return None;
    }

    let first = target_match.segments.first()?;
    let last = target_match.segments.last()?;
    let (start_column, _) =
        terminal.visible_row_cell_span_for_characters(first.row, first.start, first.end)?;
    let (_, end_column_exclusive) =
        terminal.visible_row_cell_span_for_characters(last.row, last.start, last.end)?;
    let end_column = end_column_exclusive.checked_sub(1)?;

    Some(TerminalSelectionRange {
        start_row: first.row,
        start_column,
        end_row: last.row,
        end_column,
    })
}

enum PaneTarget {
    Local(LocalTarget),
    Remote(RemoteLocation),
}

enum LocalTarget {
    Web(String),
    File(PathBuf),
}

fn explicit_pane_target(
    app: &AppState,
    tab: Uuid,
    terminal: &TerminalTabState,
    model: &TerminalModel,
    row: usize,
    column: usize,
    link: TerminalHyperlink,
) -> Option<PaneTarget> {
    match link {
        TerminalHyperlink::Web(url) => Some(PaneTarget::Local(LocalTarget::Web(url))),
        TerminalHyperlink::File(file)
            if matches!(terminal.backend, state::TerminalBackend::Local) =>
        {
            Some(PaneTarget::Local(LocalTarget::File(
                local_files::terminal_file_path(&file)?,
            )))
        }
        TerminalHyperlink::File(file) => {
            remote_file_peer(app, tab, model, row, column, &file)?;
            Some(PaneTarget::Remote(RemoteLocation::FileLink {
                connection: terminal.connection_id(),
                file,
                row,
                column,
            }))
        }
        TerminalHyperlink::Inactive => None,
    }
}

fn terminal_target_for_pane(
    state: &Arc<Mutex<AppState>>,
    window_router: &WindowRouter,
    window_id: Uuid,
    tab_id: Uuid,
    row: i32,
    column: i32,
) -> Option<PaneTarget> {
    let row = usize::try_from(row).ok()?;
    let column = usize::try_from(column).ok()?;
    let app = state.lock().ok()?;
    if !window_router.owns_terminal_pane(window_id, tab_id, &app)
        || window_router.workspace_actions_locked(window_id, &app)
    {
        return None;
    }
    let terminal = app.terminal(tab_id)?;
    if !terminal.connected {
        return None;
    }
    let terminal_model = terminal.terminal_for_visible_cells()?;
    if let Some(link) = terminal_model.explicit_hyperlink_at_cell(row, column) {
        return explicit_pane_target(&app, tab_id, terminal, terminal_model, row, column, link);
    }
    let context = terminal_model.visible_logical_line_target_context_at_cell(row, column)?;
    Some(match terminal_target_match_at_context(&context)?.target {
        TerminalTarget::Url(url) => PaneTarget::Local(LocalTarget::Web(url)),
        TerminalTarget::RemotePath(path)
            if matches!(terminal.backend, state::TerminalBackend::Local) =>
        {
            let directory = terminal_model.directory_at_cell(row, column);
            PaneTarget::Local(LocalTarget::File(local_files::terminal_printed_path(
                &path, directory,
            )?))
        }
        TerminalTarget::RemotePath(path) => {
            if is_bare_source_reference(&path) {
                let peer = shell_peer(&app, tab_id)?;
                terminal_model
                    .directory_at_cell(row, column)
                    .path_for_host(&peer.host)?;
            }
            PaneTarget::Remote(RemoteLocation::Printed {
                connection: terminal.connection_id(),
                path,
                row,
                column,
            })
        }
    })
}

fn is_bare_source_reference(path: &str) -> bool {
    !path.starts_with('/') && !path.starts_with("./") && !path.starts_with("../")
}

pub(super) fn terminal_target_highlight_for_pane(
    state: &Arc<Mutex<AppState>>,
    window_router: &WindowRouter,
    window_id: Uuid,
    tab_id: Uuid,
    row: i32,
    column: i32,
) -> Option<TerminalTargetHighlight> {
    let row = usize::try_from(row).ok()?;
    let column = usize::try_from(column).ok()?;
    let app = state.lock().ok()?;
    if !window_router.owns_terminal_pane(window_id, tab_id, &app)
        || window_router.workspace_actions_locked(window_id, &app)
    {
        return None;
    }
    let terminal = app.terminal(tab_id)?;
    if !terminal.connected {
        return None;
    }
    let model = terminal.terminal_for_visible_cells()?;
    if let Some(link) = model.explicit_hyperlink_at_cell(row, column) {
        explicit_pane_target(&app, tab_id, terminal, model, row, column, link)?;
        let segments = model
            .hyperlink_spans_at_cell(row, column)
            .into_iter()
            .map(|(row, span)| TerminalTargetHighlightSegment {
                row: row as i32,
                start_column: span.start as i32,
                end_column: span.end as i32,
            })
            .collect::<Vec<_>>();
        return Some(TerminalTargetHighlight {
            active: !segments.is_empty(),
            segments: ModelRc::new(VecModel::from(segments)),
        });
    }
    let context: TerminalTargetContext =
        model.visible_logical_line_target_context_at_cell(row, column)?;
    let target_match = terminal_target_match_at_context(&context)?;
    if let TerminalTarget::RemotePath(path) = &target_match.target
        && is_bare_source_reference(path)
    {
        let directory = model.directory_at_cell(row, column);
        if matches!(terminal.backend, state::TerminalBackend::Local) {
            local_files::terminal_printed_path(path, directory)?;
        } else {
            let peer = shell_peer(&app, tab_id)?;
            directory.path_for_host(&peer.host)?;
        }
    }
    let segments = target_match
        .segments
        .into_iter()
        .filter_map(|segment| {
            let (start_column, end_column) = model.visible_row_cell_span_for_characters(
                segment.row,
                segment.start,
                segment.end,
            )?;
            Some(TerminalTargetHighlightSegment {
                row: i32::try_from(segment.row).ok()?,
                start_column: i32::try_from(start_column).ok()?,
                end_column: i32::try_from(end_column).ok()?,
            })
        })
        .collect::<Vec<_>>();
    if segments.is_empty() {
        return None;
    }
    Some(TerminalTargetHighlight {
        active: true,
        segments: ModelRc::new(VecModel::from(segments)),
    })
}

pub(super) enum RemoteLocation {
    Printed {
        connection: state::TerminalConnectionId,
        path: String,
        row: usize,
        column: usize,
    },
    FileLink {
        connection: state::TerminalConnectionId,
        file: FileHyperlink,
        row: usize,
        column: usize,
    },
    CurrentDirectory,
}

fn shell_peer(app: &AppState, terminal_id: Uuid) -> Option<&state::SshPeer> {
    let terminal = app.terminal(terminal_id)?;
    let (profile, _) = terminal.ssh_route()?;
    let peer = terminal.ssh_peer.as_ref()?;
    let saved = app
        .sessions
        .sessions
        .iter()
        .find(|p| p.id == profile)?
        .ssh()?;
    if !peer.matches(saved) {
        return None;
    }
    if let Some(companion) = app
        .sftp_companion_id(terminal_id)
        .and_then(|id| app.terminal(id))
        && companion
            .ssh_peer
            .as_ref()
            .is_some_and(|other| other != peer)
    {
        return None;
    }
    Some(peer)
}

fn remote_file_peer<'a>(
    app: &'a AppState,
    tab: Uuid,
    model: &TerminalModel,
    row: usize,
    column: usize,
    file: &FileHyperlink,
) -> Option<&'a state::SshPeer> {
    let peer = shell_peer(app, tab)?;
    let matches = if file.host.is_empty() {
        // A hostless link belongs to this transport unless its cell identifies
        // a different host through a directory report.
        let directory = model.directory_at_cell(row, column);
        !matches!(directory, ShellDirectory::Reported { host, .. } if !host.is_empty())
            || directory.path_for_host(&peer.host).is_some()
    } else {
        file.matches_host(&peer.host)
    };
    matches.then_some(peer)
}

enum SftpLocation {
    Path(String),
    Shell(state::ShellLocation),
}

impl SftpLocation {
    fn shell(peer: &state::SshPeer, path: &str, printed: bool) -> Self {
        let target = path
            .rsplit_once('/')
            .filter(|(_, name)| printed && !matches!(*name, "" | "." | ".."));
        let (directory, entry) = match target {
            Some((parent, name)) => (
                if parent.is_empty() { "/" } else { parent },
                Some(name.to_owned()),
            ),
            None => (path, None),
        };
        Self::Shell(state::ShellLocation {
            peer: peer.clone(),
            directory: directory.to_owned(),
            entry,
            request_id: None,
            link_open: None,
        })
    }
}

fn resolve_remote_location(
    app: &AppState,
    tab: Uuid,
    location: RemoteLocation,
) -> Option<SftpLocation> {
    let terminal = app.terminal(tab)?;
    let model = terminal.terminal_for_visible_cells()?;
    match location {
        RemoteLocation::CurrentDirectory => {
            let peer = shell_peer(app, tab)?;
            let path = model.reported_directory().path_for_host(&peer.host)?;
            Some(SftpLocation::shell(peer, path, false))
        }
        RemoteLocation::FileLink {
            connection,
            file,
            row,
            column,
        } => {
            if terminal.connection_id() != connection
                || !matches!(
                    model.explicit_hyperlink_at_cell(row, column),
                    Some(TerminalHyperlink::File(current)) if current == file
                )
            {
                return None;
            }
            let peer = remote_file_peer(app, tab, model, row, column, &file)?;
            Some(SftpLocation::shell(peer, &file.path, true))
        }
        RemoteLocation::Printed {
            connection,
            path,
            row,
            column,
        } => {
            if terminal.connection_id() != connection {
                return None;
            }
            let context = model.visible_logical_line_target_context_at_cell(row, column)?;
            let matched = terminal_target_match_at_context(&context)?;
            if !matches!(&matched.target, TerminalTarget::RemotePath(current) if *current == path) {
                return None;
            }
            let directory = model.directory_at_cell(row, column);
            for segment in matched.segments {
                let (from, to) = model.visible_row_cell_span_for_characters(
                    segment.row,
                    segment.start,
                    segment.end,
                )?;
                if (from..to).any(|col| model.directory_at_cell(segment.row, col) != directory) {
                    return None;
                }
            }
            if matches!(directory, ShellDirectory::Unreported) {
                if path.starts_with('/') {
                    let peer = shell_peer(app, tab)?;
                    return Some(SftpLocation::shell(peer, &path, true));
                }
                return (!is_bare_source_reference(&path)).then_some(SftpLocation::Path(path));
            }
            let peer = shell_peer(app, tab)?;
            let cwd = directory.path_for_host(&peer.host)?;
            let full_path = if path.starts_with('/') {
                path
            } else {
                format!(
                    "{}/{}",
                    cwd.trim_end_matches('/'),
                    path.strip_prefix("./").unwrap_or(&path)
                )
            };
            Some(SftpLocation::shell(peer, &full_path, true))
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn open_terminal_remote_path(
    state: &Arc<Mutex<AppState>>,
    window_router: &WindowRouter,
    window_id: Uuid,
    terminal_tab_id: Uuid,
    location: RemoteLocation,
    ui: &slint::Weak<AppWindow>,
    runtime: &Handle,
    font_registry: &Arc<Mutex<FontRegistry>>,
    terminal_font_started: &Arc<std::sync::atomic::AtomicBool>,
) {
    enum PathRoute {
        ExistingSftp(Uuid),
        NewSftp(Uuid),
    }

    let route = (|| -> Result<(PathRoute, SftpLocation)> {
        let mut app = state
            .lock()
            .map_err(|_| anyhow::anyhow!("state lock poisoned"))?;
        if !window_router.owns_terminal_pane(window_id, terminal_tab_id, &app) {
            anyhow::bail!("terminal pane is no longer visible in this window");
        }
        let profile_id = {
            let terminal = app
                .terminal(terminal_tab_id)
                .context("terminal tab is no longer available")?;
            if !terminal.connected {
                anyhow::bail!("terminal session is not connected");
            }
            terminal
                .ssh_route()
                .map(|(profile_id, _)| profile_id)
                .context("remote paths require an SSH terminal")?
        };
        let open_file = !matches!(location, RemoteLocation::CurrentDirectory);
        let mut location = resolve_remote_location(&app, terminal_tab_id, location)
            .context("reported directory does not match this SSH connection")?;
        if open_file && let SftpLocation::Shell(target) = &mut location {
            target.link_open = Some(app.sessions.settings.sftp_link_open.clone());
        }
        if let Some(sftp_tab_id) = app.sftp_companion_id(terminal_tab_id) {
            if !window_router
                .tab_ids(window_id, &app)
                .contains(&sftp_tab_id)
            {
                anyhow::bail!("SFTP companion is not in this window");
            }
            if !app.activate_tab(sftp_tab_id) {
                anyhow::bail!("SFTP companion is no longer available");
            }
            Ok((PathRoute::ExistingSftp(sftp_tab_id), location))
        } else {
            Ok((PathRoute::NewSftp(profile_id), location))
        }
    })();

    match route {
        Ok((PathRoute::ExistingSftp(sftp_tab_id), location)) => {
            window_router.set_active(window_id, sftp_tab_id);
            let result = match location {
                SftpLocation::Shell(location) => state
                    .lock()
                    .map_err(|_| anyhow::anyhow!("state lock poisoned"))
                    .and_then(|mut app| {
                        let terminal = app
                            .terminal_mut(sftp_tab_id)
                            .context("SFTP companion is missing")?;
                        anyhow::ensure!(
                            terminal.connected
                                || terminal.worker_running
                                || !matches!(terminal.ssh_phase, SshConnectionPhase::Idle),
                            "SFTP companion is not connected"
                        );
                        terminal.sftp.shell_location = Some(location);
                        advance_shell_location(terminal)
                    }),
                SftpLocation::Path(path) => navigate_sftp_tab_to_path(state, sftp_tab_id, path),
            };
            match result {
                Ok(()) => {
                    log_ui_action_outcome("terminal.open-target", "sftp-existing");
                    refresh_workspace(ui, state);
                }
                Err(error) => {
                    log_ui_action_outcome("terminal.open-target", "sftp-unavailable");
                    set_status(ui, &format!("Cannot open SFTP location: {error}"));
                    refresh_workspace(ui, state);
                }
            }
        }
        Ok((PathRoute::NewSftp(profile_id), location)) => {
            let connection = ConnectionContext::new(
                ui.clone(),
                state.clone(),
                runtime.clone(),
                font_registry.clone(),
                terminal_font_started.clone(),
            );
            let (initial_path, shell_location) = match location {
                SftpLocation::Path(path) => (Some(path), None),
                SftpLocation::Shell(location) => (None, Some(location)),
            };
            let _ = request_profile_connection(
                &connection,
                profile_id,
                ConnectionTarget::Sftp,
                Some(terminal_tab_id),
                initial_path,
                None,
                {
                    let router = window_router.clone();
                    move |new_tab_id, app| {
                        if let Some(terminal) = app.terminal_mut(new_tab_id) {
                            terminal.sftp.shell_location = shell_location;
                        }
                        router.include_tab(window_id, new_tab_id)
                            && router.activate_tab(window_id, new_tab_id, app)
                    }
                },
            );
            log_ui_action_outcome("terminal.open-target", "sftp-new");
        }
        Err(error) => {
            log_ui_action_outcome("terminal.open-target", "sftp-rejected");
            set_status(ui, &format!("Cannot open SFTP location: {error}"));
        }
    }
}

fn open_terminal_local_target(runtime: &Handle, ui: slint::Weak<AppWindow>, target: LocalTarget) {
    runtime.spawn(async move {
        let (outcome, failure) = match target {
            LocalTarget::Web(_) => ("url", "Cannot open URL"),
            LocalTarget::File(_) => ("local-file", "Cannot open local file"),
        };
        let opened = tokio::time::timeout(
            Duration::from_secs(5),
            tokio::task::spawn_blocking(move || match target {
                LocalTarget::Web(url) => open::that_detached(url).context("cannot open URL"),
                LocalTarget::File(path) => local_files::open_terminal_file(&path),
            }),
        )
        .await;
        if !matches!(opened, Ok(Ok(Ok(())))) {
            tracing::warn!(
                target: "ax_ssh::diagnostics",
                operation = "terminal.open-target",
                kind = outcome,
                "failed to open terminal target"
            );
            set_status(&ui, failure);
        } else {
            log_ui_action_outcome("terminal.open-target", outcome);
        }
    });
}

pub(super) fn wire_targets(
    ui: &AppWindow,
    state: Arc<Mutex<AppState>>,
    runtime: Handle,
    font_registry: Arc<Mutex<FontRegistry>>,
    terminal_font_started: Arc<std::sync::atomic::AtomicBool>,
    window_router: WindowRouter,
    window_id: Uuid,
) {
    let shell = ui.global::<TerminalShell>();
    let menu_state = state.clone();
    let menu_router = window_router.clone();
    shell.on_info(move |id, row, column| {
        let info = || {
            let tab = Uuid::parse_str(&id).ok()?;
            let app = menu_state.lock().ok()?;
            if !menu_router.owns_terminal_pane(window_id, tab, &app)
                || menu_router.workspace_actions_locked(window_id, &app)
            {
                return None;
            }
            let terminal = app.terminal(tab)?;
            let model = terminal.terminal_for_visible_cells()?;
            let status = model.command_status_at(row.try_into().ok()?, column.try_into().ok()?);
            let mut info = ShellMenuInfo {
                has_marks: model.has_shell_commands(),
                command: status.is_some(),
                exit_status: match status {
                    Some((true, Some(code))) => format!(" · exit {code}").into(),
                    Some((true, None)) => " · exit ?".into(),
                    _ => SharedString::default(),
                },
                ..Default::default()
            };
            if let ShellDirectory::Reported { host, path } = model.reported_directory() {
                info.directory = if host.is_empty() {
                    path.clone()
                } else {
                    format!("{host}:{path}")
                }
                .into();
                info.openable = terminal.connected
                    && shell_peer(&app, tab).is_some_and(|peer| {
                        model
                            .reported_directory()
                            .path_for_host(&peer.host)
                            .is_some()
                    });
            }
            Some(info)
        };
        info().unwrap_or_default()
    });
    let select_state = state.clone();
    let select_router = window_router.clone();
    let select_ui = ui.as_weak();
    shell.on_select(move |id, action, row, column| {
        let select = || {
            let tab = Uuid::parse_str(&id).ok()?;
            let mut app = select_state.lock().ok()?;
            if !select_router.owns_terminal_pane(window_id, tab, &app)
                || select_router.workspace_actions_locked(window_id, &app)
            {
                return None;
            }
            let terminal = app.terminal_mut(tab)?;
            terminal.terminal_for_visible_cells()?;
            let model = terminal.terminal.as_mut()?;
            let (row, column) = (usize::try_from(row).ok()?, usize::try_from(column).ok()?);
            let offset = model.display_offset();
            let (range, output) = match action.as_str() {
                "previous-command" | "next-command" => (
                    model.adjacent_prompt(row, column, action == "previous-command")?,
                    String::new(),
                ),
                "command-output" => {
                    let selection = model.command_output(row, column)?;
                    (selection.range, selection.output)
                }
                _ => return None,
            };
            if offset != model.display_offset() {
                terminal.discard_pending_terminal_snapshot();
                // The initiating pane installs the returned replacement selection.
                drop(app);
                dispatch_terminal_snapshot(&select_ui, &select_state, tab);
            }
            Some(ShellSelection {
                range: terminal_semantic_selection(range),
                output: output.into(),
            })
        };
        select().unwrap_or_default()
    });
    let ui_for_selection = ui.as_weak();
    let state_for_selection = state.clone();
    let router_for_selection = window_router.clone();
    ui.on_terminal_selection_text(
        move |tab_id, anchor_row, anchor_column, focus_row, focus_column| {
            log_ui_action("terminal.selection-read");
            let Some(tab_id) = parse_uuid(tab_id.as_str(), "terminal", &ui_for_selection) else {
                return SharedString::default();
            };
            state_for_selection
                .lock()
                .ok()
                .and_then(|app| {
                    if !router_for_selection.owns_terminal_pane(window_id, tab_id, &app) {
                        return None;
                    }
                    app.terminal(tab_id)
                        .and_then(TerminalTabState::terminal_for_visible_cells)
                        .map(|terminal| {
                            terminal.selection_text(
                                anchor_row.max(0) as usize,
                                anchor_column.max(0) as usize,
                                focus_row.max(0) as usize,
                                focus_column.max(0) as usize,
                            )
                        })
                })
                .unwrap_or_default()
                .into()
        },
    );

    let ui_for_semantic_selection = ui.as_weak();
    let state_for_semantic_selection = state.clone();
    let router_for_semantic_selection = window_router.clone();
    ui.on_terminal_semantic_selection_range(move |tab_id, row, column| {
        log_ui_action("terminal.semantic-selection-read");
        let Some(tab_id) = parse_uuid(tab_id.as_str(), "terminal", &ui_for_semantic_selection)
        else {
            return TerminalSemanticSelection::default();
        };
        state_for_semantic_selection
            .lock()
            .ok()
            .and_then(|app| {
                if !router_for_semantic_selection.owns_terminal_pane(window_id, tab_id, &app) {
                    return None;
                }
                app.terminal(tab_id)
                    .and_then(TerminalTabState::terminal_for_visible_cells)
                    .and_then(|terminal| {
                        let row = row.max(0) as usize;
                        let column = column.max(0) as usize;
                        terminal_url_selection_range(terminal, row, column)
                            .or_else(|| terminal.semantic_selection_range(row, column))
                    })
            })
            .map(terminal_semantic_selection)
            .unwrap_or_default()
    });

    let ui_for_line_selection = ui.as_weak();
    let state_for_line_selection = state.clone();
    let router_for_line_selection = window_router.clone();
    ui.on_terminal_line_selection_range(move |tab_id, row, column| {
        log_ui_action("terminal.line-selection-read");
        let Some(tab_id) = parse_uuid(tab_id.as_str(), "terminal", &ui_for_line_selection) else {
            return TerminalSemanticSelection::default();
        };
        state_for_line_selection
            .lock()
            .ok()
            .and_then(|app| {
                if !router_for_line_selection.owns_terminal_pane(window_id, tab_id, &app) {
                    return None;
                }
                app.terminal(tab_id)
                    .and_then(TerminalTabState::terminal_for_visible_cells)
                    .and_then(|terminal| {
                        terminal.line_selection_range(row.max(0) as usize, column.max(0) as usize)
                    })
            })
            .map(terminal_semantic_selection)
            .unwrap_or_default()
    });

    let ui_for_target_hover = ui.as_weak();
    let state_for_target_hover = state.clone();
    let router_for_target_hover = window_router.clone();
    ui.on_terminal_target_at_cell(move |tab_id, row, column, control, meta| {
        if !terminal_target_modifier_held(control, meta) {
            return TerminalTargetHighlight::default();
        }
        let Some(tab_id) = parse_uuid(tab_id.as_str(), "terminal", &ui_for_target_hover) else {
            return TerminalTargetHighlight::default();
        };
        terminal_target_highlight_for_pane(
            &state_for_target_hover,
            &router_for_target_hover,
            window_id,
            tab_id,
            row,
            column,
        )
        .unwrap_or_default()
    });

    let ui_for_target_open = ui.as_weak();
    let state_for_target_open = state.clone();
    let runtime_for_target_open = runtime.clone();
    let font_registry_for_target_open = font_registry.clone();
    let terminal_font_started_for_target_open = terminal_font_started.clone();
    let router_for_target_open = window_router.clone();
    ui.on_activate_terminal_target(move |tab_id, row, column, control, meta| {
        if !terminal_target_modifier_held(control, meta) {
            return false;
        }
        let Some(tab_id) = parse_uuid(tab_id.as_str(), "terminal", &ui_for_target_open) else {
            return false;
        };
        let Some(target) = terminal_target_for_pane(
            &state_for_target_open,
            &router_for_target_open,
            window_id,
            tab_id,
            row,
            column,
        ) else {
            return false;
        };

        log_ui_action("terminal.open-target");
        match target {
            PaneTarget::Local(target) => {
                open_terminal_local_target(
                    &runtime_for_target_open,
                    ui_for_target_open.clone(),
                    target,
                );
            }
            PaneTarget::Remote(location) => {
                open_terminal_remote_path(
                    &state_for_target_open,
                    &router_for_target_open,
                    window_id,
                    tab_id,
                    location,
                    &ui_for_target_open,
                    &runtime_for_target_open,
                    &font_registry_for_target_open,
                    &terminal_font_started_for_target_open,
                );
            }
        }
        true
    });
}

#[cfg(test)]
mod shell_tests {
    use super::*;

    fn resolved_path(app: &AppState, tab: Uuid, location: RemoteLocation) -> Option<String> {
        match resolve_remote_location(app, tab, location)? {
            SftpLocation::Path(path) => Some(path),
            SftpLocation::Shell(location) => Some(match location.entry {
                Some(entry) => format!("{}/{}", location.directory.trim_end_matches('/'), entry),
                None => location.directory,
            }),
        }
    }

    #[test]
    fn historical_paths_require_the_original_session_and_matching_peer() {
        let mut app = AppState::new(
            ConfigStore::new(
                std::env::temp_dir().join(format!("osc-route-{}.json", Uuid::new_v4())),
            ),
            SessionStore::default(),
        );
        let profile = SessionProfile::new("Server", "server", "user");
        let tab = app.open_terminal_tab(&profile);
        let peer = state::SshPeer::from_config(profile.ssh().unwrap());
        app.sessions.sessions.push(profile);
        let terminal = app.terminal_mut(tab).unwrap();
        terminal.set_ssh_attempt(Some(Uuid::new_v4()));
        terminal.ssh_peer = Some(peer);
        let connection = terminal.connection_id();
        let model = terminal.terminal.as_mut().unwrap();
        model.process(b"\x1b]7;file://server/srv/a\x07./error.log\r\n\x1b]7;file://server/srv/b\x07./error.log\r\n");
        let clicked = |row| RemoteLocation::Printed {
            connection,
            row,
            column: 2,
            path: "./error.log".into(),
        };
        assert_eq!(
            resolved_path(&app, tab, clicked(0)).as_deref(),
            Some("/srv/a/error.log")
        );
        assert_eq!(
            resolved_path(&app, tab, RemoteLocation::CurrentDirectory).as_deref(),
            Some("/srv/b")
        );
        let model = app.terminal_mut(tab).unwrap().terminal.as_mut().unwrap();
        model.process(b"\x1b]7;file://nested/srv/c\x07./error.log\r\n");
        assert!(resolved_path(&app, tab, clicked(2)).is_none());
        assert!(resolved_path(&app, tab, RemoteLocation::CurrentDirectory).is_none());
        assert_eq!(
            resolved_path(&app, tab, clicked(1)).as_deref(),
            Some("/srv/b/error.log")
        );
        app.terminal_mut(tab)
            .unwrap()
            .terminal
            .as_mut()
            .unwrap()
            .process(b"\x1b]7;file://server/srv/d\x07src/app.rs:42\r\n");
        assert_eq!(
            resolved_path(
                &app,
                tab,
                RemoteLocation::Printed {
                    connection,
                    row: 3,
                    column: 2,
                    path: "src/app.rs".into(),
                }
            )
            .as_deref(),
            Some("/srv/d/src/app.rs")
        );
        app.sessions.sessions[0].ssh_mut().unwrap().port = 2222;
        assert!(resolved_path(&app, tab, clicked(0)).is_none());
        app.terminal_mut(tab)
            .unwrap()
            .set_ssh_attempt(Some(Uuid::new_v4()));
        assert!(resolved_path(&app, tab, clicked(0)).is_none());
    }

    #[test]
    fn tmux_file_uri_resolves_without_a_directory_report() {
        let mut app = AppState::new(
            ConfigStore::new(
                std::env::temp_dir().join(format!("osc-route-{}.json", Uuid::new_v4())),
            ),
            SessionStore::default(),
        );
        let profile = SessionProfile::new("Server", "server", "user");
        let tab = app.open_terminal_tab(&profile);
        let peer = state::SshPeer::from_config(profile.ssh().unwrap());
        app.sessions.sessions.push(profile);
        let terminal = app.terminal_mut(tab).unwrap();
        terminal.set_ssh_attempt(Some(Uuid::new_v4()));
        terminal.ssh_peer = Some(peer);
        let connection = terminal.connection_id();
        let model = terminal.terminal.as_mut().unwrap();
        model.process(
            b"\x1b[?1049hsrc/app.rs:42\r\n\x1b]8;;file:///srv/app/src/app.rs\x07source\x1b]8;;\x07",
        );
        let Some(TerminalHyperlink::File(file)) = model.explicit_hyperlink_at_cell(1, 0) else {
            panic!("expected OSC 8 file target");
        };
        assert_eq!(
            resolved_path(
                &app,
                tab,
                RemoteLocation::FileLink {
                    connection,
                    file,
                    row: 1,
                    column: 0,
                }
            )
            .as_deref(),
            Some("/srv/app/src/app.rs")
        );
        let clicked = RemoteLocation::Printed {
            connection,
            path: "src/app.rs".into(),
            row: 0,
            column: 2,
        };
        assert!(resolved_path(&app, tab, clicked).is_none());
    }
}
