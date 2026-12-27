//! Window chrome for the Linux and Windows egui preview.

use axssh_config::config::ThemePalette;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, PointerButton, Rect, Role, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, ViewportCommand, WidgetInfo, pos2, vec2, viewport::ResizeDirection,
};

use super::{color, i18n::Localizer, menu::MENU_HEIGHT};

pub(super) const CONTROL_WIDTH: f32 = 42.0;
const RESIZE_BORDER: f32 = 5.0;

pub(super) fn show<T>(
    ui: &mut Ui,
    palette: &ThemePalette,
    menu_width: f32,
    menu: impl FnOnce(&mut Ui) -> T,
) -> T {
    let bar = ui.allocate_space(vec2(ui.available_width(), MENU_HEIGHT)).1;
    let chrome = Chrome::new(ui, bar);
    let controls_left = chrome.content().right();
    let menu_left = bar.left() + 8.0;
    let menu_right = (menu_left + menu_width)
        .min(controls_left - 24.0)
        .max(menu_left);
    let menu_rect = bar
        .with_min_x(menu_left)
        .with_max_x(menu_right)
        .shrink2(vec2(0.0, 4.0));
    let result = ui
        .scope_builder(UiBuilder::new().max_rect(menu_rect), menu)
        .inner;

    let caption = bar.with_min_x(menu_right).with_max_x(controls_left);
    if caption.width() >= 80.0 {
        ui.painter().text(
            caption.center(),
            Align2::CENTER_CENTER,
            "AxSSH",
            FontId::proportional(13.0),
            color(&palette.muted),
        );
    }
    chrome.show(ui, palette, caption);
    result
}

pub(super) struct Chrome {
    content: Rect,
    control_width: f32,
    maximized: bool,
    fullscreen: bool,
}

impl Chrome {
    pub(super) fn new(ui: &Ui, bar: Rect) -> Self {
        let (maximized, fullscreen) = ui.input(|input| {
            let viewport = input.viewport();
            (
                viewport.maximized == Some(true),
                viewport.fullscreen == Some(true),
            )
        });
        let control_width = CONTROL_WIDTH.min(bar.width() / 6.0);
        let controls_left = if fullscreen {
            bar.right()
        } else {
            bar.right() - 3.0 * control_width
        };
        Self {
            content: bar.with_max_x(controls_left),
            control_width,
            maximized,
            fullscreen,
        }
    }

    pub(super) fn content(&self) -> Rect {
        self.content
    }

    pub(super) fn show(&self, ui: &Ui, palette: &ThemePalette, caption: Rect) {
        if self.fullscreen {
            return;
        }
        let grip = ui.interact(
            caption,
            ui.scope_id().with("caption"),
            Sense::click_and_drag() - Sense::FOCUSABLE,
        );
        if grip.double_clicked_by(PointerButton::Primary) {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(!self.maximized));
        } else if grip.drag_started_by(PointerButton::Primary) {
            // The window manager takes ownership and can consume the release.
            ui.ctx().stop_dragging();
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let locale = Localizer::current(ui.ctx());
        for (index, control) in [
            Control::Minimize,
            if self.maximized {
                Control::Restore
            } else {
                Control::Maximize
            },
            Control::Close,
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::from_min_size(
                pos2(
                    self.content.right() + index as f32 * self.control_width,
                    self.content.top(),
                ),
                vec2(self.control_width, self.content.height()),
            );
            let label = locale.text(control.message());
            let response = ui.interact(
                rect,
                ui.scope_id().with(("window_control", index)),
                Sense::click(),
            );
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label.as_ref()));
            let highlighted = response.hovered() || response.has_focus();
            if highlighted {
                let fill = if control == Control::Close {
                    &palette.danger
                } else {
                    &palette.panel_alt
                };
                ui.painter().rect_filled(rect, 0, color(fill));
            }
            if response.has_focus() {
                ui.painter().rect_stroke(
                    rect.shrink(2.0),
                    3,
                    Stroke::new(1.0, color(&palette.accent)),
                    StrokeKind::Inside,
                );
            }
            let ink = if highlighted && control == Control::Close {
                Color32::WHITE
            } else {
                color(&palette.text)
            };
            control.paint(ui, rect.center(), ink);
            if response.on_hover_text(label).clicked() {
                ui.ctx().send_viewport_cmd(control.command());
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Control {
    fn message(self) -> &'static str {
        match self {
            Self::Minimize => "shortcut-minimize",
            Self::Maximize => "window-maximize",
            Self::Restore => "window-restore",
            Self::Close => "window-close",
        }
    }

    fn command(self) -> ViewportCommand {
        match self {
            Self::Minimize => ViewportCommand::Minimized(true),
            Self::Maximize => ViewportCommand::Maximized(true),
            Self::Restore => ViewportCommand::Maximized(false),
            Self::Close => ViewportCommand::Close,
        }
    }

    fn paint(self, ui: &Ui, center: egui::Pos2, ink: Color32) {
        let painter = ui.painter();
        let stroke = Stroke::new(1.2, ink);
        let square = Rect::from_center_size(center, vec2(11.0, 11.0));
        match self {
            Self::Minimize => {
                painter.hline(square.x_range(), center.y, stroke);
            }
            Self::Maximize => {
                painter.rect_stroke(square, 0, stroke, StrokeKind::Inside);
            }
            Self::Restore => {
                let front = Rect::from_center_size(center + vec2(-1.5, 1.5), vec2(9.0, 9.0));
                let back = front.translate(vec2(3.0, -3.0));
                painter.rect_stroke(front, 0, stroke, StrokeKind::Inside);
                painter.add(egui::Shape::line(
                    vec![
                        pos2(back.left(), front.top()),
                        back.left_top(),
                        back.right_top(),
                        back.right_bottom(),
                        pos2(front.right(), back.bottom()),
                    ],
                    stroke,
                ));
            }
            Self::Close => {
                painter.line_segment([square.left_top(), square.right_bottom()], stroke);
                painter.line_segment([square.left_bottom(), square.right_top()], stroke);
            }
        }
    }
}

pub(super) fn with_resize_border(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let can_resize = ui.input(|input| {
        let viewport = input.viewport();
        viewport.maximized != Some(true) && viewport.fullscreen != Some(true)
    });
    if !can_resize {
        content(ui);
        return;
    }

    let bounds = ui.available_rect_before_wrap();
    let frame = egui::Frame::new().fill(ui.visuals().panel_fill);
    // Reserve the grips in the root layout so the workspace keeps its widget IDs.
    for panel in [
        egui::Panel::top("window_border_top"),
        egui::Panel::bottom("window_border_bottom"),
        egui::Panel::left("window_border_left"),
        egui::Panel::right("window_border_right"),
    ] {
        panel
            .resizable(false)
            .show_separator_line(false)
            .exact_size(RESIZE_BORDER)
            .frame(frame)
            .show(ui, |_| ());
    }
    let inner = ui.available_rect_before_wrap();
    content(ui);

    use CursorIcon::{
        ResizeEast, ResizeNorth, ResizeNorthEast, ResizeNorthWest, ResizeSouth, ResizeSouthEast,
        ResizeSouthWest, ResizeWest,
    };
    use ResizeDirection::{East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West};
    let x = [bounds.left(), inner.left(), inner.right(), bounds.right()];
    let y = [bounds.top(), inner.top(), inner.bottom(), bounds.bottom()];
    for (col, row, direction, cursor) in [
        (0, 0, NorthWest, ResizeNorthWest),
        (1, 0, North, ResizeNorth),
        (2, 0, NorthEast, ResizeNorthEast),
        (0, 1, West, ResizeWest),
        (2, 1, East, ResizeEast),
        (0, 2, SouthWest, ResizeSouthWest),
        (1, 2, South, ResizeSouth),
        (2, 2, SouthEast, ResizeSouthEast),
    ] {
        let rect = Rect::from_min_max(pos2(x[col], y[row]), pos2(x[col + 1], y[row + 1]));
        let edge = ui
            .interact(
                rect,
                ui.scope_id().with(("resize", col, row)),
                Sense::drag() - Sense::FOCUSABLE,
            )
            .on_hover_cursor(cursor);
        if edge.drag_started_by(PointerButton::Primary) && ui.input(|input| input.focused) {
            ui.ctx().stop_dragging();
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 520.0;

    fn frame(
        ctx: &egui::Context,
        maximized: bool,
        events: Vec<egui::Event>,
    ) -> Vec<ViewportCommand> {
        let palette = axssh_config::config::AppSettings::default()
            .appearance
            .theme
            .light_palette();
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(WIDTH, 360.0))),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&input.viewport_id)
            .unwrap()
            .maximized = Some(maximized);
        let mut output = ctx.run_ui(input, |ui| {
            with_resize_border(ui, |ui| {
                show(ui, &palette, 260.0, |ui| {
                    ui.label("File");
                })
            });
        });
        output.textures_delta.clear();
        output
            .viewport_output
            .remove(&egui::ViewportId::ROOT)
            .unwrap()
            .commands
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn window_controls_use_the_menu_row_and_send_window_commands() {
        for (maximized, index, expected) in [
            (false, 0_u8, ViewportCommand::Minimized(true)),
            (false, 1, ViewportCommand::Maximized(true)),
            (true, 1, ViewportCommand::Maximized(false)),
            (false, 2, ViewportCommand::Close),
        ] {
            let ctx = egui::Context::default();
            frame(&ctx, maximized, vec![]);
            let inset = if maximized { 0.0 } else { RESIZE_BORDER };
            let pos = pos2(
                WIDTH - inset - (2.5 - f32::from(index)) * CONTROL_WIDTH,
                inset + 17.0,
            );
            assert!(
                frame(
                    &ctx,
                    maximized,
                    vec![egui::Event::PointerMoved(pos), pointer(pos, true)]
                )
                .is_empty()
            );
            assert_eq!(
                frame(&ctx, maximized, vec![pointer(pos, false)]),
                [expected]
            );
        }
    }

    #[test]
    fn resize_corner_does_not_take_input_from_maximized_windows() {
        let pos = pos2(2.0, 2.0);
        for maximized in [false, true] {
            let ctx = egui::Context::default();
            frame(&ctx, maximized, vec![]);
            let commands = frame(
                &ctx,
                maximized,
                vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
            );
            assert_eq!(
                commands.contains(&ViewportCommand::BeginResize(ResizeDirection::NorthWest)),
                !maximized,
            );
        }
    }

    #[test]
    fn caption_double_click_toggles_maximize() {
        let ctx = egui::Context::default();
        let pos = pos2(320.0, 22.0);
        frame(&ctx, false, vec![]);
        frame(
            &ctx,
            false,
            vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
        );
        assert!(frame(&ctx, false, vec![pointer(pos, false)]).is_empty());
        frame(&ctx, false, vec![pointer(pos, true)]);
        assert_eq!(
            frame(&ctx, false, vec![pointer(pos, false)]),
            [ViewportCommand::Maximized(true)]
        );
    }

    #[test]
    fn maximizing_keeps_workspace_widget_ids() {
        let ctx = egui::Context::default();
        let mut ids = Vec::new();
        for maximized in [false, true, false] {
            let mut input = egui::RawInput::default();
            input
                .viewports
                .get_mut(&input.viewport_id)
                .unwrap()
                .maximized = Some(maximized);
            let mut output = ctx.run_ui(input, |ui| {
                let root_id = ui.make_persistent_id("workspace-editor");
                with_resize_border(ui, |ui| {
                    let workspace_id = ui.make_persistent_id("workspace-editor");
                    assert_eq!(workspace_id, root_id);
                    ids.push(workspace_id);
                });
            });
            output.textures_delta.clear();
        }
        assert_eq!(ids, vec![ids[0]; 3]);
    }
}
