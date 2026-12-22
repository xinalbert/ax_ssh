//! Workspace tab layout and gestures. The workspace owns the tabs and their sessions.

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use axssh_config::config::ThemePalette;
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Key, Modifiers, Painter, PointerButton, Pos2, Rect,
    Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType, pos2, vec2,
};
use uuid::Uuid;

use super::{
    color,
    i18n::Localizer,
    sidebar::{Sidebar, State},
};

mod picker;
#[cfg(test)]
mod tests;

const HEIGHT: f32 = 32.0;
const CLOSE_WIDTH: f32 = 20.0;
const LEADING: f32 = if cfg!(target_os = "macos") { 80.0 } else { 0.0 };
const TRAILING: f32 = if cfg!(target_os = "macos") { 36.0 } else { 0.0 };

pub(super) fn window_options() -> egui::ViewportBuilder {
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([1180.0, 740.0])
        .with_min_inner_size([520.0, 360.0])
        .with_drag_and_drop(true);
    #[cfg(target_os = "macos")]
    let viewport = viewport
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false)
        .with_movable_by_background(false);
    viewport
}

#[derive(Default)]
pub(super) struct TabBar {
    scroll: Scroll,
    drag: Option<Drag>,
    filter: String,
}

#[derive(Clone, Copy)]
struct Drag {
    id: u64,
    grab_x: f32,
}

#[derive(Default)]
struct Scroll {
    offset: f32,
    viewport_width: f32,
}

impl Scroll {
    fn reveal(&mut self, viewport_width: f32, tab_width: f32, index: Option<usize>, reveal: bool) {
        if let Some(index) = index.filter(|_| reveal || self.viewport_width != viewport_width) {
            let left = index as f32 * tab_width;
            self.offset = self.offset.max(left + tab_width - viewport_width).min(left);
        }
        self.viewport_width = viewport_width;
    }

    fn advance(&mut self, delta: f32, content_width: f32) {
        self.offset =
            (self.offset + delta).clamp(0.0, (content_width - self.viewport_width).max(0.0));
    }
}

pub(super) struct Entry<'a> {
    pub(super) id: u64,
    pub(super) title: Cow<'a, str>,
    pub(super) window_title: Option<Arc<str>>,
    pub(super) close_label: Cow<'a, str>,
    pub(super) icon: Option<&'static str>,
    pub(super) system_release: Option<&'a str>,
    pub(super) state: Option<State>,
    pub(super) sftp: bool,
}

impl Entry<'_> {
    fn title(&self) -> &str {
        self.window_title.as_deref().unwrap_or(&self.title)
    }
}

pub(super) struct Options<'a> {
    pub(super) palette: &'a ThemePalette,
    pub(super) active: Option<u64>,
    pub(super) width: u16,
    pub(super) reveal_active: bool,
    pub(super) can_open: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    Select(u64),
    Close(u64),
    Move(u64, usize),
    LocalShell,
    Connect(Uuid),
}

impl TabBar {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        tabs: &[Entry<'_>],
        sidebar: &Sidebar,
        options: Options<'_>,
    ) -> Option<Action> {
        let colors = Colors::new(options.palette, ui.ctx().theme());
        egui::Panel::top("workspace_tabs")
            .exact_size(HEIGHT)
            .frame(egui::Frame::new().fill(colors.panel))
            .show(ui, |ui| self.content(ui, tabs, sidebar, options, &colors))
            .inner
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        tabs: &[Entry<'_>],
        sidebar: &Sidebar,
        options: Options<'_>,
        colors: &Colors,
    ) -> Option<Action> {
        let bar = ui.allocate_space(vec2(ui.available_width(), HEIGHT)).1;
        let add_rect = Rect::from_min_max(pos2(bar.right() - HEIGHT, bar.top()), bar.max);
        let strip = Rect::from_min_max(
            bar.min + vec2(LEADING, 0.0),
            pos2(add_rect.left() - TRAILING, bar.bottom()),
        );
        let width = f32::from(options.width.max(1));
        let content_width = width * tabs.len() as f32;
        let active = tabs.iter().position(|tab| Some(tab.id) == options.active);
        self.scroll
            .reveal(strip.width(), width, active, options.reveal_active);

        let wheel = ui.interact(strip, ui.id().with("scroll"), Sense::hover());
        let mut delta = wheel_scroll(ui, &wheel);
        let pointer = ui.input(|input| input.pointer.interact_pos());
        if self.drag.is_some()
            && let Some(pos) = pointer.filter(|pos| strip.contains(*pos))
        {
            let edge = 22.0;
            let distance =
                (pos.x - strip.left() - edge).min(0.0) + (pos.x - strip.right() + edge).max(0.0);
            if distance != 0.0 {
                delta += distance * 0.35;
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
        }
        self.scroll.advance(delta, content_width);
        let index_at = |pos: Pos2| {
            let index = ((pos.x - strip.left() + self.scroll.offset) / width).floor() as usize;
            index.min(tabs.len().saturating_sub(1))
        };

        #[cfg(target_os = "macos")]
        {
            let blank_left = (strip.left() + content_width - self.scroll.offset).min(strip.right());
            for (id, area) in [
                (
                    "leading",
                    Rect::from_min_max(bar.min, pos2(strip.left(), bar.bottom())),
                ),
                (
                    "trailing",
                    Rect::from_min_max(
                        pos2(blank_left, bar.top()),
                        pos2(add_rect.left(), bar.bottom()),
                    ),
                ),
            ] {
                let grip = ui.interact(area, ui.id().with(id), Sense::click_and_drag());
                if grip.is_pointer_button_down_on()
                    && ui.input(|input| input.pointer.primary_pressed())
                {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
            }
        }

        let strip_painter = ui.painter().with_clip_rect(strip);
        let target = self
            .drag
            .and_then(|_| pointer.filter(|pos| strip.contains(*pos)).map(index_at));
        let mut action = None;
        for (index, entry) in tabs.iter().enumerate() {
            let rect = Rect::from_min_size(
                strip.min + vec2(index as f32 * width - self.scroll.offset, 0.0),
                vec2(width, HEIGHT),
            );
            let being_dragged = self.drag.is_some_and(|drag| drag.id == entry.id);
            if !rect.intersects(strip) || rect.intersect(strip).width() <= 0.0 {
                continue;
            }
            let tab = TabRect::new(rect);
            let id = ui.id().with(entry.id);
            let clipped_body = tab.body.intersect(strip);
            let body = (clipped_body.width() > 0.0).then(|| {
                ui.interact(clipped_body, id, Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
            });
            let close_rect = tab.close.intersect(strip);
            let close = (close_rect.width() > 0.0).then(|| {
                let response = button(ui, close_rect, id.with("close"), &entry.close_label, true);
                if self.drag.is_none() {
                    response.on_hover_text(entry.close_label.as_ref())
                } else {
                    response
                }
            });
            let selected = Some(index) == active;
            if let Some(body) = &body {
                body.widget_info(|| {
                    WidgetInfo::selected(WidgetType::Button, true, selected, entry.title())
                });
                if self.drag.is_none() {
                    tab_tooltip(body, entry);
                }
            }
            let mut painter = strip_painter.clone();
            if being_dragged {
                painter.set_opacity(0.32);
            }
            tab.paint_surface(
                &painter,
                colors,
                entry.sftp,
                selected || target == Some(index),
                body.as_ref().is_some_and(Response::hovered),
                body.as_ref().is_some_and(Response::has_focus),
            );
            tab.paint_content(&painter, colors, sidebar, entry, index, selected);
            tab.paint_close(&painter, colors, close.as_ref());
            if body
                .as_ref()
                .is_some_and(|body| body.drag_started_by(PointerButton::Primary))
                && let Some(origin) = ui.input(|input| input.pointer.press_origin())
            {
                self.drag = Some(Drag {
                    id: entry.id,
                    grab_x: origin.x - rect.left(),
                });
                ui.ctx().request_repaint();
            } else if close.is_some_and(|response| response.clicked()) {
                action = Some(Action::Close(entry.id));
            } else if body.is_some_and(|body| body.clicked()) {
                action = Some(Action::Select(entry.id));
            }
        }

        if let Some(drag) = self.drag {
            let (released, cancelled) = ui.input_mut(|input| {
                let released = input.pointer.primary_released();
                let cancelled = input.consume_key(Modifiers::NONE, Key::Escape)
                    || !input.focused
                    || (!released && !input.pointer.primary_down());
                (released, cancelled)
            });
            if released || cancelled {
                self.drag = None;
                if released
                    && !cancelled
                    && let Some(pos) = pointer.filter(|pos| strip.contains(*pos))
                {
                    action = Some(Action::Move(drag.id, index_at(pos)));
                }
            } else if let Some(pos) = pointer
                && let Some((index, entry)) = tabs
                    .iter()
                    .enumerate()
                    .find(|(_, entry)| entry.id == drag.id)
            {
                let left = (pos.x - drag.grab_x)
                    .clamp(strip.left(), (strip.right() - width).max(strip.left()));
                let tab = TabRect::new(Rect::from_min_size(
                    pos2(left, bar.top()),
                    vec2(width, HEIGHT),
                ));
                tab.paint_surface(&strip_painter, colors, entry.sftp, true, false, false);
                tab.paint_content(&strip_painter, colors, sidebar, entry, index, true);
                tab.paint_close(&strip_painter, colors, None);
            }
        }

        let picker_action = picker::show(
            ui,
            sidebar,
            add_rect,
            colors,
            &mut self.filter,
            options.can_open,
        );
        ui.painter()
            .hline(bar.x_range(), bar.bottom() - 0.5, colors.divider);
        action.or(picker_action)
    }
}

fn wheel_scroll(ui: &Ui, strip: &Response) -> f32 {
    if !strip.contains_pointer() {
        return 0.0;
    }
    ui.input_mut(|input| {
        let delta = &mut input.smooth_scroll_delta;
        let amount = if delta.x != 0.0 { delta.x } else { delta.y };
        *delta = egui::Vec2::ZERO;
        -amount
    })
}

struct Colors {
    panel: Color32,
    panel_alt: Color32,
    background: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    hover: Color32,
    accent_fill: Color32,
    accent_border: Stroke,
    divider: Stroke,
    success: Color32,
}

impl Colors {
    fn new(palette: &ThemePalette, theme: egui::Theme) -> Self {
        let accent = color(&palette.accent);
        let dark = theme == egui::Theme::Dark;
        Self {
            panel: color(&palette.panel),
            panel_alt: color(&palette.panel_alt),
            background: color(&palette.background),
            text: color(&palette.text),
            muted: color(&palette.muted),
            accent,
            hover: accent.gamma_multiply(if dark { 0.12 } else { 0.08 }),
            accent_fill: accent.gamma_multiply(if dark { 0.18 } else { 0.12 }),
            accent_border: Stroke::new(1.0, accent.gamma_multiply(if dark { 0.82 } else { 0.72 })),
            divider: Stroke::new(1.0, color(&palette.border).gamma_multiply(0.46)),
            success: color(&palette.success),
        }
    }
}

struct TabRect {
    surface: Rect,
    body: Rect,
    close: Rect,
}

impl TabRect {
    fn new(rect: Rect) -> Self {
        let close = Rect::from_center_size(
            pos2(rect.right() - 14.0, rect.center().y - 1.0),
            vec2(CLOSE_WIDTH, CLOSE_WIDTH),
        );
        Self {
            surface: rect.with_min_y(rect.top() + 3.0),
            body: rect.with_max_x(close.left()),
            close,
        }
    }

    fn paint_surface(
        &self,
        painter: &Painter,
        colors: &Colors,
        sftp: bool,
        highlight: bool,
        hover: bool,
        focused: bool,
    ) {
        if highlight {
            let base = if sftp {
                colors.background
            } else {
                colors.panel_alt
            };
            painter.rect_filled(self.surface, 8, base);
            painter.rect_filled(self.surface.shrink(1.0), 7, colors.accent_fill);
            painter.rect_stroke(self.surface, 8, colors.accent_border, StrokeKind::Inside);
            painter.rect_filled(
                self.surface
                    .shrink2(vec2(8.0, 0.0))
                    .with_max_y(self.surface.top() + 2.0),
                0,
                colors.accent,
            );
        } else if hover {
            painter.rect_filled(self.surface, 8, colors.hover);
        }
        if focused {
            painter.rect_stroke(
                self.surface.shrink(1.0),
                7,
                Stroke::new(1.0, colors.accent),
                StrokeKind::Inside,
            );
        }
    }

    fn paint_content(
        &self,
        painter: &Painter,
        colors: &Colors,
        sidebar: &Sidebar,
        tab: &Entry<'_>,
        index: usize,
        active: bool,
    ) {
        let ink = if active { colors.text } else { colors.muted };
        let icon = self.body.min + vec2(16.0, 16.0);
        if tab.state.is_some() {
            paint_icon(painter, sidebar, icon, tab.icon, ink);
        } else {
            super::settings::paint_gear(painter, icon, ink);
        }
        let order_x = self.body.left() + 48.0;
        painter.text(
            pos2(order_x, icon.y),
            Align2::RIGHT_CENTER,
            index + 1,
            font(11.0, true),
            colors.muted,
        );
        let connected = matches!(tab.state, Some(State::Connected));
        let right = self.body.right() - if connected { 15.0 } else { 4.0 };
        let title = Rect::from_min_max(
            pos2(order_x + 4.0, self.body.top()),
            pos2(right, self.body.bottom()),
        );
        paint_text(painter, title, tab.title(), font(12.0, active), ink);
        if connected {
            painter.circle_filled(
                pos2(self.body.right() - 7.5, self.body.top() + 7.5),
                3.5,
                colors.success,
            );
        }
    }

    fn paint_close(&self, painter: &Painter, colors: &Colors, close: Option<&Response>) {
        let hover = close.is_some_and(|response| response.hovered() || response.has_focus());
        if hover {
            painter.rect_filled(self.close, 5, colors.hover);
        }
        let ink = if hover { colors.text } else { colors.muted };
        let center = self.close.center();
        for y in [2.8, -2.8] {
            painter.line_segment(
                [center - vec2(2.4, y), center + vec2(2.4, y)],
                Stroke::new(1.3, ink),
            );
        }
    }
}

fn tab_tooltip(response: &Response, entry: &Entry<'_>) {
    response.clone().on_hover_ui(|ui| {
        ui.set_max_width(340.0);
        ui.label(entry.title());
        if let Some(release) = entry.system_release {
            ui.label(release);
        }
        if let Some(state) = entry.state {
            ui.weak(Localizer::current(ui.ctx()).text(state.message()));
        }
    });
}

fn button(ui: &Ui, rect: Rect, id: egui::Id, label: &str, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn paint_icon(
    painter: &Painter,
    sidebar: &Sidebar,
    center: Pos2,
    icon: Option<&str>,
    ink: Color32,
) {
    let slot = Rect::from_center_size(center, vec2(16.0, 16.0));
    if !sidebar.paint_system_icon(painter, slot, icon, ink) {
        let rect = slot.shrink2(vec2(1.0, 2.5));
        let stroke = Stroke::new(1.0, ink);
        painter.rect_stroke(rect, 3, stroke, StrokeKind::Inside);
        painter.hline(rect.shrink(1.0).x_range(), rect.bottom() - 3.0, stroke);
    }
}

fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name("AxSSH bold".into()))
    } else {
        FontId::proportional(size)
    }
}

fn paint_text(painter: &Painter, bounds: Rect, title: &str, font: FontId, ink: Color32) {
    if bounds.width() > 0.0 {
        let mut job = egui::text::LayoutJob::simple_singleline(title.into(), font, ink);
        job.wrap.max_width = bounds.width();
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = painter.layout_job(job);
        painter.with_clip_rect(bounds).galley(
            pos2(bounds.left(), bounds.center().y - galley.size().y * 0.5),
            galley,
            ink,
        );
    }
}
