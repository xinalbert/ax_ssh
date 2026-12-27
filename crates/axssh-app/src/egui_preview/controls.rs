use axssh_config::config::ThemePalette;
use eframe::egui::{self, Color32, Stroke};

use super::color;

pub(super) fn apply_theme(style: &mut egui::Style, palette: &ThemePalette) {
    let panel = color(&palette.panel);
    let surface = color(&palette.panel_alt);
    let border = color(&palette.border);
    let text = color(&palette.text);
    let muted = color(&palette.muted);
    let accent = color(&palette.accent);
    let control_border = surface.lerp_to_gamma(border, 0.55);
    let visuals = &mut style.visuals;

    visuals.weak_text_color = Some(muted);
    visuals.panel_fill = panel;
    visuals.window_fill = surface;
    visuals.window_stroke = Stroke::new(1.0, border);
    visuals.window_corner_radius = 10.into();
    visuals.extreme_bg_color = color(&palette.background);
    visuals.faint_bg_color = surface;
    visuals.selection.bg_fill = surface.lerp_to_gamma(accent, 0.18);
    visuals.selection.stroke = Stroke::new(1.0, accent);

    for (widget, fill, stroke, foreground) in [
        (
            &mut visuals.widgets.noninteractive,
            surface,
            Stroke::new(1.0, control_border),
            muted,
        ),
        (
            &mut visuals.widgets.inactive,
            surface,
            Stroke::new(1.0, control_border),
            text,
        ),
        (
            &mut visuals.widgets.hovered,
            surface.lerp_to_gamma(accent, 0.12),
            Stroke::new(1.0, border),
            text,
        ),
        (
            &mut visuals.widgets.active,
            surface.lerp_to_gamma(accent, 0.20),
            Stroke::new(2.0, accent),
            text,
        ),
        (
            &mut visuals.widgets.open,
            surface.lerp_to_gamma(accent, 0.18),
            Stroke::new(1.0, accent),
            text,
        ),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = stroke;
        widget.corner_radius = 5.into();
        widget.fg_stroke.color = foreground;
        widget.expansion = 0.0;
    }
    // Plain labels and disabled controls share egui's noninteractive foreground.
    visuals.override_text_color = Some(text);
    style.spacing.button_padding = egui::vec2(6.0, 3.0);
    style.spacing.interact_size.y = 22.0;
}

pub(super) fn tab_page<R>(
    ui: &mut egui::Ui,
    id: &'static str,
    max_width: f32,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let gutter = if ui.available_width() < 480.0 { 12 } else { 24 };
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(gutter, 24))
                .show(ui, |ui| {
                    let width = ui.available_width().clamp(1.0, max_width);
                    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(width);
                                body(ui)
                            },
                        )
                        .inner
                    })
                    .inner
                })
                .inner
        })
        .inner
}

pub(super) fn section_frame(ui: &egui::Ui) -> egui::Frame {
    let visuals = ui.visuals();
    egui::Frame::new()
        .fill(
            visuals
                .extreme_bg_color
                .lerp_to_gamma(visuals.panel_fill, 0.7),
        )
        .stroke(visuals.widgets.noninteractive.bg_stroke)
        .corner_radius(10.0)
        .inner_margin(16)
}

pub(super) fn primary_button(ui: &mut egui::Ui, enabled: bool, label: &str) -> egui::Response {
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        let accent = visuals.selection.stroke.color;
        let surface = visuals.widgets.inactive.weak_bg_fill;
        for (widget, tint) in [
            (&mut visuals.widgets.inactive, 0.18),
            (&mut visuals.widgets.hovered, 0.26),
            (&mut visuals.widgets.active, 0.32),
        ] {
            widget.weak_bg_fill = surface.lerp_to_gamma(accent, tint);
            widget.bg_stroke.color = accent;
        }
        ui.add_enabled(enabled, egui::Button::new(label))
    })
    .inner
}

pub(super) fn text_input(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).align(egui::Align2::LEFT_CENTER)
}

pub(super) fn dialog<T>(
    ctx: &egui::Context,
    id: egui::Id,
    title: impl Into<egui::RichText>,
    backdrop: Color32,
    body: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    const MARGIN: i8 = 16;
    let frame = egui::Frame::window(&ctx.style_of(ctx.theme())).inner_margin(MARGIN);
    let width = (ctx.content_rect().width() - 4.0 * f32::from(MARGIN)).clamp(1.0, 420.0);
    egui::Modal::new(id)
        .backdrop_color(backdrop)
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            ui.heading(title);
            body(ui)
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DialogAction {
    Confirm,
    Cancel,
}

pub(super) fn dialog_actions(
    ui: &mut egui::Ui,
    confirm_label: &str,
    confirm_enabled: bool,
) -> Option<DialogAction> {
    let locale = super::i18n::Localizer::current(ui.ctx());
    dialog_actions_with_cancel(
        ui,
        confirm_label,
        confirm_enabled,
        &locale.text("settings-cancel"),
    )
}

pub(super) fn dialog_actions_with_cancel(
    ui: &mut egui::Ui,
    confirm_label: &str,
    confirm_enabled: bool,
    cancel_label: &str,
) -> Option<DialogAction> {
    dialog_footer(ui, |ui| {
        let confirm = primary_button(ui, confirm_enabled, confirm_label);
        let cancel = ui.button(cancel_label);
        if confirm.clicked() {
            Some(DialogAction::Confirm)
        } else if cancel.clicked() {
            Some(DialogAction::Cancel)
        } else {
            None
        }
    })
}

pub(super) fn dialog_footer<T>(ui: &mut egui::Ui, buttons: impl FnOnce(&mut egui::Ui) -> T) -> T {
    const BUTTON_HEIGHT: f32 = 30.0;
    ui.separator();
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), BUTTON_HEIGHT),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().interact_size.y = BUTTON_HEIGHT;
            ui.spacing_mut().button_padding.x = 12.0;
            buttons(ui)
        },
    )
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_line_input_keeps_text_and_caret_centered_when_clicked() {
        let ctx = egui::Context::default();
        crate::egui_preview::configure_style(&ctx, &Default::default());
        let mut text = String::from("连接 /srv");
        let mut frame = |events| {
            let mut geometry = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let output = text_input(&mut text)
                        .min_size(egui::vec2(240.0, 32.0))
                        .show(ui);
                    geometry = Some((
                        output.response.rect,
                        output.galley_pos.y + output.galley.size().y / 2.0,
                        output.response.has_focus(),
                    ));
                },
            );
            output.textures_delta.clear();
            (geometry.unwrap(), output.platform_output.ime)
        };

        let ((rect, idle_center, focused), _) = frame(vec![]);
        assert!(!focused);
        assert!((idle_center - rect.center().y).abs() <= 1.0);
        let click = |pressed| egui::Event::PointerButton {
            pos: rect.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(rect.center()), click(true)]);
        frame(vec![click(false)]);
        let ((focused_rect, editing_center, focused), ime) = frame(vec![]);
        assert!(focused);
        assert_eq!(focused_rect, rect);
        assert!((editing_center - idle_center).abs() <= 1.0);
        assert!((ime.unwrap().cursor_rect.center().y - editing_center).abs() <= 1.0);
    }

    #[test]
    fn dialog_footer_height_follows_its_buttons_in_a_tall_viewport() {
        let ctx = egui::Context::default();
        let mut previous_height: Option<f32> = None;
        for height in [360.0, 1360.0] {
            let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, height));
            let id = egui::Id::unique("saved-session-test");
            let backdrop = Color32::from_black_alpha(100);
            let input = || egui::RawInput {
                screen_rect: Some(viewport),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input(), |ui| {
                dialog(ui.ctx(), id, "Previous dialog", backdrop, |ui| {
                    ui.add_space(height - 100.0);
                });
            });
            output.textures_delta.clear();
            // The modal should shrink immediately and stay compact on subsequent frames.
            for _ in 0..3 {
                let mut output = ctx.run_ui(input(), |ui| {
                    let modal = dialog(ui.ctx(), id, "Delete Server", backdrop, |ui| {
                        let body = ui.label("Delete the saved server?").rect;
                        let button =
                            dialog_footer(ui, |ui| primary_button(ui, true, "Delete")).rect;
                        (body, button)
                    });
                    let (body, button) = modal.inner;
                    assert!(button.top() - body.bottom() < 40.0, "{body:?} {button:?}");
                    let modal_height = modal.response.rect.height();
                    assert!(modal_height < 160.0, "modal height: {modal_height}");
                    if let Some(previous) = previous_height {
                        assert!((modal_height - previous).abs() <= 1.0);
                    }
                    previous_height = Some(modal_height);
                });
                output.textures_delta.clear();
            }
        }
    }

    #[test]
    fn dialog_keeps_actions_inside_a_small_viewport_and_dismisses_on_escape() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        crate::egui_preview::configure_style(&ctx, &Default::default());
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(520.0, 360.0));
        let frame = |events| {
            let mut action = None;
            let mut dismissed = false;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = dialog(
                        ui.ctx(),
                        egui::Id::unique("dialog-test"),
                        "SSH connection",
                        Color32::from_black_alpha(100),
                        |ui| dialog_actions(ui, "Trust once and connect", true),
                    );
                    action = response.inner;
                    dismissed = response.should_close();
                },
            );
            output.textures_delta.clear();
            (action, dismissed, output.platform_output.accesskit_update)
        };
        frame(Vec::new());
        let (action, dismissed, tree) = frame(Vec::new());
        assert_eq!(action, None);
        assert!(!dismissed);
        let tree = tree.unwrap();
        let bounds = |label| {
            tree.nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .and_then(|(_, node)| node.bounds())
                .unwrap()
        };
        let cancel = bounds("Cancel");
        let confirm = bounds("Trust once and connect");
        assert!(cancel.x1 <= confirm.x0);
        assert!((cancel.y0 - confirm.y0).abs() <= 1.0);
        assert!(confirm.x1 < f64::from(viewport.right()));
        assert!(cancel.x0 > f64::from(viewport.left()));

        let (action, dismissed, _) = frame(vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(action, None);
        assert!(dismissed);
    }
}
