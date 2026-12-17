use super::*;

pub(super) fn terminal_select_all_shortcut_for_platform(apple_platform: bool) -> &'static str {
    if apple_platform {
        "Cmd+A"
    } else {
        "Ctrl+Shift+A"
    }
}

pub(in crate::app) fn session_group_rows(
    sessions: &SessionStore,
    filter: &str,
    profile_releases: &HashMap<Uuid, String>,
) -> Vec<SessionGroupRow> {
    session_group_rows_with_tabs(sessions, filter, profile_releases, std::iter::empty())
}

pub(super) fn sidebar_tab_title(tab: &WorkspaceTabRow) -> &str {
    if tab.title_spinner.is_empty() {
        tab.title.as_str()
    } else {
        tab.title_without_spinner.as_str()
    }
}

pub(super) fn session_group_rows_with_tabs(
    sessions: &SessionStore,
    filter: &str,
    profile_releases: &HashMap<Uuid, String>,
    tabs: impl Iterator<Item = WorkspaceTabRow>,
) -> Vec<SessionGroupRow> {
    let filter = filter.trim().to_lowercase();
    let mut links_by_profile = HashMap::<SharedString, Vec<(OpenSessionRow, bool)>>::new();
    for (index, tab) in tabs.enumerate() {
        if !tab.profile_id.is_empty() {
            let title = sidebar_tab_title(&tab);
            let matches = filter.is_empty() || title.to_lowercase().contains(&filter);
            let short_label = format!("#{}", index + 1);
            let label = format!("{short_label}  {title}").into();
            links_by_profile.entry(tab.profile_id).or_default().push((
                OpenSessionRow {
                    id: tab.id,
                    short_label: short_label.into(),
                    label,
                },
                matches,
            ));
        }
    }
    session_groups(sessions)
        .into_iter()
        .filter_map(|group| {
            let group_name = group.name;
            let display_name = if group_name.is_empty() {
                "Ungrouped".to_owned()
            } else {
                group_name.clone()
            };
            let group_matches = !filter.is_empty() && display_name.to_lowercase().contains(&filter);
            let profiles = group
                .profiles
                .into_iter()
                .filter_map(|profile| {
                    let id: SharedString = profile.id.to_string().into();
                    let details = profile_sidebar_details(profile);
                    let endpoint = profile_sidebar_endpoint(
                        profile,
                        &sessions.settings.workspace.session_mask_character,
                    );
                    let profile_matches = filter.is_empty()
                        || group_matches
                        || profile.name.to_lowercase().contains(&filter)
                        || details.to_lowercase().contains(&filter)
                        || endpoint.to_lowercase().contains(&filter);
                    let links = links_by_profile
                        .remove(&id)
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|(link, matches)| (profile_matches || matches).then_some(link))
                        .collect::<Vec<_>>();
                    if !profile_matches && links.is_empty() {
                        return None;
                    }
                    Some(SessionProfileRow {
                        links: if links.is_empty() {
                            ModelRc::default()
                        } else {
                            ModelRc::new(VecModel::from(links))
                        },
                        id,
                        name: profile.name.clone().into(),
                        details: details.into(),
                        endpoint: endpoint.into(),
                        system_platform: profile_system_platform(profile, profile_releases).into(),
                        sftp_enabled: profile.ssh().is_some(),
                    })
                })
                .collect::<Vec<_>>();
            if !filter.is_empty() && !group_matches && profiles.is_empty() {
                return None;
            }
            Some(SessionGroupRow {
                group_name: group_name.into(),
                name: display_name.clone().into(),
                profiles: ModelRc::new(VecModel::from(profiles)),
            })
        })
        .collect()
}

pub(in crate::app) fn session_filter_changed(filter: &str, state: &Arc<Mutex<AppState>>) {
    let Ok(mut app) = state.lock() else {
        return;
    };
    app.session_filter = filter
        .chars()
        .filter(|character| !character.is_control())
        .take(128)
        .collect();
}

pub(in crate::app) fn connection_option_rows(
    sessions: &SessionStore,
    profile_releases: &HashMap<Uuid, String>,
) -> Vec<ConnectableSessionRow> {
    sessions
        .sessions
        .iter()
        .map(|profile| ConnectableSessionRow {
            id: profile.id.to_string().into(),
            name: profile.name.clone().into(),
            endpoint: profile_sidebar_endpoint(
                profile,
                &sessions.settings.workspace.session_mask_character,
            )
            .into(),
            system_platform: profile_system_platform(profile, profile_releases).into(),
        })
        .collect()
}

pub(in crate::app) fn filter_connection_options(
    options: ModelRc<ConnectableSessionRow>,
    query: SharedString,
) -> ModelRc<ConnectableSessionRow> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return options;
    }
    ModelRc::new(VecModel::from(
        options
            .iter()
            .filter(|option| {
                option.name.to_lowercase().contains(&query)
                    || option.endpoint.to_lowercase().contains(&query)
            })
            .collect::<Vec<_>>(),
    ))
}

pub(in crate::app) fn forwarding_manager_profiles(
    sessions: &SessionStore,
    profile_releases: &HashMap<Uuid, String>,
) -> Vec<(Uuid, String, &'static str)> {
    sessions
        .sessions
        .iter()
        .filter(|profile| profile.ssh().is_some())
        .map(|profile| {
            let label = if profile.group_name.is_empty() {
                profile.name.clone()
            } else {
                format!("{} / {}", profile.group_name, profile.name)
            };
            (
                profile.id,
                label,
                profile_system_platform(profile, profile_releases),
            )
        })
        .collect()
}

fn profile_system_platform(
    profile: &SessionProfile,
    profile_releases: &HashMap<Uuid, String>,
) -> &'static str {
    profile
        .system_icon_override
        .as_deref()
        .and_then(ax_ssh::config::system_icon_id)
        .or_else(|| {
            profile
                .cached_system()
                .and_then(system_icons::platform_for_detection)
        })
        .or_else(|| {
            profile_releases
                .get(&profile.id)
                .map(|release| system_platform(release))
        })
        .unwrap_or("")
}

pub(in crate::app) fn group_option_rows(sessions: &SessionStore) -> Vec<SharedString> {
    group_options(sessions)
        .into_iter()
        .map(SharedString::from)
        .collect()
}

pub(in crate::app) fn shell_option_rows(settings: &AppSettings) -> Vec<SharedString> {
    settings
        .terminal
        .known_shells
        .iter()
        .cloned()
        .map(SharedString::from)
        .collect()
}

pub(in crate::app) fn font_option_rows(
    selected: &str,
    system_families: &[String],
) -> Vec<SharedString> {
    font_options(selected, system_families)
        .into_iter()
        .map(SharedString::from)
        .collect()
}

pub(in crate::app) fn refresh_session_models(
    ui: &slint::Weak<AppWindow>,
    state: &Arc<Mutex<AppState>>,
) {
    // A connection may be monitored from a detached window, but navigation
    // belongs only to the main window.
    let ui = global_window_router()
        .and_then(|router| router.main_ui())
        .unwrap_or_else(|| ui.clone());
    let state = Arc::clone(state);
    dispatch_ui(&ui, move |ui| {
        let (rows, groups, options, filter) = match state.lock() {
            Ok(app) => {
                let profile_releases = app.profile_system_releases();
                (
                    session_group_rows_with_tabs(
                        &app.sessions,
                        &app.session_filter,
                        &profile_releases,
                        ui.get_workspace_tabs().iter(),
                    ),
                    group_option_rows(&app.sessions),
                    connection_option_rows(&app.sessions, &profile_releases),
                    app.session_filter.clone(),
                )
            }
            Err(_) => {
                ui.set_status("State lock poisoned".into());
                return;
            }
        };
        apply_session_group_rows(ui, rows);
        ui.set_session_filter(filter.into());
        ui.set_group_options(ModelRc::new(VecModel::from(groups)));
        ui.set_connection_options(ModelRc::new(VecModel::from(options)));
    });
}

pub(super) fn refresh_session_navigation(ui: &AppWindow, state: &Mutex<AppState>) {
    let rows = match state.lock() {
        Ok(app) => session_group_rows_with_tabs(
            &app.sessions,
            &app.session_filter,
            &app.profile_system_releases(),
            ui.get_workspace_tabs().iter(),
        ),
        Err(_) => {
            ui.set_status("State lock poisoned".into());
            return;
        }
    };
    apply_session_group_rows(ui, rows);
}

pub(super) fn apply_session_group_rows(ui: &AppWindow, rows: Vec<SessionGroupRow>) {
    if !update_session_group_model(&ui.get_sessions(), &rows) {
        ui.set_sessions(ModelRc::new(VecModel::from(rows)));
    }
}

pub(super) fn update_session_group_model(
    current: &ModelRc<SessionGroupRow>,
    rows: &[SessionGroupRow],
) -> bool {
    let Some(model) = current.as_any().downcast_ref::<VecModel<SessionGroupRow>>() else {
        return false;
    };
    if current.row_count() != rows.len()
        || current
            .iter()
            .zip(rows)
            .any(|(previous, next)| previous.group_name != next.group_name)
    {
        return false;
    }
    // Preserve nested repeaters when a refresh changes data for the same servers.
    for (index, row) in rows.iter().enumerate() {
        let Some(previous) = current.row_data(index) else {
            return false;
        };
        let mut next = row.clone();
        if update_session_profile_model(&previous.profiles, &row.profiles) {
            next.profiles = previous.profiles.clone();
        }
        if previous != next {
            model.set_row_data(index, next);
        }
    }
    true
}

fn update_session_profile_model(
    current: &ModelRc<SessionProfileRow>,
    next: &ModelRc<SessionProfileRow>,
) -> bool {
    let Some(model) = current
        .as_any()
        .downcast_ref::<VecModel<SessionProfileRow>>()
    else {
        return false;
    };
    if current.row_count() != next.row_count()
        || current
            .iter()
            .zip(next.iter())
            .any(|(old, new)| old.id != new.id)
    {
        return false;
    }
    for (index, (mut old, new)) in current.iter().zip(next.iter()).enumerate() {
        if old.links.iter().eq(new.links.iter()) {
            old.links = new.links.clone();
        }
        if old != new {
            model.set_row_data(index, new);
        }
    }
    true
}
