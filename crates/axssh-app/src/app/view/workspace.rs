use super::*;

pub(in crate::app) fn refresh_workspace(ui: &slint::Weak<AppWindow>, state: &Arc<Mutex<AppState>>) {
    let Some(router) = global_window_router() else {
        error!("cannot refresh workspace before window routing is installed");
        return;
    };
    refresh_workspace_multi_window(ui, state, &router, WorkspaceRefreshRequest::Full);
}

pub(in crate::app) fn refresh_workspace_tabs(
    ui: &slint::Weak<AppWindow>,
    state: &Arc<Mutex<AppState>>,
) {
    if let Some(router) = global_window_router() {
        refresh_workspace_multi_window(ui, state, &router, WorkspaceRefreshRequest::Tabs);
    }
}

pub(super) enum WorkspaceRefreshRequest {
    Full,
    Tabs,
    Terminal {
        tab_id: Uuid,
        output_received_at: Option<Instant>,
    },
}

pub(super) fn refresh_workspace_multi_window(
    ui: &slint::Weak<AppWindow>,
    state: &Arc<Mutex<AppState>>,
    router: &WindowRouter,
    request: WorkspaceRefreshRequest,
) {
    let should_schedule = match state.lock() {
        Ok(mut app) => match request {
            WorkspaceRefreshRequest::Full => app.request_full_ui_refresh(),
            WorkspaceRefreshRequest::Tabs => app.request_tab_ui_refresh(),
            WorkspaceRefreshRequest::Terminal {
                tab_id,
                output_received_at,
            } => app.request_terminal_ui_refresh(tab_id, output_received_at),
        },
        Err(_) => {
            set_status(ui, "State lock poisoned");
            return;
        }
    };
    if !should_schedule {
        return;
    }

    schedule_pending_ui_refresh(ui, state, router);
}

fn schedule_pending_ui_refresh(
    ui: &slint::Weak<AppWindow>,
    state: &Arc<Mutex<AppState>>,
    router: &WindowRouter,
) {
    let state = Arc::clone(state);
    let router = router.clone();
    let ui_for_follow_up = ui.clone();
    let dispatch_requested_at = Instant::now();
    let state_for_ui = Arc::clone(&state);
    if slint::invoke_from_event_loop(move || {
        let ui_started_at = Instant::now();
        let views_started_at = Instant::now();
        let (batch, full_views, tab_views, terminal_updates) = match state_for_ui.lock() {
            Ok(mut app) => {
                let Some(batch) = app.take_ui_refresh_batch() else {
                    return;
                };
                if batch.full {
                    let views = router.views(&mut app);
                    (batch, views, Vec::new(), Vec::new())
                } else {
                    let tabs = if batch.tabs {
                        router.tab_views(&app)
                    } else {
                        Vec::new()
                    };
                    let updates = router.terminal_updates(&mut app, &batch.terminal_ids);
                    (batch, Vec::new(), tabs, updates)
                }
            }
            Err(poisoned) => {
                poisoned.into_inner().cancel_ui_refresh();
                return;
            }
        };
        let views_built_us = duration_micros(views_started_at.elapsed());
        let mut applied_view_count = 0usize;
        let mut applied_pane_count = 0usize;
        for view in full_views {
            let Some(ui) = view.ui.upgrade() else {
                continue;
            };
            let tab_count = view.tabs.len();
            apply_menu_workspace_state(
                &ui,
                view.snapshot.kind,
                tab_count,
                view.snapshot.id.is_some(),
            );
            let settings_tab_id = view
                .tabs
                .iter()
                .find(|tab| tab.kind == "settings")
                .map(|tab| tab.id.to_string())
                .unwrap_or_default();
            if apply_workspace_tab_rows(&ui, visible_workspace_tab_rows(view.tabs)) {
                refresh_session_navigation(&ui, &state_for_ui);
            }
            let forwarding_profile_indices = view
                .forwarding_profiles
                .iter()
                .enumerate()
                .map(|(index, (id, _, _))| (*id, index as i32))
                .collect::<std::collections::HashMap<_, _>>();
            apply_forwarding_manager_rows(
                &ui,
                view.forwarding_rows
                    .into_iter()
                    .map(|row| ForwardingManagerRow {
                        profile_id: row.profile_id.to_string().into(),
                        profile_name: row.profile_name.into(),
                        profile_index: forwarding_profile_indices
                            .get(&row.profile_id)
                            .copied()
                            .unwrap_or(-1),
                        history_index: row.history_index as i32,
                        mode: row.mode.into(),
                        listen: row.listen.into(),
                        target: row.target.into(),
                        enabled: row.enabled,
                        connected: row.connected,
                    })
                    .collect::<Vec<_>>(),
            );
            ui.set_forwarding_manager_profiles(ModelRc::new(VecModel::from(
                view.forwarding_profiles
                    .into_iter()
                    .map(|(id, name, platform)| ServerOption {
                        id: id.to_string().into(),
                        name: name.into(),
                        system_platform: platform.into(),
                    })
                    .collect::<Vec<_>>(),
            )));
            ui.set_settings_tab_id(settings_tab_id.into());
            apply_active_session_icon(&ui, view.active_session);
            apply_active_snapshot(&ui, view.snapshot, view.active_tab_id);
            #[cfg(target_os = "macos")]
            if ui.get_detached_window()
                && let Err(error) = update_macos_detached_system_icon(&ui)
            {
                warn!(%error, "failed to update detached macOS system icon");
            }
            apply_terminal_panes(&ui, view.terminal_panes, view.terminal_dividers);
            applied_view_count = applied_view_count.saturating_add(1);
        }
        for (weak, tabs) in tab_views {
            if let Some(ui) = weak.upgrade() {
                if apply_workspace_tab_rows(&ui, visible_workspace_tab_rows(tabs)) {
                    refresh_session_navigation(&ui, &state_for_ui);
                }
                applied_view_count = applied_view_count.saturating_add(1);
            }
        }
        for update in terminal_updates {
            let Some(ui) = update.ui.upgrade() else {
                continue;
            };
            let applied = apply_terminal_pane_updates(&ui, update.panes);
            if applied > 0 {
                request_terminal_native_redraw(&ui);
            }
            applied_pane_count = applied_pane_count.saturating_add(applied);
        }
        let follow_up = state_for_ui
            .lock()
            .map(|mut app| app.finish_ui_refresh(batch.generation))
            .unwrap_or(false);
        tracing::debug!(
            target: "ax_ssh::latency",
            event = "workspace-refresh",
            stage = "ui-applied",
            full = batch.full,
            view_count = applied_view_count,
            pane_count = applied_pane_count,
            dirty_terminal_count = batch.terminal_ids.len(),
            coalesced_refreshes = batch.coalesced_requests,
            views_built_us,
            ui_queue_us = duration_micros(
                ui_started_at.saturating_duration_since(dispatch_requested_at),
            ),
            ui_apply_us = duration_micros(ui_started_at.elapsed()),
            output_to_ui_us = batch
                .earliest_output_received_at
                .map(|received_at| duration_micros(received_at.elapsed())),
            "multi-window workspace views applied to UI"
        );
        if follow_up {
            schedule_pending_ui_refresh(&ui_for_follow_up, &state_for_ui, &router);
        }
    })
    .is_err()
    {
        if let Ok(mut app) = state.lock() {
            app.cancel_ui_refresh();
        }
        tracing::debug!(
            target: "ax_ssh::latency",
            event = "workspace-refresh",
            stage = "dispatch-rejected",
            "multi-window workspace refresh could not enter the UI event loop"
        );
    }
}

fn request_terminal_native_redraw(ui: &AppWindow) {
    // A model notification may not wake the native surface on every desktop backend.
    use slint::winit_030::WinitWindowAccessor;

    let _ = ui
        .window()
        .with_winit_window(|window| window.request_redraw());
}

pub(in crate::app) fn visible_workspace_tab_rows(
    tabs: Vec<WorkspaceTabSummary>,
) -> Vec<WorkspaceTabRow> {
    tabs.into_iter()
        .map(|tab| {
            let (spinner, title_without_spinner) = if tab.kind == "terminal" {
                split_tab_title_spinner(&tab.title)
            } else {
                ("", "")
            };
            WorkspaceTabRow {
                profile_id: tab
                    .profile_id
                    .map(|id| id.to_string())
                    .unwrap_or_default()
                    .into(),
                id: tab.id.to_string().into(),
                title_spinner: spinner.into(),
                title_without_spinner: title_without_spinner.into(),
                title: tab.title.into(),
                kind: tab.kind.into(),
                connected: tab.connected,
                latency_state: tab.latency.state.into(),
                latency_ms: tab.latency.milliseconds,
                latency_updated_at: tab.latency.updated_at.into(),
                system_release: tab.system_release.clone().unwrap_or_default().into(),
                system_platform: if let Some(icon) = tab
                    .system_icon
                    .as_deref()
                    .and_then(ax_ssh::config::system_icon_id)
                {
                    icon
                } else if tab.local {
                    local_system_platform()
                } else {
                    tab.system_release
                        .as_deref()
                        .map(system_platform)
                        .unwrap_or("")
                }
                .into(),
            }
        })
        .collect()
}

fn split_tab_title_spinner(title: &str) -> (&str, &str) {
    let Some(frame) = title.chars().next() else {
        return ("", "");
    };
    if !matches!(frame, '\u{2800}'..='\u{28ff}') {
        return ("", "");
    }
    let (spinner, rest) = title.split_at(frame.len_utf8());
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        (spinner, rest.trim_start())
    } else {
        ("", "")
    }
}

pub(super) fn local_system_platform() -> &'static str {
    system_icons::local_platform()
}

pub(super) fn apply_active_session_icon(ui: &AppWindow, session: Option<WorkspaceTabSummary>) {
    let row = visible_workspace_tab_rows(session.into_iter().collect()).pop();
    ui.set_active_tab_system_platform(
        row.as_ref()
            .map(|row| row.system_platform.clone())
            .unwrap_or_default(),
    );
    ui.set_active_tab_system_release(row.map(|row| row.system_release).unwrap_or_default());
}

pub(super) fn system_platform(release: &str) -> &'static str {
    system_icons::platform_for_release(release)
}

pub(super) fn apply_workspace_tab_rows(ui: &AppWindow, tabs: Vec<WorkspaceTabRow>) -> bool {
    let current = ui.get_workspace_tabs();
    let navigation_changed = !ui.get_detached_window()
        && (current.row_count() != tabs.len()
            || current.iter().zip(&tabs).any(|(old, new)| {
                old.id != new.id
                    || old.profile_id != new.profile_id
                    || (!new.profile_id.is_empty()
                        && sidebar_tab_title(&old) != sidebar_tab_title(new))
            }));
    if let Some(model) = refresh_workspace_rows(current, tabs, |old, new| old.id == new.id) {
        ui.set_workspace_tabs(model);
    }
    navigation_changed
}

pub(super) fn apply_forwarding_manager_rows(ui: &AppWindow, rows: Vec<ForwardingManagerRow>) {
    // A menu belongs to its ListView row. Keep that row alive for status updates,
    // and replace it when the rule at that position changes.
    if let Some(model) =
        refresh_workspace_rows(ui.get_forwarding_manager_rows(), rows, |old, new| {
            old.profile_id == new.profile_id
                && old.history_index == new.history_index
                && old.mode == new.mode
                && old.listen == new.listen
                && old.target == new.target
        })
    {
        ui.set_forwarding_manager_rows(model);
    }
}

fn refresh_workspace_rows<T: Clone + PartialEq + 'static>(
    current: ModelRc<T>,
    rows: Vec<T>,
    same_identity: impl Fn(&T, &T) -> bool,
) -> Option<ModelRc<T>> {
    if current.row_count() == rows.len()
        && rows.iter().enumerate().all(|(index, row)| {
            current
                .row_data(index)
                .is_some_and(|existing| same_identity(&existing, row))
        })
    {
        for (index, row) in rows.into_iter().enumerate() {
            if current
                .row_data(index)
                .is_none_or(|existing| existing != row)
            {
                current.set_row_data(index, row);
            }
        }
        return None;
    }

    Some(ModelRc::new(VecModel::from(rows)))
}

fn apply_menu_workspace_state(
    ui: &AppWindow,
    active_kind: &str,
    tab_count: usize,
    has_active_tab: bool,
) {
    let terminal_active = active_kind == "terminal";
    if ui.get_menu_terminal_active() != terminal_active {
        ui.set_menu_terminal_active(terminal_active);
    }
    let has_multiple_tabs = tab_count > 1;
    if ui.get_menu_has_multiple_tabs() != has_multiple_tabs {
        ui.set_menu_has_multiple_tabs(has_multiple_tabs);
    }
    if ui.get_menu_has_active_tab() != has_active_tab {
        ui.set_menu_has_active_tab(has_active_tab);
    }
}
