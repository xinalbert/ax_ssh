//! Saved profiles and links to the workspace's existing tabs.

use std::collections::HashSet;

use axssh_config::config::{
    MAX_SIDEBAR_WIDTH, MIN_SIDEBAR_WIDTH, SessionProfile, SessionStore, ThemePalette,
    system_icon_id,
};
use eframe::egui::{self, Response, WidgetInfo, WidgetType};
use uuid::Uuid;

use crate::session_groups::{profile_sidebar_details, profile_sidebar_endpoint, session_groups};

use super::color;
use icons::Icons;
pub(super) use icons::SystemIcon;
use rows::{Colors, Tree};

mod icons;
mod menu;
mod rows;
pub(super) use menu::Management;

const RAIL_WIDTH: f32 = 52.0;
const SIDE_PADDING: i8 = 8;
pub(super) const CONNECTION_ICON_SIZE: f32 = 16.0;

pub(super) fn paint_default_connection_icon(
    painter: &egui::Painter,
    slot: egui::Rect,
    ink: egui::Color32,
) {
    let rect = slot.shrink2(egui::vec2(1.0, 2.5));
    let stroke = egui::Stroke::new(1.0, ink);
    painter.rect_stroke(rect, 3, stroke, egui::StrokeKind::Inside);
    painter.hline(rect.shrink(1.0).x_range(), rect.bottom() - 3.0, stroke);
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Terminal,
    Sftp,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Terminal => "Terminal",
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
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::Connecting => "tab-connecting",
            Self::Connected => "tab-connected",
            Self::Ended => "tab-disconnected",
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

pub(super) struct ConnectionOption<'a> {
    pub(super) id: Uuid,
    pub(super) name: &'a str,
    pub(super) endpoint: &'a str,
    pub(super) icon: Option<&'static str>,
}

impl SavedGroup {
    fn matches_query(&self, query: &str, ungrouped: &str) -> bool {
        if self.name.is_empty() {
            ungrouped.contains(query) || "ungrouped".contains(query)
        } else {
            self.name.to_lowercase().contains(query)
        }
    }

    fn matching_servers<'a>(
        &'a self,
        query: &str,
        group_matches: bool,
        links: &'a [Link<'a>],
    ) -> Vec<ServerRow<'a>> {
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

#[derive(PartialEq, Eq)]
enum Selection {
    Group(String),
    Server(Uuid),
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
    selection: Option<Selection>,
    active_profile: Option<Uuid>,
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
                                    crate::system_icons::platform_for_detection(
                                        profile.cached_system()?,
                                    )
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
                .or_else(|| system_icon_id(crate::system_icons::local_platform())),
            compact: false,
            filter: String::new(),
            focus_search: false,
            disclosure: Disclosure::default(),
            search_disclosure: Disclosure::default(),
            selection: None,
            active_profile: None,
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
        if self.selection.as_ref().is_some_and(|target| match target {
            Selection::Group(name) => !self.groups.iter().any(|group| &group.name == name),
            Selection::Server(id) => self.profile(*id).is_none(),
        }) {
            self.selection = None;
        }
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
                .resizable(false)
                .frame(
                    frame
                        .fill(color(&palette.panel_alt))
                        .inner_margin(egui::Margin {
                            bottom: 4,
                            ..egui::Margin::ZERO
                        }),
                );
        }

        let min_width = f32::from(MIN_SIDEBAR_WIDTH);
        let max_width =
            f32::from(MAX_SIDEBAR_WIDTH).min((ui.available_width() - 200.0).max(min_width));
        egui::Panel::left("session_navigation")
            .default_size(f32::from(width).clamp(min_width, max_width))
            .size_range(min_width..=max_width)
            .frame(
                frame
                    .fill(color(&palette.panel))
                    .inner_margin(egui::Margin {
                        left: SIDE_PADDING,
                        right: SIDE_PADDING,
                        bottom: 4,
                        top: 0,
                    }),
            )
    }

    pub(super) fn set_width(&self, ctx: &egui::Context, width: u16) {
        let id = egui::Id::new("session_navigation");
        if let Some(mut state) = egui::containers::panel::PanelState::load(ctx, id) {
            state.outer_rect.set_width(f32::from(width));
            ctx.data_mut(|data| data.insert_persisted(id, state));
        }
    }

    pub(super) fn profiles(&self) -> impl Iterator<Item = &SessionProfile> {
        self.profiles_with_icons().map(|(profile, _)| profile)
    }

    pub(super) fn profiles_with_icons(
        &self,
    ) -> impl Iterator<Item = (&SessionProfile, Option<&'static str>)> {
        self.groups
            .iter()
            .flat_map(|group| &group.servers)
            .map(|server| (&server.profile, server.icon))
    }

    pub(super) fn profile(&self, id: Uuid) -> Option<&SessionProfile> {
        self.groups
            .iter()
            .flat_map(|group| &group.servers)
            .find(|server| server.profile.id == id)
            .map(|server| &server.profile)
    }

    pub(super) fn can_export_selection(&self) -> bool {
        self.export_target().is_some()
    }

    pub(super) fn export_selection(&self) -> Option<Management> {
        Some(match self.export_target()? {
            Selection::Group(name) => Management::CopyGroup(name.clone()),
            Selection::Server(id) => Management::CopyServer(*id),
        })
    }

    fn export_target(&self) -> Option<&Selection> {
        self.selection.as_ref().filter(|selection| match selection {
            Selection::Group(name) => {
                !name.is_empty() && self.groups.iter().any(|group| group.name == *name)
            }
            Selection::Server(id) => self.profile(*id).is_some(),
        })
    }

    pub(super) fn tab_icon(&self, profile: Option<Uuid>) -> Option<&'static str> {
        match profile {
            Some(id) => {
                self.groups
                    .iter()
                    .flat_map(|group| &group.servers)
                    .find(|server| server.profile.id == id)?
                    .icon
            }
            None => self.local_icon,
        }
    }

    pub(super) fn paint_system_icon(
        &self,
        painter: &egui::Painter,
        slot: egui::Rect,
        icon: Option<&str>,
        color: egui::Color32,
    ) -> bool {
        self.icons.paint_image(painter, slot, icon, color)
    }

    pub(super) fn paint_connection_icon(
        &self,
        painter: &egui::Painter,
        center: egui::Pos2,
        icon: Option<&str>,
        ink: egui::Color32,
    ) {
        let slot = egui::Rect::from_center_size(center, egui::Vec2::splat(CONNECTION_ICON_SIZE));
        if !self.paint_system_icon(painter, slot, icon, ink) {
            paint_default_connection_icon(painter, slot, ink);
        }
    }

    pub(super) fn system_icon(&self, profile: Option<Uuid>) -> Option<&SystemIcon> {
        self.icons.get(self.tab_icon(profile))
    }

    pub(super) fn connection_options<'a>(
        &'a self,
        query: &'a str,
        ungrouped: &'a str,
    ) -> impl Iterator<Item = ConnectionOption<'a>> + 'a {
        self.groups.iter().flat_map(move |group| {
            let group_matches = group.matches_query(query, ungrouped);
            group.servers.iter().filter_map(move |server| {
                (group_matches || server.searchable.contains(query)).then_some(ConnectionOption {
                    id: server.profile.id,
                    name: &server.profile.name,
                    endpoint: &server.endpoint,
                    icon: server.icon,
                })
            })
        })
    }

    pub(super) fn named_groups(&self) -> impl Iterator<Item = &str> {
        self.groups
            .iter()
            .map(|group| group.name.as_str())
            .filter(|name| !name.is_empty())
    }

    pub(super) fn restore_compact(&mut self, compact: bool) {
        self.compact = compact;
    }

    pub(super) fn is_compact(&self) -> bool {
        self.compact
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
        palette: &ThemePalette,
        can_connect: bool,
    ) -> Option<Action> {
        let active_profile = links
            .iter()
            .find(|link| link.active)
            .map(|link| link.profile_id);
        if self.active_profile != active_profile {
            self.active_profile = active_profile;
            if let Some(id) = active_profile {
                self.selection = Some(Selection::Server(id));
            }
        }

        let compact = self.compact;
        let colors = Colors::new(palette);
        ui.spacing_mut().item_spacing.y = 0.0;
        if rows::header(ui, &colors, compact) {
            self.toggle();
            ui.ctx().request_repaint();
        }
        let mut action = rows::local_shell(
            ui,
            &colors,
            &self.icons,
            self.local_icon,
            compact,
            can_connect,
        )
        .then_some(Action::LocalShell);
        if !compact {
            let search = rows::search(ui, &colors, &mut self.filter);
            if std::mem::take(&mut self.focus_search) {
                search.request_focus();
            }
            if search.changed() {
                self.search_disclosure = Disclosure::default();
            }
        }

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
        let locale = super::i18n::Localizer::current(ui.ctx());
        let ungrouped = locale.text("sidebar-ungrouped").to_lowercase();
        list_menu.widget_info(|| {
            WidgetInfo::labeled(
                WidgetType::Button,
                true,
                locale.text("sidebar-list-actions"),
            )
        });
        let mut tree = Tree {
            locale: &locale,
            disclosure,
            selection: &mut self.selection,
            icons: &self.icons,
            colors: &colors,
            compact,
            can_connect,
        };
        egui::ScrollArea::vertical()
            .id_salt("session-list")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for group in &self.groups {
                    let group_matches = group.matches_query(&query, &ungrouped);
                    let rows = group.matching_servers(&query, group_matches, links);
                    if rows.is_empty() && !group_matches {
                        continue;
                    }
                    let group_action = ui
                        .push_id(&group.name, |ui| tree.group(ui, group, &rows))
                        .inner;
                    action = action.take().or(group_action);
                }
            });
        menu::background(&list_menu, &mut action);
        action
    }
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

#[cfg(test)]
mod tests;
