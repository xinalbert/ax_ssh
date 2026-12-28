use crate::app::{controls, i18n::Localizer, terminal_fonts::ui_font};
use eframe::egui::{
    self, Color32, Painter, Pos2, Rect, Response, Role, Stroke, StrokeKind, Ui, WidgetInfo, pos2,
    vec2,
};

use super::{
    Action, Icons, Kind, Link, SavedGroup, Selection, ServerRow, SidebarDisclosure, menu, row_menu,
};

const CAPTION: f32 = 11.0;
const BODY: f32 = 13.0;
const CARD_PADDING: f32 = 10.0;
const ICON_HALF: f32 = 10.0;
const TEXT_OFFSET: f32 = 26.0;
const GROUP_GAP: f32 = 8.0;
const RADIUS: u8 = 4;

pub(super) struct Colors {
    panel: Color32,
    hover: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    border: Color32,
}

impl Colors {
    pub(super) fn new(palette: &axssh_config::config::ThemePalette) -> Self {
        use super::color;

        Self {
            panel: color(&palette.panel),
            hover: color(&palette.panel_alt),
            text: color(&palette.text),
            muted: color(&palette.muted),
            accent: color(&palette.accent),
            border: color(&palette.border),
        }
    }

    fn ink(&self, selected: bool) -> Color32 {
        if selected { self.accent } else { self.text }
    }

    fn row(&self, ui: &Ui, response: &Response, surface: Rect, selected: bool, rail: bool) {
        let painter = ui.painter();
        let highlighted = response.hovered() || response.has_focus();
        if selected {
            painter.rect_filled(surface, RADIUS, self.accent.gamma_multiply(0.16));
        } else if highlighted {
            painter.rect_filled(surface, RADIUS, if rail { self.panel } else { self.hover });
        }
        if response.has_focus() || selected || (rail && response.hovered()) {
            let border = if response.has_focus() || selected {
                self.accent
            } else {
                self.border
            };
            painter.rect_stroke(
                surface,
                RADIUS,
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
        }
    }

    fn divider(&self) -> Stroke {
        Stroke::new(1.0, self.border.gamma_multiply(0.68))
    }
}

pub(super) fn header(ui: &mut Ui, colors: &Colors, compact: bool) -> bool {
    let locale = Localizer::current(ui.ctx());
    let rect = row_rect(ui, 32.0);
    let label = locale.text(if compact {
        "sidebar-expand"
    } else {
        "sidebar-collapse"
    });
    let toggle = hit(ui, rect, "mode", &label, true, false).on_hover_text(label);
    if toggle.hovered() || toggle.has_focus() {
        ui.painter().rect_filled(rect, 0, colors.hover);
    }
    let x = if compact {
        rect.center().x
    } else {
        rect.right() - 3.0
    };
    let center = pos2(x, rect.center().y);
    let glyph = Rect::from_center_size(center, vec2(18.0, 18.0));
    let pen = Stroke::new(1.0, colors.muted);
    ui.painter()
        .rect_stroke(glyph, RADIUS, pen, StrokeKind::Inside);
    ui.painter().vline(
        glyph.left() + 5.0,
        glyph.top() + 2.0..=glyph.bottom() - 2.0,
        pen,
    );
    let arrow = glyph.center() + vec2(2.0, 0.0);
    let direction = if compact { 1.0 } else { -1.0 };
    ui.painter().add(egui::Shape::line(
        vec![
            arrow + vec2(-direction * 2.0, -4.0),
            arrow + vec2(direction * 2.0, 0.0),
            arrow + vec2(-direction * 2.0, 4.0),
        ],
        pen,
    ));
    if !compact {
        let title = Rect::from_min_max(
            rect.min + vec2(CARD_PADDING, 0.0),
            pos2(rect.right() - 21.0, rect.bottom()),
        );
        text(
            ui,
            title,
            &locale.text("sidebar-sessions"),
            CAPTION,
            true,
            colors.muted,
            egui::Align::LEFT,
        );
    }
    divider(ui, colors);
    toggle.clicked()
}

pub(super) fn local_shell(
    ui: &mut Ui,
    colors: &Colors,
    icons: &Icons,
    icon: Option<&str>,
    compact: bool,
    enabled: bool,
) -> bool {
    let locale = Localizer::current(ui.ctx());
    let description = locale.text("sidebar-local-description");
    let left = CARD_PADDING + 2.0 * ICON_HALF + 8.0;
    let text_width = (ui.available_width() - left - CARD_PADDING).max(1.0);
    let labels = (!compact).then(|| {
        let painter = ui.painter();
        let title = painter.layout(
            locale.text("sidebar-local-shell").into_owned(),
            ui_font(BODY, true),
            colors.text,
            text_width,
        );
        let detail = painter.layout(
            description.to_string(),
            ui_font(12.0, false),
            colors.muted,
            text_width,
        );
        (title, detail)
    });
    let height = labels.as_ref().map_or(42.0, |(title, detail)| {
        (title.size().y + detail.size().y + 14.0).max(46.0)
    });
    let rect = row_rect(ui, height);
    let card = if compact { rail_card(rect, 36.0) } else { rect };
    let response = hit(
        ui,
        card,
        "local-shell",
        &locale.text("sidebar-open-local"),
        enabled,
        false,
    )
    .on_hover_text(description);
    colors.row(ui, &response, card, false, compact);
    let ink = if response.hovered() {
        colors.accent
    } else {
        colors.text
    };
    let center = pos2(
        if compact {
            card.center().x
        } else {
            rect.left() + CARD_PADDING + ICON_HALF
        },
        card.center().y,
    );
    icons.paint(ui.painter(), center, icon, true, ink);
    if let Some((title, detail)) = labels {
        let painter = ui.painter().with_clip_rect(card);
        let top = rect.center().y - (title.size().y + detail.size().y + 2.0) * 0.5;
        let title_pos = pos2(rect.left() + left, top);
        let detail_pos = title_pos + vec2(0.0, title.size().y + 2.0);
        painter.galley(title_pos, title, colors.text);
        painter.galley(detail_pos, detail, colors.muted);
    } else {
        divider(ui, colors);
    }
    response.clicked()
}

pub(super) fn search(ui: &mut Ui, colors: &Colors, filter: &mut String) -> Response {
    let locale = Localizer::current(ui.ctx());
    let rect = row_rect(ui, 32.0);
    let id = ui.scope_id().with("connection-search");
    let focused = ui.memory(|memory| memory.has_focus(id));
    let fill = if focused { colors.hover } else { colors.panel };
    let border = if focused {
        colors.accent
    } else {
        colors.border
    };
    ui.painter().rect(
        rect,
        RADIUS,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    let clear_width = if filter.is_empty() { 0.0 } else { 22.0 };
    let input_rect = Rect::from_min_max(
        rect.min + vec2(11.0, 0.0),
        rect.max - vec2(11.0 + clear_width, 0.0),
    );
    let mut response = ui.place(
        input_rect,
        controls::text_input(filter)
            .id(id)
            .font(ui_font(BODY, false))
            .text_color(colors.text)
            .hint_text(
                egui::RichText::new(locale.text("sidebar-search"))
                    .font(ui_font(BODY, false))
                    .color(colors.muted),
            )
            .char_limit(128)
            .frame(egui::Frame::NONE)
            .desired_width(input_rect.width())
            .min_size(input_rect.size()),
    );
    if clear_width > 0.0 {
        let clear_rect = Rect::from_min_max(
            pos2(rect.right() - clear_width - 1.0, rect.top() + 1.0),
            rect.max - vec2(1.0, 1.0),
        );
        let clear = hit(
            ui,
            clear_rect,
            "clear-search",
            &locale.text("sidebar-clear-search"),
            true,
            false,
        )
        .on_hover_text(locale.text("sidebar-clear-search"));
        colors.row(ui, &clear, clear_rect, false, false);
        text(
            ui,
            clear_rect,
            "×",
            BODY,
            false,
            colors.muted,
            egui::Align::Center,
        );
        if clear.clicked() {
            filter.clear();
            response.mark_changed();
            response.request_focus();
        }
    }
    divider(ui, colors);
    response
}

pub(super) struct Tree<'a> {
    pub(super) locale: &'a Localizer,
    pub(super) disclosure: &'a mut SidebarDisclosure,
    pub(super) selection: &'a mut Option<Selection>,
    pub(super) colors: &'a Colors,
    pub(super) icons: &'a Icons,
    pub(super) compact: bool,
    pub(super) can_connect: bool,
}

impl Tree<'_> {
    pub(super) fn group(
        &mut self,
        ui: &mut Ui,
        group: &SavedGroup,
        rows: &[ServerRow<'_>],
    ) -> Option<Action> {
        let open = !self.disclosure.collapsed_groups.contains(&group.name);
        let label = if group.name.is_empty() {
            self.locale.text("sidebar-ungrouped")
        } else {
            group.name.as_str().into()
        };
        let heading = row_rect(ui, 28.0);
        let disclosure = self.disclosure_width();
        let group_guide = heading.left() + disclosure * 0.5;
        let group_name = group.name.as_str();
        let selected = matches!(self.selection, Some(Selection::Group(name)) if name == group_name);
        let description = self.locale.with(
            if open {
                "sidebar-collapse-group"
            } else {
                "sidebar-expand-group"
            },
            [("name", label.as_ref().into())],
        );
        let button =
            hit(ui, heading, "group", &description, true, selected).on_hover_text(label.as_ref());
        let body = after(heading, disclosure);
        let card = if self.compact {
            rail_card(body, 26.0)
        } else {
            heading
        };
        self.colors.row(ui, &button, card, selected, self.compact);
        chevron(
            ui.painter(),
            pos2(group_guide, heading.center().y),
            open,
            self.colors.text,
        );

        let icon_x = if self.compact {
            card.center().x
        } else {
            body.left() + ICON_HALF
        };
        let ink = if selected {
            self.colors.accent
        } else {
            self.colors.muted
        };
        self.icons.paint(
            ui.painter(),
            pos2(icon_x, body.center().y),
            Some("folder"),
            false,
            ink,
        );
        if !self.compact {
            self.labels(
                ui,
                body,
                &label,
                (&rows.len().to_string(), 20.0),
                14.0,
                selected,
            );
        }

        if button.clicked() {
            if !self.disclosure.collapsed_groups.remove(group_name) {
                self.disclosure
                    .collapsed_groups
                    .insert(group_name.to_owned());
            }
            ui.ctx().request_repaint();
        }
        let mut action = None;
        menu::group(&button, group_name, &mut action);
        if button.clicked() || action.is_some() {
            *self.selection = Some(Selection::Group(group.name.clone()));
        }

        if !self.disclosure.collapsed_groups.contains(group_name) && !rows.is_empty() {
            ui.add_space(1.0);
            let mut last_center = heading.bottom();
            for (i, row) in rows.iter().enumerate() {
                let (server_action, center) = ui
                    .push_id(row.server.profile.id, |ui| {
                        self.server(ui, row, group_guide)
                    })
                    .inner;
                last_center = center;
                action = action.take().or(server_action);
                if i + 1 < rows.len() {
                    ui.add_space(1.0);
                }
            }
            ui.painter().vline(
                group_guide,
                heading.bottom()..=last_center,
                self.colors.divider(),
            );
        }
        ui.add_space(GROUP_GAP);
        action
    }

    fn server(
        &mut self,
        ui: &mut Ui,
        row: &ServerRow<'_>,
        group_guide: f32,
    ) -> (Option<Action>, f32) {
        let profile = &row.server.profile;
        let allowed = self.can_connect;
        let selected = self.selection.as_ref() == Some(&Selection::Server(profile.id));
        let open = !self.disclosure.collapsed_servers.contains(&profile.id);
        let line = row_rect(ui, if self.compact { 30.0 } else { 26.0 });
        let arrow = after(line, if self.compact { 10.0 } else { 16.0 });
        let body = after(arrow, self.disclosure_width());
        let card = if self.compact {
            rail_card(body, 26.0)
        } else {
            body
        };
        let guide = (arrow.left() + body.left()) * 0.5;
        let y = line.center().y;
        let end = if row.children.is_empty() {
            card.left()
        } else {
            guide - 3.5
        };
        ui.painter()
            .hline(group_guide..=end, y, self.colors.divider());

        if !row.children.is_empty() {
            let rect = Rect::from_min_max(arrow.min, pos2(body.left(), line.bottom()));
            let label = self.locale.with(
                if open {
                    "sidebar-hide-connections"
                } else {
                    "sidebar-show-connections"
                },
                [("name", profile.name.as_str().into())],
            );
            let toggle =
                hit(ui, rect, "server-disclosure", &label, true, false).on_hover_text(label);
            self.colors.row(ui, &toggle, rect, false, false);
            chevron(ui.painter(), pos2(guide, y), open, self.colors.text);
            if toggle.clicked() {
                if !self.disclosure.collapsed_servers.remove(&profile.id) {
                    self.disclosure.collapsed_servers.insert(profile.id);
                }
                ui.ctx().request_repaint();
            }
        }

        let label = self.locale.with(
            if allowed {
                "sidebar-connect-to"
            } else {
                "sidebar-actions-for"
            },
            [("name", profile.name.as_str().into())],
        );
        let connect = hit(ui, card, "server", &label, true, selected).on_hover_ui(|ui| {
            ui.set_min_width(168.0);
            ui.set_max_width(320.0);
            ui.label(
                egui::RichText::new(&profile.name)
                    .font(ui_font(BODY, true))
                    .color(self.colors.text),
            );
            ui.label(
                egui::RichText::new(&row.server.details)
                    .font(ui_font(CAPTION, false))
                    .color(self.colors.muted),
            );
            if !self.can_connect {
                ui.weak(self.locale.text("workspace-working"));
            }
        });
        self.colors.row(ui, &connect, card, selected, self.compact);
        let icon_x = if self.compact {
            card.center().x
        } else {
            card.left() + ICON_HALF
        };
        self.icons.paint(
            ui.painter(),
            pos2(icon_x, y),
            row.server.icon,
            false,
            self.colors.ink(selected),
        );
        if !self.compact {
            self.labels(
                ui,
                card,
                &profile.name,
                (&row.server.endpoint, 70.0_f32.min(card.width() * 0.58)),
                BODY,
                selected,
            );
        }

        let mut action =
            (connect.clicked() && allowed).then_some(Action::Connect(profile.id, Kind::Terminal));
        let copied_address = menu::server(&connect, profile, allowed, &mut action);
        if connect.clicked() || action.is_some() || copied_address {
            *self.selection = Some(Selection::Server(profile.id));
            ui.ctx().request_repaint();
        }

        if !self.disclosure.collapsed_servers.contains(&profile.id) && !row.children.is_empty() {
            let mut last_center = line.bottom();
            for link in &row.children {
                let rect = after(row_rect(ui, 28.0), body.left() - line.left());
                let link_action = ui.push_id(link.id, |ui| self.link(ui, link, rect)).inner;
                action = action.or(link_action);
                last_center = rect.center().y;
                ui.painter()
                    .hline(guide..=rect.left(), last_center, self.colors.divider());
            }
            ui.painter()
                .vline(guide, line.bottom()..=last_center, self.colors.divider());
        }
        (action, y)
    }

    fn link(&self, ui: &mut Ui, link: &Link<'_>, rect: Rect) -> Option<Action> {
        let number = link.number;
        let label = self.locale.with(
            "sidebar-activate-tab",
            [
                ("number", number.to_string().into()),
                ("title", link.title.into()),
            ],
        );
        let select = hit(ui, rect, "tab", &label, true, link.active).on_hover_text(format!(
            "{label}\n{} · {}",
            link.kind.label(),
            self.locale.text(link.state.message())
        ));
        if link.active {
            ui.painter()
                .rect_filled(rect, RADIUS, self.colors.accent.gamma_multiply(0.16));
        } else if select.hovered() || select.has_focus() {
            ui.painter().rect_filled(rect, RADIUS, self.colors.hover);
        }
        if select.has_focus() {
            ui.painter().rect_stroke(
                rect,
                RADIUS,
                Stroke::new(1.0, self.colors.accent),
                StrokeKind::Inside,
            );
        }

        let (text_rect, caption, align) = if self.compact {
            (rect, format!("#{number}"), egui::Align::Center)
        } else {
            let title = link
                .title
                .strip_suffix(" · SFTP")
                .filter(|_| matches!(link.kind, Kind::Sftp));
            let caption = match title {
                Some(title) => format!("#{number}  {title} SFTP"),
                None => format!("#{number}  {}", link.title),
            };
            (
                rect.shrink2(vec2(CARD_PADDING, 0.0)),
                caption,
                egui::Align::LEFT,
            )
        };
        text(
            ui,
            text_rect,
            &caption,
            BODY,
            false,
            self.colors.ink(link.active),
            align,
        );

        let mut action = select.clicked().then_some(Action::Activate(link.id));
        row_menu(&select).show(|ui| {
            if ui.button(self.locale.text("tab-close")).clicked() {
                action = Some(Action::Close(link.id));
                ui.close();
            }
        });
        action
    }

    fn labels(
        &self,
        ui: &Ui,
        body: Rect,
        name: &str,
        (detail, trailing_width): (&str, f32),
        size: f32,
        selected: bool,
    ) {
        let end = body.right() - CARD_PADDING;
        let trailing = Rect::from_min_max(
            pos2(end - trailing_width, body.top()),
            pos2(end, body.bottom()),
        );
        let leading = Rect::from_min_max(
            pos2(body.left() + TEXT_OFFSET, body.top()),
            pos2(trailing.left() - 6.0, body.bottom()),
        );
        text(
            ui,
            leading,
            name,
            size,
            true,
            self.colors.ink(selected),
            egui::Align::LEFT,
        );
        text(
            ui,
            trailing,
            detail,
            CAPTION,
            false,
            self.colors.muted,
            egui::Align::RIGHT,
        );
    }

    fn disclosure_width(&self) -> f32 {
        if self.compact { 15.0 } else { 27.0 }
    }
}

fn hit(
    ui: &Ui,
    rect: Rect,
    id: &'static str,
    label: &str,
    enabled: bool,
    selected: bool,
) -> Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(id), sense);
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn row_rect(ui: &mut Ui, height: f32) -> Rect {
    ui.allocate_space(vec2(ui.available_width(), height)).1
}

fn divider(ui: &mut Ui, colors: &Colors) {
    let rect = row_rect(ui, 1.0);
    ui.painter()
        .hline(rect.x_range(), rect.center().y, colors.divider());
}

fn after(rect: Rect, offset: f32) -> Rect {
    Rect::from_min_max(rect.min + vec2(offset, 0.0), rect.max)
}

fn rail_card(rect: Rect, size: f32) -> Rect {
    Rect::from_center_size(rect.center(), vec2(size.min(rect.width()), size))
}

fn text(
    ui: &Ui,
    rect: Rect,
    value: &str,
    size: f32,
    bold: bool,
    color: Color32,
    align: egui::Align,
) {
    if rect.width() <= 0.0 {
        return;
    }
    let mut job =
        egui::text::LayoutJob::simple_singleline(value.into(), ui_font(size, bold), color);
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let painter = ui.painter().with_clip_rect(rect);
    let galley = painter.layout_job(job);
    let x = rect.left() + align.to_factor() * (rect.width() - galley.size().x);
    painter.galley(
        pos2(x, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}

fn chevron(painter: &Painter, center: Pos2, open: bool, color: Color32) {
    let points = if open {
        [vec2(-2.5, -1.25), vec2(0.0, 1.25), vec2(2.5, -1.25)]
    } else {
        [vec2(-1.25, -2.5), vec2(1.25, 0.0), vec2(-1.25, 2.5)]
    };
    painter.add(egui::Shape::line(
        points.into_iter().map(|point| center + point).collect(),
        Stroke::new(1.5, color),
    ));
}
