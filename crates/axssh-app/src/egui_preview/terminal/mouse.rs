use std::sync::Arc;

use axssh_terminal::terminal::{
    TerminalMouseButton as Button, TerminalMouseEvent, TerminalMouseEventKind as Kind,
    TerminalMouseModifiers, TerminalSnapshot,
};
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Response, Ui, Vec2};
use tokio::sync::{mpsc, oneshot};

use super::{AppearanceSettings, Cell, Frame, Grid, Intent, Selection, TerminalView};
use crate::egui_preview::session::links::Link;

#[derive(Default)]
pub(super) struct State {
    held: Option<HeldButton>,
    local_press: Option<LocalPress>,
    local_click: Option<LocalClick>,
    pointer: Option<Pos2>,
    modifiers: Modifiers,
    link_press: Option<LinkPress>,
    pub(super) link_hover: Option<(usize, usize)>,
    scroll: Vec2,
    wheel_to_program: bool,
    pub(super) right_click: RightClick,
}

#[derive(Default, PartialEq, Eq)]
pub(super) enum RightClick {
    #[default]
    Menu,
    Clipboard {
        paste_only: bool,
    },
    Program,
}

struct LinkPress {
    origin: Pos2,
    cell: (usize, usize),
    target: Link,
    cancelled: bool,
}

struct HeldButton {
    button: PointerButton,
    release: mpsc::OwnedPermit<Intent>,
    last: Point,
    modifiers: TerminalMouseModifiers,
    consume_alt: bool,
}

struct LocalPress {
    cell: Cell,
    origin: Pos2,
    began: f64,
    dragged: bool,
}

struct LocalClick {
    cell: Cell,
    released: f64,
    count: u8,
}

#[derive(Clone, Copy)]
struct Point {
    cell: (usize, usize),
    pixels: (usize, usize),
}

impl Point {
    fn intent(
        self,
        button: Button,
        kind: Kind,
        modifiers: TerminalMouseModifiers,
        steps: u8,
    ) -> Intent {
        Intent::Mouse {
            event: TerminalMouseEvent {
                kind,
                button,
                row: self.cell.0,
                column: self.cell.1,
                modifiers,
            },
            pixels: self.pixels,
            steps,
        }
    }
}

impl HeldButton {
    fn release(self) {
        self.release.send(
            self.last
                .intent(button(self.button), Kind::Release, self.modifiers, 1),
        );
    }
}

impl TerminalView {
    pub(super) fn update_mouse_selection(
        &mut self,
        previous: &TerminalSnapshot,
        current: &TerminalSnapshot,
        exited: bool,
    ) {
        if exited
            || previous.viewport_mode != current.viewport_mode
            || previous.display_offset != current.display_offset
            || previous.max_columns != current.max_columns
            || previous.lines.len() != current.lines.len()
        {
            self.selection = None;
            self.selection_reply = None;
            self.mouse.local_press = None;
            self.mouse.local_click = None;
            return;
        }
        // Row identities work even when the watch channel coalesces snapshots.
        let unchanged = |row| {
            previous
                .lines
                .get(row)
                .zip(current.lines.get(row))
                .is_some_and(|(old, new)| Arc::ptr_eq(old, new))
        };
        if self
            .mouse
            .local_press
            .as_ref()
            .is_some_and(|press| !unchanged(press.cell.0))
        {
            self.mouse.local_press = None;
            self.selection = None;
        }
        if self
            .mouse
            .local_click
            .as_ref()
            .is_some_and(|click| !unchanged(click.cell.0))
        {
            self.mouse.local_click = None;
        }
        if let Some(Selection { start, end }) = self.selection
            && !(start.0.min(end.0)..=start.0.max(end.0)).all(unchanged)
        {
            self.selection = None;
        }
    }

    pub(super) fn cancel_mouse(&mut self) {
        if let Some(held) = self.mouse.held.take() {
            held.release();
        }
        self.mouse = State::default();
    }

    pub(super) fn handle_mouse(
        &mut self,
        ui: &Ui,
        response: &Response,
        frame: &Frame,
        grid: Grid,
        settings: &AppearanceSettings,
    ) {
        let reporting = frame.terminal.mouse_reporting;
        let local_first = settings.terminal_mouse_local_selection_priority;
        let forwards_button = |mods: Modifiers| {
            frame.terminal.mouse_button_reporting_active
                && !mods.shift
                && (!local_first || mods.alt)
        };
        let inverse = ui
            .ctx()
            .layer_transform_from_global(ui.layer_id())
            .unwrap_or_default();
        let point = |pos: Pos2| {
            let pos = inverse * pos;
            let distance = (pos - grid.origin).max(Vec2::ZERO) * ui.ctx().pixels_per_point();
            Point {
                cell: grid.hit(pos, &frame.terminal),
                pixels: (
                    (distance.x as usize).saturating_add(1),
                    (distance.y as usize).saturating_add(1),
                ),
            }
        };
        let hit = |pos: Pos2| {
            response.interact_rect.contains(inverse * pos)
                && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
        };
        let grid_cell = |pos: Pos2| {
            let local = inverse * pos;
            let cell = point(pos).cell;
            (hit(pos)
                && grid.bounds.contains(local)
                && grid.cell(cell.0, cell.1, 1).contains(local))
            .then_some(cell)
        };
        let link_cell = |pos| grid_cell(pos).filter(|&cell| frame.links.at(cell).is_some());
        let selection_cell = |(row, column): Cell| {
            let column = frame
                .terminal
                .lines
                .get(row)
                .map_or(column, |line| super::logical_column(line, column));
            (row, column)
        };
        let (click_distance, click_duration, click_delay) = ui.ctx().options(|options| {
            let input = &options.input_options;
            (
                input.max_click_dist,
                input.max_click_duration,
                input.max_double_click_delay,
            )
        });
        let (events, pointer_pos, current_mods, right_down, right_released, time) =
            ui.input(|input| {
                let pointer = &input.pointer;
                (
                    input
                        .events
                        .iter()
                        .filter(|event| {
                            matches!(
                                event,
                                Event::PointerButton { .. }
                                    | Event::PointerMoved(_)
                                    | Event::PointerGone
                                    | Event::MouseWheel { .. }
                                    | Event::Key { .. }
                                    | Event::ModifiersChanged(_)
                            )
                        })
                        .cloned()
                        .collect::<Vec<_>>(),
                    pointer.hover_pos(),
                    input.modifiers,
                    pointer.secondary_down(),
                    pointer.button_released(PointerButton::Secondary),
                    input.time,
                )
            });
        if !right_down && !right_released {
            self.mouse.right_click = RightClick::Menu;
        }
        if let Some((revision, reply)) = &mut self.selection_reply {
            match reply.try_recv() {
                Ok(selection) if *revision == frame.revision => {
                    self.selection = Some(selection);
                    self.selection_reply = None;
                    self.copy_mouse_selection(frame.revision, settings);
                }
                Ok(_) | Err(oneshot::error::TryRecvError::Closed) => self.selection_reply = None,
                Err(oneshot::error::TryRecvError::Empty) => {}
            }
        }
        // The pointer state exposed by egui already includes the whole input
        // batch. Replay positions to route wheels before a later pane crossing.
        let has_pointer_update = events.iter().any(|event| {
            matches!(
                event,
                Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone
            )
        });
        let mut pos = if has_pointer_update {
            self.mouse.pointer
        } else {
            pointer_pos
        };
        let mut mods = self.mouse.modifiers;
        for event in events {
            match event {
                Event::PointerMoved(next) => {
                    pos = Some(next);
                    let at = point(next);
                    if let Some(press) = &mut self.mouse.link_press {
                        press.cancelled |=
                            !hit(next) || press.origin.distance(next) > click_distance;
                    } else if let Some(held) = &mut self.mouse.held {
                        held.last = at;
                        held.modifiers = modifiers(mods, held.consume_alt);
                        if reporting.drag || reporting.motion {
                            let motion =
                                at.intent(button(held.button), Kind::Motion, held.modifiers, 1);
                            // Motion can be dropped when input is busy. Release has its own slot.
                            let _queued = self.session.intents().try_send(motion).is_ok();
                        }
                    } else if let Some(press) = &mut self.mouse.local_press {
                        let end = selection_cell(at.cell);
                        press.dragged |=
                            press.cell != end || press.origin.distance(next) > click_distance;
                        self.selection = press.dragged.then_some(Selection {
                            start: press.cell,
                            end,
                        });
                        if press.dragged {
                            self.mouse.local_click = None;
                        }
                    } else if hit(next) && reporting.motion && forwards_button(mods) {
                        let motion =
                            at.intent(Button::None, Kind::Motion, modifiers(mods, local_first), 1);
                        let _queued = self.session.intents().try_send(motion).is_ok();
                    }
                }
                Event::PointerButton {
                    pos: next,
                    button: pressed_button,
                    pressed,
                    modifiers: event_mods,
                } => {
                    pos = Some(next);
                    mods = event_mods;
                    let at = point(next);
                    if !pressed {
                        if pressed_button == PointerButton::Primary
                            && let Some(press) = self.mouse.link_press.take()
                        {
                            if !press.cancelled
                                && link_modifier(mods)
                                && press.origin.distance(next) <= click_distance
                                && link_cell(next)
                                    .and_then(|cell| frame.links.at(cell))
                                    .zip(frame.links.at(press.cell))
                                    .is_some_and(|(release, down)| {
                                        std::ptr::eq(release, down) && down == &press.target
                                    })
                            {
                                let (reply, result) = oneshot::channel();
                                if self.send(Intent::OpenLink {
                                    revision: frame.revision,
                                    cell: press.cell,
                                    reply,
                                }) {
                                    self.link_reply = Some(result);
                                }
                            }
                            continue;
                        }
                        if self
                            .mouse
                            .held
                            .as_ref()
                            .is_some_and(|held| held.button == pressed_button)
                            && let Some(mut held) = self.mouse.held.take()
                        {
                            held.last = at;
                            held.modifiers = modifiers(mods, held.consume_alt);
                            held.release();
                        }
                        if pressed_button == PointerButton::Secondary
                            && let RightClick::Clipboard { paste_only } = self.mouse.right_click
                            && response.secondary_clicked()
                            && hit(next)
                        {
                            response.request_focus();
                            if self.selection.is_some() && !paste_only {
                                if self.copy_selection(frame.revision) {
                                    self.selection = None;
                                }
                            } else {
                                self.paste_from_clipboard(None);
                            }
                        }
                        if pressed_button == PointerButton::Primary
                            && let Some(press) = self.mouse.local_press.take()
                        {
                            let start = press.cell;
                            let end = selection_cell(at.cell);
                            if press.dragged
                                || start != end
                                || press.origin.distance(next) > click_distance
                            {
                                self.mouse.local_click = None;
                                self.selection = Some(Selection { start, end });
                                // Keep quick drags selectable without overwriting the clipboard.
                                const MIN_AUTO_COPY_DRAG_SECONDS: f64 = 0.2;
                                if time - press.began >= MIN_AUTO_COPY_DRAG_SECONDS {
                                    self.copy_mouse_selection(frame.revision, settings);
                                }
                            } else if grid_cell(next).is_some()
                                && time - press.began <= click_duration
                            {
                                let count = self
                                    .mouse
                                    .local_click
                                    .take()
                                    .filter(|click| {
                                        click.cell == end
                                            && press.began - click.released < click_delay
                                    })
                                    .map_or(1, |click| click.count + 1);
                                if count < 3 {
                                    self.mouse.local_click = Some(LocalClick {
                                        cell: end,
                                        released: time,
                                        count,
                                    });
                                }
                                if count >= 2 {
                                    let (reply, receive) = oneshot::channel();
                                    if self.send(Intent::Select {
                                        revision: frame.revision,
                                        cell: end,
                                        line: count == 3,
                                        reply,
                                    }) {
                                        self.selection_reply = Some((frame.revision, receive));
                                    }
                                }
                            } else {
                                self.mouse.local_click = None;
                            }
                        }
                        continue;
                    }
                    if !hit(next)
                        || !(response.contains_pointer()
                            || response.is_pointer_button_down_on()
                            || response.clicked_by(pressed_button))
                    {
                        self.mouse.local_click = None;
                        continue;
                    }
                    if pressed_button != PointerButton::Primary {
                        self.mouse.local_click = None;
                    }
                    if pressed_button == PointerButton::Secondary {
                        self.mouse.right_click = if forwards_button(mods) {
                            RightClick::Program
                        } else if !mods.shift
                            && (settings.right_click_copy_or_paste
                                || settings.copy_selection_on_select)
                        {
                            RightClick::Clipboard {
                                paste_only: settings.copy_selection_on_select,
                            }
                        } else {
                            RightClick::Menu
                        };
                    }
                    if pressed_button == PointerButton::Primary
                        && self.mouse.held.is_none()
                        && link_modifier(mods)
                        && let Some(cell) = link_cell(next)
                        && let Some(target) = frame.links.at(cell)
                    {
                        response.request_focus();
                        self.mouse.local_click = None;
                        self.mouse.link_press = Some(LinkPress {
                            origin: next,
                            cell,
                            target: target.clone(),
                            cancelled: false,
                        });
                        continue;
                    }
                    if let Some(press) = &mut self.mouse.link_press {
                        press.cancelled = true;
                        continue;
                    }
                    if forwards_button(mods) && self.mouse.local_press.is_none() {
                        self.mouse.local_click = None;
                        response.request_focus();
                        if self.mouse.held.is_none() {
                            self.press_remote_button(
                                pressed_button,
                                at,
                                modifiers(mods, local_first),
                                local_first,
                            );
                        }
                    } else if pressed_button == PointerButton::Primary && self.mouse.held.is_none()
                    {
                        self.selection = None;
                        self.selection_reply = None;
                        if let Some(cell) = grid_cell(next) {
                            self.mouse.local_press = Some(LocalPress {
                                origin: next,
                                cell: selection_cell(cell),
                                began: time,
                                dragged: false,
                            });
                        } else {
                            self.mouse.local_click = None;
                        }
                    }
                }
                Event::PointerGone => {
                    pos = None;
                    if let Some(held) = self.mouse.held.take() {
                        held.release();
                    }
                    self.mouse.local_press = None;
                    self.mouse.local_click = None;
                    self.mouse.link_press = None;
                    self.mouse.scroll = Vec2::ZERO;
                }
                Event::Key { modifiers, .. } | Event::ModifiersChanged(modifiers) => {
                    mods = modifiers;
                    if !link_modifier(mods)
                        && let Some(press) = &mut self.mouse.link_press
                    {
                        press.cancelled = true;
                    }
                }
                Event::MouseWheel {
                    unit,
                    delta,
                    modifiers: event_mods,
                    ..
                } => {
                    mods = event_mods;
                    if let Some(at) = pos.filter(|pos| hit(*pos)) {
                        self.mouse.local_click = None;
                        if let Some(press) = &mut self.mouse.link_press {
                            press.cancelled = true;
                        }
                        let rows = match unit {
                            egui::MouseWheelUnit::Point => {
                                delta / egui::vec2(grid.width, grid.height)
                            }
                            egui::MouseWheelUnit::Line => delta,
                            egui::MouseWheelUnit::Page => {
                                delta
                                    * egui::vec2(
                                        frame.terminal.max_columns.max(1) as f32,
                                        frame.terminal.lines.len().max(1) as f32,
                                    )
                            }
                        };
                        self.wheel(rows, point(at), mods, frame);
                    }
                }
                _ => {}
            }
        }
        self.mouse.pointer = pos;
        self.mouse.modifiers = current_mods;
        let modifier_held = link_modifier(current_mods);
        if !modifier_held && let Some(press) = &mut self.mouse.link_press {
            press.cancelled = true;
        }
        self.mouse.link_hover = if modifier_held
            && self.mouse.held.is_none()
            && self.mouse.local_press.is_none()
            && self
                .mouse
                .link_press
                .as_ref()
                .is_none_or(|press| !press.cancelled)
        {
            pos.filter(|_| response.contains_pointer())
                .and_then(link_cell)
        } else {
            None
        };
    }

    fn press_remote_button(
        &mut self,
        button_pressed: PointerButton,
        at: Point,
        modifiers: TerminalMouseModifiers,
        consume_alt: bool,
    ) {
        // Reserve release before accepting a press so a busy queue cannot strand a button.
        let intents = self.session.intents();
        let Ok(release) = intents.clone().try_reserve_owned() else {
            self.input_busy = true;
            return;
        };
        let accepted = intents
            .try_send(at.intent(button(button_pressed), Kind::Press, modifiers, 1))
            .is_ok();
        self.input_busy = !accepted;
        if accepted {
            self.selection = None;
            self.selection_reply = None;
            self.mouse.held = Some(HeldButton {
                button: button_pressed,
                release,
                last: at,
                modifiers,
                consume_alt,
            });
        }
    }

    fn wheel(&mut self, rows: Vec2, at: Point, mods: Modifiers, frame: &Frame) {
        let remote = frame.terminal.mouse_wheel_reporting_active && !mods.shift;
        if remote != self.mouse.wheel_to_program {
            self.mouse.scroll = Vec2::ZERO;
            self.mouse.wheel_to_program = remote;
        }
        self.mouse.scroll += rows;
        for axis in 0..2 {
            let scroll = self.mouse.scroll[axis];
            let steps = scroll.trunc() as i32;
            self.mouse.scroll[axis] -= steps as f32;
            let steps = steps.clamp(-100, 100);
            if steps == 0 {
                continue;
            }
            if remote {
                let button = match (axis, steps > 0) {
                    (0, true) => Button::WheelLeft,
                    (0, false) => Button::WheelRight,
                    (_, true) => Button::WheelUp,
                    (_, false) => Button::WheelDown,
                };
                self.send(at.intent(
                    button,
                    Kind::Press,
                    modifiers(mods, false),
                    steps.unsigned_abs() as u8,
                ));
            } else if axis == 1 && self.send(Intent::Scroll(steps)) {
                self.selection = None;
                self.selection_reply = None;
                self.mouse.local_press = None;
            }
        }
    }

    fn copy_mouse_selection(&mut self, revision: u64, settings: &AppearanceSettings) {
        if settings.copy_selection_on_select {
            self.copy_selection(revision);
        }
    }
}

fn link_modifier(mods: Modifiers) -> bool {
    !mods.shift
        && !mods.alt
        && if cfg!(target_os = "macos") {
            mods.mac_cmd
        } else {
            mods.ctrl
        }
}

fn button(button: PointerButton) -> Button {
    match button {
        PointerButton::Primary => Button::Left,
        PointerButton::Secondary => Button::Right,
        PointerButton::Middle => Button::Middle,
        PointerButton::Extra1 => Button::Auxiliary8,
        PointerButton::Extra2 => Button::Auxiliary9,
    }
}

fn modifiers(mods: Modifiers, consume_alt: bool) -> TerminalMouseModifiers {
    TerminalMouseModifiers {
        shift: mods.shift,
        alt: mods.alt && !consume_alt,
        control: mods.ctrl,
    }
}

#[cfg(test)]
mod tests;
