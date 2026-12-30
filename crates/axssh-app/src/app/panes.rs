//! Terminal layout and focus within one workspace tab.

use axssh_config::config::PaneNodeSnapshot;
use axssh_config::config::{AppearanceSettings, ThemePalette};
use eframe::egui::{self, Id, Key, Modifiers, Rect, Ui, vec2};
use uuid::Uuid;

use super::{color, i18n::Localizer, session::X11Status, tab_bar, terminal::TerminalView};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    Right,
    Down,
}

enum Layout {
    Pane(u64),
    Split {
        id: u64,
        direction: Direction,
        ratio: f32,
        first: Box<Self>,
        second: Box<Self>,
    },
}

impl Layout {
    fn snapshot(&self, id: impl Copy + Fn(u64) -> Uuid) -> PaneNodeSnapshot {
        match self {
            Self::Pane(pane) => PaneNodeSnapshot::Leaf(id(*pane)),
            Self::Split {
                direction,
                ratio,
                first,
                second,
                ..
            } => PaneNodeSnapshot::Split {
                axis: match direction {
                    Direction::Right => "columns",
                    Direction::Down => "rows",
                }
                .into(),
                ratio_milli: (ratio.clamp(0.1, 0.9) * 1000.0).round() as u16,
                first: Box::new(first.snapshot(id)),
                second: Box::new(second.snapshot(id)),
            },
        }
    }

    fn restore(
        node: &PaneNodeSnapshot,
        pane: &mut impl FnMut(Uuid) -> Option<u64>,
    ) -> Option<Self> {
        match node {
            PaneNodeSnapshot::Leaf(id) => pane(*id).map(Self::Pane),
            PaneNodeSnapshot::Split {
                axis,
                ratio_milli,
                first,
                second,
            } => match (Self::restore(first, pane), Self::restore(second, pane)) {
                (Some(first), Some(second)) => Some(Self::Split {
                    id: second.first(),
                    direction: if axis == "columns" {
                        Direction::Right
                    } else {
                        Direction::Down
                    },
                    ratio: f32::from(*ratio_milli) / 1000.0,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (first, second) => first.or(second),
            },
        }
    }

    fn first(&self) -> u64 {
        match self {
            Self::Pane(id) => *id,
            Self::Split { first, .. } => first.first(),
        }
    }

    fn split(&mut self, target: u64, id: u64, direction: Direction) -> bool {
        match self {
            Self::Pane(pane) if *pane == target => {
                *self = Self::Split {
                    id,
                    direction,
                    ratio: 0.5,
                    first: Box::new(Self::Pane(target)),
                    second: Box::new(Self::Pane(id)),
                };
                true
            }
            Self::Pane(_) => false,
            Self::Split { first, second, .. } => {
                first.split(target, id, direction) || second.split(target, id, direction)
            }
        }
    }

    fn remove(&mut self, target: u64) {
        if let Self::Split { first, second, .. } = self {
            if matches!(**first, Self::Pane(id) if id == target) {
                *self = std::mem::replace(second.as_mut(), Self::Pane(target));
            } else if matches!(**second, Self::Pane(id) if id == target) {
                *self = std::mem::replace(first.as_mut(), Self::Pane(target));
            } else {
                first.remove(target);
                second.remove(target);
            }
        }
    }

    fn layout(
        &mut self,
        ui: &Ui,
        rect: Rect,
        palette: &ThemePalette,
        panes: &mut Vec<(u64, Rect)>,
    ) -> bool {
        match self {
            Self::Pane(id) => {
                panes.push((*id, rect));
                false
            }
            Self::Split {
                id,
                direction,
                ratio,
                first,
                second,
            } => {
                let ([a, b], drag_ended) = divider(ui, *id, rect, *direction, ratio, palette);
                let first_drag_ended = first.layout(ui, a, palette, panes);
                let second_drag_ended = second.layout(ui, b, palette, panes);
                drag_ended || first_drag_ended || second_drag_ended
            }
        }
    }
}

pub(super) struct TerminalPanes {
    layout: Layout,
    views: Vec<TerminalView>,
    focused: u64,
}

impl TerminalPanes {
    pub(super) fn workspace_layout(&self, id: impl Copy + Fn(u64) -> Uuid) -> PaneNodeSnapshot {
        self.layout.snapshot(id)
    }

    pub(super) fn workspace_views(&self) -> &[TerminalView] {
        &self.views
    }

    pub(super) fn restore(
        node: &PaneNodeSnapshot,
        focused: Option<Uuid>,
        mut open: impl FnMut(Uuid) -> Option<TerminalView>,
    ) -> Option<Self> {
        let mut views = Vec::new();
        let mut focused_id = None;
        let layout = Layout::restore(node, &mut |id| {
            let view = open(id)?;
            let view_id = view.id();
            if focused == Some(id) {
                focused_id = Some(view_id);
            }
            views.push(view);
            Some(view_id)
        })?;
        let focused = focused_id.unwrap_or_else(|| layout.first());
        for view in &mut views {
            view.blur();
        }
        Some(Self {
            layout,
            views,
            focused,
        })
    }

    pub(super) fn new(view: TerminalView) -> Self {
        let id = view.id();
        Self {
            layout: Layout::Pane(id),
            views: vec![view],
            focused: id,
        }
    }

    pub(super) fn root(&self) -> &TerminalView {
        &self.views[0]
    }

    pub(super) fn x11_statuses(&self) -> Vec<X11Status> {
        let mut statuses = Vec::new();
        for status in self.views.iter().filter_map(TerminalView::x11_status) {
            if !statuses.contains(&status) {
                statuses.push(status);
            }
        }
        statuses
    }

    pub(super) fn focused_view(&self) -> &TerminalView {
        self.views
            .iter()
            .find(|view| view.id() == self.focused)
            .unwrap_or_else(|| self.root())
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.views.iter().any(TerminalView::dialog_open)
    }

    pub(super) fn target(&self, focus: Option<Id>) -> Option<&TerminalView> {
        self.views.iter().find(|view| view.menu_target(focus))
    }

    pub(super) fn target_mut(&mut self, focus: Id) -> Option<&mut TerminalView> {
        self.views
            .iter_mut()
            .find(|view| view.menu_target(Some(focus)))
    }

    pub(super) fn remote_command_target(&self, focus: Option<Id>) -> Option<&TerminalView> {
        match focus {
            Some(_) => self.target(focus),
            None => Some(self.focused_view()),
        }
        .filter(|view| view.can_run_remote_command())
    }

    pub(super) fn open_ssh_tool(&mut self, focus: Option<Id>, forwarding: bool) {
        if let Some(target) = self.remote_command_target(focus).map(TerminalView::id)
            && let Some(view) = self.views.iter_mut().find(|view| view.id() == target)
        {
            self.focused = target;
            if forwarding {
                view.open_forwarding();
            } else {
                view.open_remote_command();
            }
        }
    }

    pub(super) fn blur(&mut self) {
        for view in &mut self.views {
            view.blur();
        }
    }

    pub(super) fn request_focus(&mut self) {
        for view in &mut self.views {
            if view.id() == self.focused {
                view.request_focus();
            } else {
                view.set_visible(true);
            }
        }
    }

    pub(super) fn disconnect(&mut self) {
        for view in &mut self.views {
            view.disconnect();
        }
    }

    pub(super) fn split(&mut self, mut view: TerminalView, direction: Direction) {
        if self.layout.split(self.focused, view.id(), direction) {
            self.focused = view.id();
            view.request_focus();
            self.views.push(view);
        }
    }

    fn close(&mut self, id: u64) {
        if let Some(index) = self
            .views
            .iter()
            .position(|view| view.id() == id)
            .filter(|&i| i > 0)
        {
            self.remove(index);
            self.request_focus();
        }
    }

    fn remove(&mut self, index: usize) {
        let mut view = self.views.remove(index);
        let id = view.id();
        view.disconnect();
        self.layout.remove(id);
        if self.focused == id {
            self.focused = self.views[index.saturating_sub(1)].id();
        }
    }

    // The tab owner closes the last pane along with its tab or window.
    pub(super) fn close_exited_panes(&mut self, visible: bool) -> bool {
        let focused = self.focused;
        while let Some(index) = self.views.iter().position(TerminalView::shell_exited) {
            if self.views.len() == 1 {
                return true;
            }
            self.remove(index);
        }
        if visible && self.focused != focused {
            self.request_focus();
        }
        false
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        settings: &AppearanceSettings,
        palette: &ThemePalette,
    ) {
        let bounds = ui.available_rect_before_wrap();
        let mut regions = Vec::with_capacity(self.views.len());
        let drag_ended = self.layout.layout(ui, bounds, palette, &mut regions);
        let locale = Localizer::current(ui.ctx());
        let close = locale.text("terminal-close-pane");
        let prompt = self
            .views
            .iter()
            .find(|view| view.dialog_open())
            .map(TerminalView::id);
        if drag_ended && prompt.is_none() {
            self.request_focus();
        }
        let root = self.root().id();
        let mut close_pane = None;

        for (id, rect) in regions {
            let Some(view) = self.views.iter_mut().find(|view| view.id() == id) else {
                continue;
            };
            let mut pane = ui.new_child(
                egui::UiBuilder::new()
                    .scope_id(ui.scope_id().with(("terminal-pane", id)))
                    .max_rect(rect),
            );
            pane.shrink_clip_rect(rect);
            view.show(
                &mut pane,
                settings,
                palette,
                prompt == Some(id),
                prompt.is_none(),
            );
            if id != root && rect.width() >= 20.0 && rect.height() >= 20.0 {
                let slot =
                    Rect::from_min_size(rect.right_top() + vec2(-20.0, 0.0), vec2(20.0, 20.0));
                let button =
                    tab_bar::button(&pane, slot, pane.scope_id().with("close"), &close, true);
                let painter = pane.painter();
                let background = if button.hovered() || button.has_focus() {
                    &palette.panel_alt
                } else {
                    &palette.panel
                };
                painter.rect_filled(slot.shrink(1.0), 3, color(background));
                let center = slot.center();
                let stroke = egui::Stroke::new(1.2, color(&palette.text));
                painter.line_segment([center - vec2(3.0, 3.0), center + vec2(3.0, 3.0)], stroke);
                painter.line_segment([center - vec2(3.0, -3.0), center + vec2(3.0, -3.0)], stroke);
                if button.on_hover_text(close.as_ref()).clicked() {
                    close_pane = Some(id);
                }
            }
        }
        if let Some(target) = self.target(ui.memory(|memory| memory.focused()))
            && target.id() != self.focused
        {
            self.focused = target.id();
            ui.ctx().request_repaint();
        }
        if let Some(id) = close_pane {
            self.close(id);
            ui.ctx().request_repaint();
        }
        if let Some(view) = self.views.iter_mut().find(|view| Some(view.id()) == prompt) {
            view.show_remote_command(ui, palette);
        }
        let window_focused = ui.input(|input| input.focused);
        for view in &self.views {
            view.set_latency_foreground(window_focused && view.id() == self.focused);
        }
    }

    pub(super) fn take_remote_path(&mut self) -> Option<super::session::RemotePath> {
        if self.views.iter().any(TerminalView::dialog_open) {
            return None;
        }
        self.views
            .iter_mut()
            .find_map(TerminalView::take_remote_path)
    }
}

fn divider(
    ui: &Ui,
    id: u64,
    rect: Rect,
    direction: Direction,
    ratio: &mut f32,
    palette: &ThemePalette,
) -> ([Rect; 2], bool) {
    let columns = direction == Direction::Right;
    let size = if columns { rect.width() } else { rect.height() }.max(0.0);
    let gap = 5.0_f32.min(size);
    let space = size - gap;
    let split = space * *ratio;
    let (a, handle, b, cursor) = if columns {
        let x = rect.left() + split;
        (
            rect.with_max_x(x),
            rect.with_min_x(x).with_max_x(x + gap),
            rect.with_min_x(x + gap),
            egui::CursorIcon::ResizeHorizontal,
        )
    } else {
        let y = rect.top() + split;
        (
            rect.with_max_y(y),
            rect.with_min_y(y).with_max_y(y + gap),
            rect.with_min_y(y + gap),
            egui::CursorIcon::ResizeVertical,
        )
    };
    let response = ui
        .interact(
            handle,
            ui.scope_id().with(("terminal-divider", id)),
            egui::Sense::click_and_drag(),
        )
        .on_hover_and_drag_cursor(cursor);
    if response.clicked_by(egui::PointerButton::Primary) {
        response.request_focus();
    }
    let locale = Localizer::current(ui.ctx());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            locale.text("terminal-resize-panes"),
        )
    });
    if response.has_focus() {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: columns,
                    vertical_arrows: !columns,
                    ..Default::default()
                },
            )
        });
    }
    let highlighted = response.hovered() || response.dragged() || response.has_focus();
    let stroke = egui::Stroke::new(
        1.0,
        color(if highlighted {
            &palette.accent
        } else {
            &palette.border
        }),
    );
    let center = handle.center();
    if columns {
        ui.painter().vline(center.x, handle.y_range(), stroke);
    } else {
        ui.painter().hline(handle.x_range(), center.y, stroke);
    }
    if space > 0.0 {
        let delta = response.drag_delta();
        let primary = egui::PointerButton::Primary;
        let next = if response.double_clicked_by(primary) {
            0.5
        } else if response.dragged_by(primary) {
            *ratio + (if columns { delta.x } else { delta.y }) / space
        } else if response.has_focus() {
            ui.input_mut(|input| {
                let mut pressed = |key| input.consume_key(Modifiers::NONE, key);
                let (less, more) = if columns {
                    (Key::ArrowLeft, Key::ArrowRight)
                } else {
                    (Key::ArrowUp, Key::ArrowDown)
                };
                if pressed(Key::Enter) || pressed(Key::Space) {
                    0.5
                } else if pressed(Key::Home) {
                    0.1
                } else if pressed(Key::End) {
                    0.9
                } else if pressed(less) {
                    *ratio - 0.05
                } else if pressed(more) {
                    *ratio + 0.05
                } else {
                    *ratio
                }
            })
        } else {
            *ratio
        }
        .clamp(0.1, 0.9);
        if next != *ratio {
            *ratio = next;
            ui.ctx().request_repaint();
        }
    }
    ([a, b], response.drag_stopped())
}
