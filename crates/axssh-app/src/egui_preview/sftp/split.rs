use axssh_config::config::ThemePalette;
use eframe::egui::{self, Rect, Stroke, pos2, vec2};

use super::{color, widgets::band};

const GAP: f32 = 4.0;

pub(super) struct Split {
    remote_ratio: f32,
    browser_ratio: f32,
}

impl Default for Split {
    fn default() -> Self {
        Self {
            remote_ratio: 0.5,
            browser_ratio: 0.7,
        }
    }
}

pub(super) struct Regions {
    pub(super) remote: Rect,
    pub(super) local: Rect,
    pub(super) transfers: Rect,
}

impl Split {
    pub(super) fn layout(
        &mut self,
        ui: &mut egui::Ui,
        bounds: Rect,
        palette: &ThemePalette,
    ) -> Regions {
        let height = (bounds.height() - GAP).max(0.0);
        let width = (bounds.width() - GAP).max(0.0);
        let browser_range = (height * 0.60).min(220.0)..=height - (height * 0.40).min(120.0);
        let pane_min = (width * 0.5).min(240.0);
        let pane_range = pane_min..=width - pane_min;
        let browser_height =
            (height * self.browser_ratio).clamp(*browser_range.start(), *browser_range.end());
        let remote_width =
            (width * self.remote_ratio).clamp(*pane_range.start(), *pane_range.end());
        let horizontal = band(bounds, bounds.top() + browser_height, GAP);
        let vertical = Rect::from_min_size(
            pos2(bounds.left() + remote_width, bounds.top()),
            vec2(GAP, browser_height),
        );

        let y = handle(ui, horizontal, false, palette);
        let x = handle(ui, vertical, true, palette);
        let mut resized = false;
        if height > 0.0 {
            if let Some(delta) = adjustment(ui, &y, false) {
                resized = true;
                self.browser_ratio = (browser_height + delta)
                    .clamp(*browser_range.start(), *browser_range.end())
                    / height;
            } else if y.double_clicked() {
                resized = true;
                self.browser_ratio = 0.7;
            }
        }
        if width > 0.0 {
            if let Some(delta) = adjustment(ui, &x, true) {
                resized = true;
                self.remote_ratio =
                    (remote_width + delta).clamp(*pane_range.start(), *pane_range.end()) / width;
            } else if x.double_clicked() {
                resized = true;
                self.remote_ratio = 0.5;
            }
        }
        if resized {
            ui.ctx().request_repaint();
        }

        Regions {
            remote: Rect::from_min_size(bounds.min, vec2(remote_width, browser_height)),
            local: Rect::from_min_max(vertical.right_top(), pos2(bounds.right(), horizontal.top())),
            transfers: Rect::from_min_max(horizontal.left_bottom(), bounds.right_bottom()),
        }
    }
}

fn handle(ui: &egui::Ui, rect: Rect, columns: bool, palette: &ThemePalette) -> egui::Response {
    let (label, cursor) = if columns {
        ("sftp-resize-files", egui::CursorIcon::ResizeHorizontal)
    } else {
        ("sftp-resize-transfers", egui::CursorIcon::ResizeVertical)
    };
    let response = ui
        .interact(
            rect,
            ui.scope_id().with(label),
            egui::Sense::click_and_drag(),
        )
        .on_hover_and_drag_cursor(cursor);
    let locale = crate::egui_preview::i18n::Localizer::current(ui.ctx());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Splitter, true, locale.text(label)));
    let active = response.hovered() || response.dragged() || response.has_focus();
    let stroke = Stroke::new(
        if active { 2.0 } else { 1.0 },
        color(if active {
            &palette.accent
        } else {
            &palette.border
        }),
    );
    if columns {
        ui.painter().vline(rect.center().x, rect.y_range(), stroke);
    } else {
        ui.painter().hline(rect.x_range(), rect.center().y, stroke);
    }
    response
}

fn adjustment(ui: &egui::Ui, response: &egui::Response, columns: bool) -> Option<f32> {
    if response.dragged_by(egui::PointerButton::Primary) {
        let delta = response.drag_delta();
        return Some(if columns { delta.x } else { delta.y });
    }
    if response.has_focus() {
        let (negative, positive) = if columns {
            (egui::Key::ArrowLeft, egui::Key::ArrowRight)
        } else {
            (egui::Key::ArrowUp, egui::Key::ArrowDown)
        };
        return ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, negative) {
                Some(-16.0)
            } else if input.consume_key(egui::Modifiers::NONE, positive) {
                Some(16.0)
            } else {
                None
            }
        });
    }
    None
}
