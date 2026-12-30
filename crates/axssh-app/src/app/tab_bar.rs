//! Workspace tab layout and gestures. The workspace owns the tabs and their sessions.

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use axssh_config::config::ThemePalette;
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Modifiers, Painter, PointerButton, Pos2, Rect, Response,
    Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use uuid::Uuid;

use crate::connection_latency::ConnectionLatencySnapshot;

use super::{
    color,
    i18n::Localizer,
    menu::Command,
    panes::Direction,
    session::X11Status,
    sidebar::{CONNECTION_ICON_SIZE, Sidebar, State, SystemIcon, paint_default_connection_icon},
    terminal_fonts::ui_font,
};

mod picker;
#[cfg(test)]
mod tests;

const HEIGHT: f32 = 34.0;
const CLOSE_WIDTH: f32 = 18.0;
const WINDOW_BUTTON_OFFSET: f32 = CLOSE_WIDTH;
const TRAFFIC_LIGHTS: f32 = if cfg!(target_os = "macos") { 72.0 } else { 0.0 };
const LEADING: f32 = if cfg!(target_os = "macos") { 80.0 } else { 0.0 };
const TRAILING: f32 = 36.0;
const SPLIT_BUTTON_WIDTH: f32 = 28.0;
const SPLIT_CONTROLS_WIDTH: f32 = 2.0 * SPLIT_BUTTON_WIDTH;
const DETACH_DISTANCE: f32 = 12.0;
const TAB_STATUS_RADIUS: f32 = 3.5;
const TAB_CONTENT_GAP: f32 = 4.0;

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
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let viewport = viewport.with_decorations(false);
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
    grab: egui::Vec2,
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
    pub(super) latency: Option<ConnectionLatencySnapshot>,
    pub(super) x11_statuses: Vec<X11Status>,
    pub(super) sftp: bool,
    pub(super) detachable: bool,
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
    pub(super) can_detach: bool,
    pub(super) split: Option<bool>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    Select(u64),
    Close(u64),
    Move(u64, usize),
    Detach(u64, Option<Pos2>),
    Split(Direction),
    LocalShell,
    Connect(Uuid),
}

impl TabBar {
    #[cfg(target_os = "macos")]
    pub(super) fn is_dragging_tab(&self) -> bool {
        self.drag.is_some()
    }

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
        let controls_left = add_rect.left() - options.split.map_or(0.0, |_| SPLIT_CONTROLS_WIDTH);
        let fullscreen = ui.input(|input| input.viewport().fullscreen.unwrap_or_default());
        let leading = if fullscreen { 0.0 } else { LEADING };
        let strip = Rect::from_min_max(
            bar.min + vec2(leading, 0.0),
            pos2(controls_left - TRAILING, bar.bottom()),
        );
        let reorder_area = strip.with_max_x(controls_left);
        let detach_bounds = bar.expand(DETACH_DISTANCE);
        let width = f32::from(options.width.max(1));
        let content_width = width * tabs.len() as f32;
        let active = tabs.iter().position(|tab| Some(tab.id) == options.active);
        self.scroll
            .reveal(strip.width(), width, active, options.reveal_active);

        let wheel = ui.interact(strip, ui.scope_id().with("scroll"), Sense::hover());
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
        let index_at = |pos: Pos2, drag: Drag| {
            let center = pos.x - drag.grab.x + width * 0.5;
            let index = ((center - strip.left() + self.scroll.offset) / width).floor() as usize;
            index.min(tabs.len().saturating_sub(1))
        };

        if !fullscreen && self.drag.is_none() {
            let blank_left = (strip.left() + content_width - self.scroll.offset).min(strip.right());
            for (id, area) in [
                (
                    "leading",
                    Rect::from_min_max(
                        bar.min + vec2(TRAFFIC_LIGHTS, 0.0),
                        pos2(strip.left(), bar.bottom()),
                    ),
                ),
                (
                    "trailing",
                    Rect::from_min_max(
                        pos2(blank_left, bar.top()),
                        pos2(controls_left, bar.bottom()),
                    ),
                ),
            ] {
                if area.width() <= 0.0 {
                    continue;
                }
                let grip = ui.interact(area, ui.scope_id().with(id), Sense::drag());
                if grip.drag_started_by(PointerButton::Primary) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
            }
        }

        let strip_painter = ui.painter().with_clip_rect(strip);
        let target = self.drag.and_then(|drag| {
            pointer
                .filter(|pos| reorder_area.contains(*pos))
                .map(|pos| index_at(pos, drag))
        });
        let mut action = None;
        let locale = Localizer::current(ui.ctx());
        let detach_label = locale.text("tab-detach");
        for (index, entry) in tabs.iter().enumerate() {
            let rect = Rect::from_min_size(
                strip.min + vec2(index as f32 * width - self.scroll.offset, 0.0),
                vec2(width, HEIGHT),
            );
            let being_dragged = self.drag.is_some_and(|drag| drag.id == entry.id);
            if !rect.intersects(strip) || rect.intersect(strip).width() <= 0.0 {
                continue;
            }
            let tab = TabRect::new(rect, entry.state.is_some());
            let id = ui.scope_id().with(entry.id);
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
            let detach = tab.window.and_then(|rect| {
                let clipped = rect.intersect(strip);
                (clipped.width() > 0.0).then(|| {
                    let enabled = options.can_detach && entry.detachable;
                    let response = button(ui, clipped, id.with("detach"), &detach_label, enabled);
                    if self.drag.is_none() {
                        response.on_hover_text(detach_label.as_ref())
                    } else {
                        response
                    }
                })
            });
            let selected = Some(index) == active;
            if let Some(body) = &body {
                body.widget_info(|| {
                    let label = entry
                        .latency
                        .as_ref()
                        .filter(|_| matches!(entry.state, Some(State::Connected)))
                        .map_or_else(
                            || Cow::Borrowed(entry.title()),
                            |latency| {
                                Cow::Owned(format!(
                                    "{}\n{}",
                                    entry.title(),
                                    latency_text(&locale, latency)
                                ))
                            },
                        );
                    WidgetInfo::selected(Role::Button, true, selected, label)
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
            if let Some(rect) = tab.window {
                paint_window_button(&painter, colors, rect, detach.as_ref(), false);
            }
            tab.paint_close(&painter, colors, close.as_ref());
            if body
                .as_ref()
                .is_some_and(|body| body.drag_started_by(PointerButton::Primary))
                && let Some(origin) = ui.input(|input| input.pointer.press_origin())
            {
                self.drag = Some(Drag {
                    id: entry.id,
                    grab: origin - rect.min,
                });
                ui.ctx().request_repaint();
            } else if close.is_some_and(|response| response.clicked()) {
                action = Some(Action::Close(entry.id));
            } else if detach.is_some_and(|response| response.clicked()) {
                action = Some(Action::Detach(entry.id, None));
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
                    && let Some(pos) = pointer
                {
                    if reorder_area.contains(pos) {
                        action = Some(Action::Move(drag.id, index_at(pos, drag)));
                    } else if options.can_detach
                        && !detach_bounds.contains(pos)
                        && tabs
                            .iter()
                            .any(|entry| entry.id == drag.id && entry.detachable)
                    {
                        let screen_pos = ui.input(|input| {
                            input
                                .viewport()
                                .inner_rect
                                .map(|rect| rect.min + pos.to_vec2())
                        });
                        action = Some(Action::Detach(drag.id, screen_pos));
                    }
                }
            } else if let Some(pos) = pointer
                && let Some((index, entry)) = tabs
                    .iter()
                    .enumerate()
                    .find(|(_, entry)| entry.id == drag.id)
            {
                let painter = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    ui.scope_id().with("dragged_tab"),
                ));
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                let tab = TabRect::new(
                    Rect::from_min_size(pos - drag.grab, vec2(width, HEIGHT)),
                    entry.state.is_some(),
                );
                tab.paint_surface(&painter, colors, entry.sftp, true, false, false);
                tab.paint_content(&painter, colors, sidebar, entry, index, true);
                if let Some(rect) = tab.window {
                    paint_window_button(&painter, colors, rect, None, false);
                }
                tab.paint_close(&painter, colors, None);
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
        let split = options.split.and_then(|enabled| {
            let rect = bar.with_min_x(controls_left).with_max_x(add_rect.left());
            split_buttons(ui, rect, colors, enabled).map(Action::Split)
        });
        ui.painter()
            .hline(bar.x_range(), bar.bottom() - 0.5, colors.divider);
        action.or(picker_action).or(split)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum DetachedAction {
    Return,
    Split(Direction),
}

pub(super) struct DetachedIcon {
    pub(super) image: Option<SystemIcon>,
    pub(super) system_release: Option<String>,
}

pub(super) struct DetachedStatus<'a> {
    pub(super) latency: Option<&'a ConnectionLatencySnapshot>,
    pub(super) x11: &'a [X11Status],
}

pub(super) fn detached_title_bar(
    ui: &mut Ui,
    palette: &ThemePalette,
    title: &str,
    icon: &DetachedIcon,
    status: DetachedStatus<'_>,
    split: Option<bool>,
    can_return: bool,
) -> Option<DetachedAction> {
    let colors = Colors::new(palette, ui.ctx().theme());
    let background = if cfg!(target_os = "macos") && split.is_some() {
        color(&palette.terminal_background)
    } else if cfg!(target_os = "macos") {
        colors.background
    } else {
        colors.panel
    };
    egui::Panel::top("detached_title_bar")
        .exact_size(HEIGHT)
        .frame(egui::Frame::new().fill(background))
        .show(ui, |ui| {
            let row = ui.allocate_space(vec2(ui.available_width(), HEIGHT)).1;
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            let chrome = super::desktop_titlebar::Chrome::new(ui, row);
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            let bar = chrome.content();
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            let bar = row;
            let controls_width = SPLIT_BUTTON_WIDTH
                + if split.is_some() {
                    SPLIT_CONTROLS_WIDTH
                } else {
                    0.0
                };
            let caption =
                paint_detached_title(ui, bar, &colors, title, icon, &status, controls_width);
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            {
                ui.painter()
                    .hline(row.x_range(), row.bottom() - 0.5, colors.divider);
                chrome.show(ui, palette, caption);
            }
            #[cfg(target_os = "macos")]
            if !ui.input(|input| input.viewport().fullscreen.unwrap_or(false))
                && caption.width() > 0.0
                && ui
                    .interact(caption, ui.scope_id().with("drag"), Sense::drag())
                    .drag_started_by(PointerButton::Primary)
            {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
            let _ = caption;
            let return_rect = Rect::from_center_size(
                pos2(bar.right() - SPLIT_BUTTON_WIDTH / 2.0, bar.center().y),
                vec2(26.0, 26.0),
            );
            let locale = Localizer::current(ui.ctx());
            let label = locale.text("tab-return");
            let response = button(
                ui,
                return_rect,
                ui.scope_id().with("return"),
                &label,
                can_return,
            )
            .on_hover_text(label.as_ref());
            paint_window_button(ui.painter(), &colors, return_rect, Some(&response), true);
            let split = split.and_then(|enabled| {
                let right = bar.right() - SPLIT_BUTTON_WIDTH;
                let controls = bar
                    .with_max_x(right)
                    .with_min_x(right - SPLIT_CONTROLS_WIDTH);
                split_buttons(ui, controls, &colors, enabled).map(DetachedAction::Split)
            });
            if response.clicked() {
                Some(DetachedAction::Return)
            } else {
                split
            }
        })
        .inner
}

fn paint_detached_title(
    ui: &Ui,
    bar: Rect,
    colors: &Colors,
    title: &str,
    icon: &DetachedIcon,
    status: &DetachedStatus<'_>,
    controls_width: f32,
) -> Rect {
    let icon_slot = Rect::from_center_size(
        pos2(
            bar.left()
                + if cfg!(target_os = "macos") {
                    TRAFFIC_LIGHTS + 8.0
                } else {
                    16.0
                },
            bar.center().y,
        ),
        egui::Vec2::splat(CONNECTION_ICON_SIZE),
    );
    if let Some(image) = &icon.image {
        image.paint(ui.painter(), icon_slot, colors.text);
    } else {
        paint_default_connection_icon(ui.painter(), icon_slot, colors.text);
    }
    let info_slot = if let Some(latency) = status.latency {
        let center = pos2(icon_slot.right() + 6.0, icon_slot.top() + 2.0);
        ui.painter()
            .circle_filled(center, 3.5, colors.status_dot(Some(latency)));
        icon_slot.with_max_x(center.x + 4.0)
    } else {
        icon_slot
    };
    ui.interact(
        info_slot,
        ui.scope_id().with("connection_icon"),
        Sense::hover(),
    )
    .on_hover_ui(|ui| {
        ui.set_max_width(340.0);
        ui.label(title);
        if let Some(release) = &icon.system_release {
            ui.label(release);
        }
        let locale = Localizer::current(ui.ctx());
        if let Some(latency) = status.latency {
            ui.weak(latency_text(&locale, latency));
        }
        show_x11_status(ui, &locale, status.x11);
    });

    let grip = bar
        .with_min_x(info_slot.right() + 8.0)
        .with_max_x(bar.right() - controls_width);
    let bounds = if cfg!(target_os = "macos") {
        let inset = (grip.left() - bar.left()).max(controls_width) + 8.0;
        bar.shrink2(vec2(inset, 0.0))
    } else {
        grip.shrink2(vec2(8.0, 0.0))
    };
    paint_text(
        ui.painter(),
        bounds,
        title,
        ui_font(13.0, true),
        colors.text,
        Align2::CENTER_CENTER,
    );
    grip
}

fn paint_window_button(
    painter: &Painter,
    colors: &Colors,
    rect: Rect,
    response: Option<&Response>,
    returning: bool,
) {
    let highlight =
        response.is_some_and(|r| r.sense.senses_click() && (r.hovered() || r.has_focus()));
    let ink = if highlight {
        painter.rect_filled(rect, 5, colors.hover);
        colors.text
    } else {
        colors.muted
    };
    let left = Rect::from_center_size(rect.center() + vec2(-1.5, 1.5), vec2(8.0, 8.0));
    let right = left.translate(vec2(3.0, -3.0));
    let (back, front) = if returning {
        (right, left)
    } else {
        (left, right)
    };
    painter.rect_stroke(
        back,
        1,
        Stroke::new(1.0, ink.gamma_multiply(0.52)),
        StrokeKind::Inside,
    );
    painter.rect_stroke(front, 1, Stroke::new(1.0, ink), StrokeKind::Inside);
}

fn split_buttons(ui: &Ui, rect: Rect, colors: &Colors, enabled: bool) -> Option<Direction> {
    let locale = Localizer::current(ui.ctx());
    let mut clicked = None;
    for (index, command) in [Command::SplitRight, Command::SplitDown]
        .into_iter()
        .enumerate()
    {
        let direction = command.split_direction()?;
        let center = pos2(
            rect.left() + (index as f32 + 0.5) * SPLIT_BUTTON_WIDTH,
            rect.center().y,
        );
        let slot = Rect::from_center_size(center, vec2(26.0, 26.0));
        let label = locale.text(command.message());
        let response = button(
            ui,
            slot,
            ui.scope_id().with(command.message()),
            &label,
            enabled,
        );
        let highlighted = enabled && (response.hovered() || response.has_focus());
        let ink = if highlighted {
            colors.text
        } else if enabled {
            colors.muted
        } else {
            colors.muted.gamma_multiply(0.45)
        };
        if highlighted {
            ui.painter().rect_filled(slot, 4, colors.hover);
        }
        let icon = Rect::from_center_size(center, vec2(14.0, 14.0)).shrink(0.5);
        let stroke = Stroke::new(1.0, ink);
        ui.painter()
            .rect_stroke(icon, 2, stroke, StrokeKind::Inside);
        match direction {
            Direction::Right => ui.painter().vline(center.x, icon.y_range(), stroke),
            Direction::Down => ui.painter().hline(icon.x_range(), center.y, stroke),
        };
        let tooltip = command.shortcut(&Default::default()).map_or_else(
            || label.to_string(),
            |binding| format!("{label} ({})", ui.ctx().format_shortcut(&binding)),
        );
        if response.on_hover_text(tooltip).clicked() {
            clicked = Some(direction);
        }
    }
    clicked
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
    danger: Color32,
    latency_moderate: Color32,
    latency_high: Color32,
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
            danger: color(&palette.danger),
            latency_moderate: color(if dark { "#e5c07b" } else { "#9a6700" }),
            latency_high: color(if dark { "#e98b4a" } else { "#b45309" }),
        }
    }

    fn status_dot(&self, latency: Option<&ConnectionLatencySnapshot>) -> Color32 {
        match latency.map(|value| value.state) {
            None | Some("good") => self.success,
            Some("moderate") => self.latency_moderate,
            Some("high") => self.latency_high,
            Some("poor" | "timeout") => self.danger,
            Some(_) => self.muted,
        }
    }
}

struct TabRect {
    surface: Rect,
    body: Rect,
    close: Rect,
    window: Option<Rect>,
}

impl TabRect {
    fn new(rect: Rect, has_window_button: bool) -> Self {
        let close = Rect::from_center_size(
            pos2(rect.right() - CLOSE_WIDTH / 2.0, rect.center().y),
            vec2(CLOSE_WIDTH, 20.0),
        );
        let window = has_window_button.then(|| close.translate(vec2(-WINDOW_BUTTON_OFFSET, 0.0)));
        Self {
            surface: rect.with_min_y(rect.top() + 3.0),
            body: rect.with_max_x(window.unwrap_or(close).left()),
            close,
            window,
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
        let icon = pos2(self.body.left() + 12.0, self.body.center().y);
        if tab.state.is_some() {
            sidebar.paint_connection_icon(painter, icon, tab.icon, ink);
        } else {
            super::settings::paint_gear(painter, icon, ink);
        }
        let order = painter.text(
            pos2(
                icon.x + CONNECTION_ICON_SIZE / 2.0 + TAB_CONTENT_GAP,
                icon.y,
            ),
            Align2::LEFT_CENTER,
            index + 1,
            ui_font(11.0, true),
            colors.muted,
        );
        let mut title_right = self.body.right() - 1.0;
        if matches!(tab.state, Some(State::Connected)) {
            painter.circle_filled(
                pos2(title_right - TAB_STATUS_RADIUS, icon.y),
                TAB_STATUS_RADIUS,
                colors.status_dot(tab.latency.as_ref()),
            );
            title_right -= 2.0 * TAB_STATUS_RADIUS + TAB_CONTENT_GAP;
        }
        let title = Rect::from_min_max(
            pos2(order.right() + TAB_CONTENT_GAP, self.body.top()),
            pos2(title_right, self.body.bottom()),
        );
        paint_text(
            painter,
            title,
            tab.title(),
            ui_font(13.0, active),
            ink,
            Align2::LEFT_CENTER,
        );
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
            let locale = Localizer::current(ui.ctx());
            if let (State::Connected, Some(latency)) = (state, entry.latency.as_ref()) {
                ui.weak(latency_text(&locale, latency));
            } else {
                ui.weak(locale.text(state.message()));
            }
            show_x11_status(ui, &locale, &entry.x11_statuses);
        }
    });
}

fn show_x11_status(ui: &mut Ui, locale: &Localizer, statuses: &[X11Status]) {
    if statuses == [X11Status::Enabled] {
        ui.weak(locale.text("ssh-x11-enabled"));
    }
    for status in statuses {
        if let X11Status::Unavailable(reason) = status {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                locale.with("ssh-x11-unavailable", [("reason", reason.as_ref().into())]),
            );
        }
    }
}

fn latency_text<'a>(locale: &'a Localizer, latency: &'a ConnectionLatencySnapshot) -> Cow<'a, str> {
    match latency.state {
        "measuring" => locale.text("tab-latency-measuring"),
        "timeout" => locale.text("tab-latency-timeout"),
        "stale" => locale.text("tab-latency-stale"),
        "unavailable" => locale.text("tab-latency-unavailable"),
        _ => locale.with(
            "tab-latency-measured",
            [
                ("ms", latency.milliseconds.into()),
                ("updated", latency.updated_at.as_str().into()),
            ],
        ),
    }
}

pub(super) fn button(ui: &Ui, rect: Rect, id: egui::Id, label: &str, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn paint_text(
    painter: &Painter,
    bounds: Rect,
    title: &str,
    font: FontId,
    ink: Color32,
    alignment: Align2,
) {
    if bounds.width() > 0.0 {
        let mut job = egui::text::LayoutJob::simple_singleline(title.into(), font, ink);
        job.wrap.max_width = bounds.width();
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = painter.layout_job(job);
        let pos = alignment.align_size_within_rect(galley.size(), bounds).min;
        painter.with_clip_rect(bounds).galley(pos, galley, ink);
    }
}
