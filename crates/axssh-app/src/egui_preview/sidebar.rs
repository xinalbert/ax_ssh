//! Saved profiles and links to the workspace's existing tabs.

use std::collections::HashSet;

use axssh_config::config::{
    MAX_SIDEBAR_WIDTH, MIN_SIDEBAR_WIDTH, SessionProfile, SessionStore, ThemePalette,
    system_icon_id,
};
use eframe::egui::{self, AtomExt as _, Button, Response, WidgetInfo, WidgetType};
use uuid::Uuid;

use crate::session_groups::{profile_sidebar_details, profile_sidebar_endpoint, session_groups};

use super::color;
use icons::Icons;

mod icons;
mod menu;
pub(super) use menu::Management;

const RAIL_WIDTH: f32 = 74.0;
const ROW_HEIGHT: f32 = 27.0;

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
    Manage(Management),
}

struct SavedServer {
    profile: SessionProfile,
    icon: Option<&'static str>,
    endpoint: String,
    details: String,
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
    icons: Icons,
    local_icon: Option<&'static str>,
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
                        let details = profile_sidebar_details(profile);
                        let searchable =
                            format!("{}\n{details}\n{endpoint}", profile.name).to_lowercase();
                        SavedServer {
                            profile: profile.clone(),
                            icon: profile
                                .system_icon_override
                                .as_deref()
                                .and_then(system_icon_id)
                                .or_else(|| {
                                    profile.cached_system()?.icon_id().and_then(system_icon_id)
                                }),
                            endpoint,
                            details,
                            searchable,
                        }
                    })
                    .collect(),
            })
            .collect();
        Self {
            groups,
            icons: Icons::new(store.settings.appearance.system_icons_follow_theme),
            local_icon: store
                .settings
                .appearance
                .local_shell_icon_override
                .as_deref()
                .and_then(system_icon_id)
                .or_else(|| system_icon_id(std::env::consts::OS)),
            compact: false,
            filter: String::new(),
            focus_search: false,
            disclosure: Disclosure::default(),
            search_disclosure: Disclosure::default(),
        }
    }

    pub(super) fn load_icons(&mut self) {
        let ids = self
            .groups
            .iter()
            .flat_map(|group| group.servers.iter().filter_map(|server| server.icon));
        self.icons.load(self.local_icon.into_iter().chain(ids));
    }

    pub(super) fn upload_icons(&mut self, context: &egui::Context) {
        self.icons.upload(context);
    }

    pub(super) fn replace_profiles(&mut self, mut updated: Self, ctx: &egui::Context) {
        updated.upload_icons(ctx);
        self.groups = updated.groups;
        self.icons = updated.icons;
        self.local_icon = updated.local_icon;
        for disclosure in [&mut self.disclosure, &mut self.search_disclosure] {
            disclosure
                .collapsed_groups
                .retain(|name| self.groups.iter().any(|group| &group.name == name));
            disclosure.collapsed_servers.retain(|id| {
                self.groups
                    .iter()
                    .any(|group| group.servers.iter().any(|server| server.profile.id == *id))
            });
        }
    }

    pub(super) fn panel(&self, ui: &egui::Ui, palette: &ThemePalette, width: u16) -> egui::Panel {
        let frame = egui::Frame::new();
        if self.compact {
            return egui::Panel::left("session_navigation_rail")
                .exact_size(RAIL_WIDTH)
                .frame(frame.fill(color(&palette.panel_alt)).inner_margin(5));
        }

        let min_width = f32::from(MIN_SIDEBAR_WIDTH);
        let max_width =
            f32::from(MAX_SIDEBAR_WIDTH).min((ui.available_width() - 200.0).max(min_width));
        egui::Panel::left("session_navigation")
            .default_size(f32::from(width).clamp(min_width, max_width))
            .size_range(min_width..=max_width)
            .frame(frame.fill(color(&palette.panel)).inner_margin(8))
    }

    pub(super) fn profile(&self, id: Uuid) -> Option<&SessionProfile> {
        self.groups
            .iter()
            .flat_map(|group| &group.servers)
            .find(|server| server.profile.id == id)
            .map(|server| &server.profile)
    }

    pub(super) fn named_groups(&self) -> impl Iterator<Item = &str> {
        self.groups
            .iter()
            .map(|group| group.name.as_str())
            .filter(|name| !name.is_empty())
    }

    pub(super) fn toggle(&mut self) {
        if self.compact {
            self.focus_search();
        } else {
            self.compact = true;
        }
    }

    pub(super) fn focus_search(&mut self) {
        self.compact = false;
        self.focus_search = true;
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
            self.toggle();
            ui.ctx().request_repaint();
        }

        ui.separator();
        let icon = self.icons.atom(self.local_icon, ">_");
        let shell = if compact {
            Button::new(icon)
        } else {
            let mut title = egui::text::LayoutJob::default();
            title.append(
                "Local Shell\n",
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::new(14.0, bold_family()),
                    color: egui::Color32::PLACEHOLDER,
                    ..Default::default()
                },
            );
            title.append(
                "Open a new local shell",
                0.0,
                egui::TextFormat {
                    font_id: egui::TextStyle::Small.resolve(ui.style()),
                    color: ui.visuals().weak_text_color(),
                    ..Default::default()
                },
            );
            let gap = 8.0;
            let padding = 2.0 * (gap + ui.spacing().button_padding.x);
            title.wrap.max_width = (ui.available_width() - icons::LOGICAL_SIZE - padding).max(0.0);
            title.wrap.max_rows = 2;
            let title = ui.fonts_mut(|fonts| fonts.layout_job(title));
            Button::new((icon, egui::WidgetText::from(title)))
                .right_text(())
                .gap(gap)
        };
        let open_local = describe(
            ui.add_enabled(
                can_connect,
                shell
                    .frame_when_inactive(false)
                    .image_tint_follows_text_color(self.icons.follow_theme)
                    .min_size(egui::vec2(
                        ui.available_width(),
                        if compact { ROW_HEIGHT } else { 46.0 },
                    )),
            ),
            "Open a new local shell",
            can_connect,
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked();
        let mut action = open_local.then_some(Action::LocalShell);

        if !compact {
            ui.horizontal(|ui| {
                let clear_size = [22.0, 26.0];
                let can_clear = !self.filter.is_empty();
                let width = if can_clear {
                    ui.available_width() - clear_size[0] - ui.spacing().item_spacing.x
                } else {
                    ui.available_width()
                };
                let input = ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text("Search connections…")
                        .char_limit(128)
                        .margin(egui::Margin::symmetric(8, 6))
                        .desired_width(width),
                );
                if std::mem::take(&mut self.focus_search) {
                    input.request_focus();
                }
                if input.changed() {
                    self.search_disclosure = Disclosure::default();
                }
                if can_clear
                    && describe(
                        ui.add_sized(clear_size, Button::new("×").truncate()),
                        "Clear search",
                        true,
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
        let list_menu = ui.interact(
            ui.available_rect_before_wrap(),
            ui.id().with("saved-servers-menu"),
            egui::Sense::click(),
        );
        list_menu.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Button, true, "Saved server list actions")
        });
        egui::ScrollArea::vertical()
            .id_salt("session-list")
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.visuals_mut().indent_has_left_vline = compact;
                ui.visuals_mut().interact_cursor = Some(egui::CursorIcon::PointingHand);
                let mut shown = false;
                for group in &self.groups {
                    let rows = group.matching_servers(&query, links);
                    if !query.is_empty()
                        && rows.is_empty()
                        && !group.label().to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    if shown && !compact {
                        ui.add_space(7.0);
                    }
                    shown = true;
                    ui.push_id(&group.name, |ui| {
                        let group_action = show_group(
                            ui,
                            group,
                            &rows,
                            disclosure,
                            &self.icons,
                            compact,
                            can_connect,
                        );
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
        menu::background(&list_menu, &mut action);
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
    icons: &Icons,
    compact: bool,
    can_connect: bool,
) -> Option<Action> {
    let open = disclosure.group_open(&group.name);
    let active = rows
        .iter()
        .any(|row| row.children.iter().any(|link| link.active));
    let arrow = disclosure_arrow(open);
    let button = if compact {
        Button::selectable(active, format!("{arrow}  \u{f114}"))
    } else {
        Button::selectable(
            active,
            (
                arrow,
                egui::RichText::new("\u{f114}").size(18.0).weak(),
                bold(group.label()).atom_shrink(true),
            ),
        )
        .right_text(
            egui::RichText::new(group.servers.len().to_string())
                .small()
                .weak(),
        )
        .gap(6.0)
    };
    let description = format!(
        "{} {} group",
        if open { "Collapse" } else { "Expand" },
        group.label()
    );
    let response = ui.add(
        button
            .truncate()
            .min_size(egui::vec2(ui.available_width(), ROW_HEIGHT)),
    );
    let heading = response.rect;
    let response = describe(response, &description, true);
    if response.clicked() {
        disclosure.toggle_group(&group.name);
    }
    let mut action = None;
    menu::group(&response, &group.name, &mut action);
    if disclosure.group_open(&group.name) && !rows.is_empty() {
        ui.spacing_mut().indent = if compact { 4.0 } else { 22.0 };
        ui.indent("group-profiles", |ui| {
            let guide_x = heading.left() + 13.0;
            let mut last_y = heading.bottom();
            for row in rows {
                let (server_action, rect, branch_end) = ui
                    .push_id(row.server.profile.id, |ui| {
                        show_server(ui, row, disclosure, icons, compact, can_connect)
                    })
                    .inner;
                action = action.take().or(server_action);
                last_y = rect.center().y;
                if !compact {
                    ui.painter()
                        .hline(guide_x..=branch_end, last_y, branch_stroke(ui));
                }
            }
            if !compact {
                ui.painter()
                    .vline(guide_x, heading.bottom()..=last_y, branch_stroke(ui));
            }
        });
    }
    action
}

fn show_server(
    ui: &mut egui::Ui,
    row: &ServerRow<'_>,
    disclosure: &mut Disclosure,
    icons: &Icons,
    compact: bool,
    can_connect: bool,
) -> (Option<Action>, egui::Rect, f32) {
    let profile = &row.server.profile;
    let ssh = profile.ssh().is_some();
    let allowed = ssh && can_connect;
    let active = row.children.iter().any(|link| link.active);
    let mut action = None;
    let row_ui = ui.horizontal(|ui| {
        let toggle_size = [15.0, ROW_HEIGHT];
        if !row.children.is_empty() {
            let open = disclosure.server_open(profile.id);
            let label = format!(
                "{} connections for {}",
                if open { "Hide" } else { "Show" },
                profile.name
            );
            let toggle = ui.add_sized(
                toggle_size,
                Button::new(disclosure_arrow(open)).frame(false).truncate(),
            );
            if describe(toggle, &label, true).clicked() {
                disclosure.toggle_server(profile.id);
            }
        } else {
            ui.allocate_space(egui::vec2(toggle_size[0], 0.0));
        }
        let sftp_width = 18.0;
        let width = if compact && ssh {
            (ui.available_width() - sftp_width - ui.spacing().item_spacing.x).max(16.0)
        } else {
            ui.available_width()
        };
        let icon = icons.atom(row.server.icon, "\u{f233}");
        let button = if compact {
            Button::selectable(active, icon)
        } else {
            let endpoint = egui::RichText::new(&row.server.endpoint)
                .small()
                .weak()
                .atom_max_width(70.0_f32.min(width * 0.45));
            Button::selectable(active, (icon, bold(&profile.name).atom_shrink(true)))
                .right_text(endpoint)
                .gap(6.0)
        };
        let connect = ui.add(
            button
                .truncate()
                .min_size(egui::vec2(width, ROW_HEIGHT))
                .image_tint_follows_text_color(icons.follow_theme),
        );
        let label = if allowed {
            format!("Connect to {}", profile.name)
        } else {
            format!("Actions for {}", profile.name)
        };
        connect.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, active, &label));
        let tooltip = |ui: &mut egui::Ui| {
            ui.set_max_width(320.0);
            ui.label(bold(&profile.name));
            ui.label(&row.server.details);
            if !ssh {
                ui.weak("This protocol opens in the Slint frontend");
            } else if !can_connect {
                ui.weak("Close a tab to open another connection");
            }
        };
        let connect = connect.on_hover_ui(tooltip);
        if allowed && connect.clicked() {
            action = Some(Action::Connect(profile.id, Kind::Ssh));
        }
        menu::server(&connect, profile, allowed, &mut action);

        if compact && ssh {
            let button = Button::new("⇄")
                .truncate()
                .min_size(egui::vec2(sftp_width, ROW_HEIGHT));
            let sftp = ui.add_enabled(allowed, button);
            if describe(sftp, &format!("Open SFTP for {}", profile.name), allowed).clicked() {
                action = Some(Action::Connect(profile.id, Kind::Sftp));
            }
        }
        if row.children.is_empty() {
            connect.rect.left() + ui.spacing().button_padding.x
        } else {
            ui.min_rect().left() + 1.0
        }
    });
    let line = row_ui.response.rect;
    if !row.children.is_empty() && disclosure.server_open(profile.id) {
        ui.spacing_mut().indent = if compact { 8.0 } else { 24.0 };
        ui.indent("open-tabs", |ui| {
            let guide_x = line.left() + 7.0;
            let mut last_y = line.bottom();
            for link in &row.children {
                let (tab_action, rect) =
                    ui.push_id(link.id, |ui| show_link(ui, link, compact)).inner;
                action = action.take().or(tab_action);
                last_y = rect.center().y;
                if !compact {
                    ui.painter()
                        .hline(guide_x..=rect.left() + 1.0, last_y, branch_stroke(ui));
                }
            }
            if !compact {
                ui.painter()
                    .vline(guide_x, line.bottom()..=last_y, branch_stroke(ui));
            }
        });
    }
    (action, line, row_ui.inner)
}

fn show_link(ui: &mut egui::Ui, link: &Link<'_>, compact: bool) -> (Option<Action>, egui::Rect) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().button_padding.x = 3.0;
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
        let mut width = ui.available_width();
        let mut button = Button::selectable(link.active, caption).truncate();
        if compact {
            width -= close_width + ui.spacing().item_spacing.x;
        } else {
            button = button.right_text(());
        }
        let select = ui.add(button.min_size(egui::vec2(width, ROW_HEIGHT)));
        let label = format!("Switch to tab {number} {}", link.title);
        select.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, link.active, &label));
        let select = select.on_hover_text(format!(
            "{label}\n{} · {}",
            link.kind.label(),
            link.state.label()
        ));
        let mut action = select.clicked().then_some(Action::Activate(link.id));
        if compact {
            let close = ui.add_sized(
                [close_width, ROW_HEIGHT],
                Button::new("×").small().truncate(),
            );
            if describe(close, &format!("Close tab {number} {}", link.title), true).clicked() {
                action = Some(Action::Close(link.id));
            }
        }
        row_menu(&select).show(|ui| {
            if ui.button("Close tab").clicked() {
                action = Some(Action::Close(link.id));
                ui.close();
            }
        });
        action
    });
    (row.inner, row.response.rect)
}

fn row_menu(response: &Response) -> egui::Popup<'_> {
    context_menu(response, response.rect.left_bottom())
}

fn context_menu(response: &Response, keyboard_position: egui::Pos2) -> egui::Popup<'_> {
    let key = egui::Id::new("sidebar-keyboard-menu");
    let keyboard = response.has_focus()
        && response
            .ctx
            .input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::F10));
    if keyboard || response.secondary_clicked() {
        response.ctx.data_mut(|data| {
            data.insert_temp(key, keyboard.then_some(response.id));
        });
    }
    let keyboard_anchor = response
        .ctx
        .data(|data| data.get_temp::<Option<egui::Id>>(key).flatten() == Some(response.id));
    let mut menu = egui::Popup::context_menu(response);
    if keyboard_anchor {
        menu = menu.anchor(keyboard_position);
    }
    if keyboard {
        menu = menu.open_memory(Some(egui::SetOpenCommand::Bool(true)));
    }
    menu
}

fn branch_stroke(ui: &egui::Ui) -> egui::Stroke {
    ui.visuals().widgets.noninteractive.bg_stroke
}

fn bold_family() -> egui::FontFamily {
    egui::FontFamily::Name("AxSSH bold".into())
}

fn bold(value: &str) -> egui::RichText {
    egui::RichText::new(value).family(bold_family())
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
