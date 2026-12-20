//! Saved profiles and links to the workspace's existing tabs.

use std::collections::HashSet;

use axssh_config::config::{SessionProfile, SessionStore};
use eframe::egui::{self, Button, Response, WidgetInfo, WidgetType};
use uuid::Uuid;

use crate::session_groups::{
    profile_endpoint, profile_sidebar_details, profile_sidebar_endpoint, session_groups,
};

pub(super) const RAIL_WIDTH: f32 = 74.0;

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Ssh,
    Sftp,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Ssh => "SSH",
            Self::Sftp => "SFTP",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum State {
    Connecting,
    Connected,
    Ended,
}

impl State {
    fn label(self) -> &'static str {
        match self {
            Self::Connecting => "Connecting",
            Self::Connected => "Connected",
            Self::Ended => "Disconnected",
        }
    }
}

pub(super) struct Link<'a> {
    pub(super) id: u64,
    pub(super) profile_id: Uuid,
    pub(super) number: usize,
    pub(super) title: &'a str,
    pub(super) kind: Kind,
    pub(super) state: State,
    pub(super) active: bool,
}

pub(super) enum Action {
    LocalShell,
    Connect(Uuid, Kind),
    Activate(u64),
    Close(u64),
}

struct SavedServer {
    profile: SessionProfile,
    endpoint: String,
    searchable: String,
}

struct SavedGroup {
    name: String,
    servers: Vec<SavedServer>,
}

impl SavedGroup {
    fn label(&self) -> &str {
        if self.name.is_empty() {
            "Ungrouped"
        } else {
            &self.name
        }
    }

    fn matching_servers<'a>(&'a self, query: &str, links: &'a [Link<'a>]) -> Vec<ServerRow<'a>> {
        let group_matches = self.label().to_lowercase().contains(query);
        self.servers
            .iter()
            .filter_map(|server| {
                let matches = group_matches || server.searchable.contains(query);
                let children = links
                    .iter()
                    .filter(|link| link.profile_id == server.profile.id)
                    .filter(|link| {
                        matches
                            || link.title.to_lowercase().contains(query)
                            || format!("#{}", link.number).contains(query)
                    })
                    .collect::<Vec<_>>();
                (matches || !children.is_empty()).then_some(ServerRow { server, children })
            })
            .collect()
    }
}

struct ServerRow<'a> {
    server: &'a SavedServer,
    children: Vec<&'a Link<'a>>,
}

#[derive(Default)]
struct Disclosure {
    collapsed_groups: HashSet<String>,
    collapsed_servers: HashSet<Uuid>,
}

impl Disclosure {
    fn group_open(&self, name: &str) -> bool {
        !self.collapsed_groups.contains(name)
    }

    fn server_open(&self, id: Uuid) -> bool {
        !self.collapsed_servers.contains(&id)
    }

    fn toggle_group(&mut self, name: &str) {
        if !self.collapsed_groups.remove(name) {
            self.collapsed_groups.insert(name.to_owned());
        }
    }

    fn toggle_server(&mut self, id: Uuid) {
        if !self.collapsed_servers.remove(&id) {
            self.collapsed_servers.insert(id);
        }
    }
}

pub(super) struct Sidebar {
    groups: Vec<SavedGroup>,
    compact: bool,
    filter: String,
    focus_search: bool,
    disclosure: Disclosure,
    search_disclosure: Disclosure,
}

impl Sidebar {
    pub(super) fn new(store: &SessionStore) -> Self {
        let mask = &store.settings.workspace.session_mask_character;
        let groups = session_groups(store)
            .into_iter()
            .map(|group| SavedGroup {
                name: group.name,
                servers: group
                    .profiles
                    .into_iter()
                    .map(|profile| {
                        let endpoint = profile_sidebar_endpoint(profile, mask);
                        let searchable = format!(
                            "{}\n{}\n{endpoint}",
                            profile.name,
                            profile_sidebar_details(profile),
                        )
                        .to_lowercase();
                        SavedServer {
                            profile: profile.clone(),
                            endpoint,
                            searchable,
                        }
                    })
                    .collect(),
            })
            .collect();
        Self {
            groups,
            compact: false,
            filter: String::new(),
            focus_search: false,
            disclosure: Disclosure::default(),
            search_disclosure: Disclosure::default(),
        }
    }

    pub(super) fn compact(&self) -> bool {
        self.compact
    }

    pub(super) fn profile(&self, id: Uuid) -> Option<&SessionProfile> {
        self.groups
            .iter()
            .flat_map(|group| &group.servers)
            .find(|server| server.profile.id == id)
            .map(|server| &server.profile)
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        links: &[Link<'_>],
        can_connect: bool,
    ) -> Option<Action> {
        let compact = self.compact;
        if compact {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding.x = 2.0;
        }

        let toggle = if compact {
            ui.add_sized([ui.available_width(), 24.0], Button::new("›").frame(false))
        } else {
            ui.horizontal(|ui| {
                ui.strong("Sessions");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.button("‹")
                })
                .inner
            })
            .inner
        };
        let label = if compact {
            "Expand session sidebar"
        } else {
            "Collapse session sidebar"
        };
        if describe(toggle, label, true).clicked() {
            self.compact = !compact;
            self.focus_search = compact;
            ui.ctx().request_repaint();
        }

        let shell = if compact { ">_" } else { "Local Shell" };
        let open_local = describe(
            ui.add_enabled(
                can_connect,
                Button::new(shell).min_size(egui::vec2(ui.available_width(), 24.0)),
            ),
            "Open a new local shell",
            can_connect,
        )
        .clicked();
        let mut action = open_local.then_some(Action::LocalShell);

        if !compact {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 27.0).max(40.0);
                let input = ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text("Search servers and tabs")
                        .char_limit(128)
                        .desired_width(width),
                );
                if std::mem::take(&mut self.focus_search) {
                    input.request_focus();
                }
                if input.changed() {
                    self.search_disclosure = Disclosure::default();
                }
                let can_clear = !self.filter.is_empty();
                if describe(
                    ui.add_enabled(can_clear, Button::new("×")),
                    "Clear search",
                    can_clear,
                )
                .clicked()
                {
                    self.clear_search();
                    input.request_focus();
                }
            });
        } else if !self.filter.trim().is_empty()
            && describe(ui.button("×"), "Clear sidebar search", true).clicked()
        {
            self.clear_search();
        }
        ui.separator();

        let query = self.filter.trim().to_lowercase();
        let disclosure = if query.is_empty() {
            &mut self.disclosure
        } else {
            &mut self.search_disclosure
        };
        egui::ScrollArea::vertical()
            .id_salt("session-list")
            .show(ui, |ui| {
                let mut shown = false;
                for group in &self.groups {
                    let rows = group.matching_servers(&query, links);
                    if !query.is_empty()
                        && rows.is_empty()
                        && !group.label().to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    shown = true;
                    ui.push_id(&group.name, |ui| {
                        let group_action =
                            show_group(ui, group, &rows, disclosure, compact, can_connect);
                        action = action.take().or(group_action);
                    });
                }
                if !shown {
                    let message = if query.is_empty() {
                        "No saved servers"
                    } else {
                        "No matching servers or tabs"
                    };
                    if compact {
                        describe(ui.add_enabled(false, Button::new("–")), message, false);
                    } else {
                        ui.weak(message);
                    }
                }
            });
        action
    }

    fn clear_search(&mut self) {
        self.filter.clear();
        self.search_disclosure = Disclosure::default();
    }
}

fn show_group(
    ui: &mut egui::Ui,
    group: &SavedGroup,
    rows: &[ServerRow<'_>],
    disclosure: &mut Disclosure,
    compact: bool,
    can_connect: bool,
) -> Option<Action> {
    let open = disclosure.group_open(&group.name);
    let active = rows
        .iter()
        .any(|row| row.children.iter().any(|link| link.active));
    let arrow = disclosure_arrow(open);
    let label = if compact {
        format!("{arrow}  \u{f07b}")
    } else {
        format!("{arrow}  {}", group.label())
    };
    let description = format!(
        "{} {} group",
        if open { "Collapse" } else { "Expand" },
        group.label()
    );
    let response = ui.add(
        Button::selectable(active, label)
            .truncate()
            .min_size(egui::vec2(ui.available_width(), 24.0)),
    );
    if describe(response, &description, true).clicked() {
        disclosure.toggle_group(&group.name);
    }
    let mut action = None;
    if disclosure.group_open(&group.name) {
        ui.spacing_mut().indent = if compact { 4.0 } else { 12.0 };
        ui.indent("group-profiles", |ui| {
            ui.vertical(|ui| {
                for row in rows {
                    ui.push_id(row.server.profile.id, |ui| {
                        let server_action = show_server(ui, row, disclosure, compact, can_connect);
                        action = action.take().or(server_action);
                    });
                }
            });
        });
    }
    action
}

fn show_server(
    ui: &mut egui::Ui,
    row: &ServerRow<'_>,
    disclosure: &mut Disclosure,
    compact: bool,
    can_connect: bool,
) -> Option<Action> {
    let profile = &row.server.profile;
    let ssh = profile.ssh().is_some();
    let allowed = ssh && can_connect;
    let active = row.children.iter().any(|link| link.active);
    let mut action = None;
    let name = if compact { "\u{f233}" } else { &profile.name };
    ui.horizontal(|ui| {
        if !row.children.is_empty() {
            let open = disclosure.server_open(profile.id);
            let label = format!(
                "{} connections for {}",
                if open { "Hide" } else { "Show" },
                profile.name
            );
            let toggle = ui.add_sized(
                [15.0, 21.0],
                Button::new(disclosure_arrow(open)).frame(false),
            );
            if describe(toggle, &label, true).clicked() {
                disclosure.toggle_server(profile.id);
            }
        } else {
            ui.add_space(15.0);
        }
        let sftp_width = if compact { 18.0 } else { 43.0 };
        let width = if ssh {
            (ui.available_width() - sftp_width - ui.spacing().item_spacing.x).max(16.0)
        } else {
            ui.available_width()
        };
        let connect = ui
            .add_enabled_ui(allowed, |ui| {
                ui.add_sized([width, 22.0], Button::selectable(active, name).truncate())
            })
            .inner;
        let label = if ssh {
            format!("Connect to {}", profile.name)
        } else {
            format!("{} is unavailable in the egui preview", profile.name)
        };
        connect.widget_info(|| WidgetInfo::selected(WidgetType::Button, allowed, active, &label));
        let connect = connect.on_hover_text(format!("{label}\n{}", row.server.endpoint));
        if connect.clicked() {
            action = Some(Action::Connect(profile.id, Kind::Ssh));
        }
        connect.context_menu(|ui| {
            for (caption, kind) in [("Connect with SSH", Kind::Ssh), ("Open SFTP", Kind::Sftp)] {
                if ui.add_enabled(allowed, Button::new(caption)).clicked() {
                    action = Some(Action::Connect(profile.id, kind));
                    ui.close();
                }
            }
            if ui.button("Copy address").clicked() {
                ui.ctx().copy_text(profile_endpoint(profile));
                ui.close();
            }
        });

        if ssh {
            let caption = if compact { "⇄" } else { "SFTP" };
            let button = Button::new(caption)
                .truncate()
                .min_size(egui::vec2(sftp_width, 22.0));
            let sftp = ui.add_enabled(allowed, button);
            if describe(sftp, &format!("Open SFTP for {}", profile.name), allowed).clicked() {
                action = Some(Action::Connect(profile.id, Kind::Sftp));
            }
        }
    });
    if !compact {
        ui.horizontal(|ui| {
            ui.add_space(15.0);
            ui.add(
                egui::Label::new(egui::RichText::new(&row.server.endpoint).small().weak())
                    .truncate(),
            )
            .on_hover_text(&row.server.endpoint);
        });
    }
    if !row.children.is_empty() && disclosure.server_open(profile.id) {
        ui.spacing_mut().indent = if compact { 8.0 } else { 22.0 };
        ui.indent("open-tabs", |ui| {
            for link in &row.children {
                ui.push_id(link.id, |ui| {
                    let tab_action = show_link(ui, link, compact);
                    action = action.take().or(tab_action);
                });
            }
        });
    }
    action
}

fn show_link(ui: &mut egui::Ui, link: &Link<'_>, compact: bool) -> Option<Action> {
    ui.horizontal(|ui| {
        let number = link.number;
        let caption = if compact {
            format!("#{number}")
        } else {
            format!("#{number}  {}", link.title)
        };
        let caption = match (compact, link.state) {
            (false, State::Connecting) => format!("{caption} …"),
            (false, State::Ended) => format!("{caption} · Disconnected"),
            _ => caption,
        };
        let close_width = 18.0;
        let width = (ui.available_width() - close_width - ui.spacing().item_spacing.x).max(21.0);
        let select = ui.add_sized(
            [width, 21.0],
            Button::selectable(link.active, caption).truncate(),
        );
        let label = format!("Switch to tab {number} {}", link.title);
        select.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, link.active, &label));
        let select = select.on_hover_text(format!(
            "{label}\n{} · {}",
            link.kind.label(),
            link.state.label()
        ));
        let close = ui.add_sized([close_width, 21.0], Button::new("×").small().truncate());
        let close = describe(close, &format!("Close tab {number} {}", link.title), true);
        if close.clicked() {
            Some(Action::Close(link.id))
        } else {
            select.clicked().then_some(Action::Activate(link.id))
        }
    })
    .inner
}

fn describe(response: Response, label: &str, enabled: bool) -> Response {
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    response.on_hover_text(label)
}

fn disclosure_arrow(open: bool) -> &'static str {
    if open { "▾" } else { "▸" }
}

#[cfg(test)]
mod tests;
