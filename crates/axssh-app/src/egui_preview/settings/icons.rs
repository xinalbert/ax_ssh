use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke, vec2};

use super::Page;

pub(in crate::egui_preview) fn paint_gear(painter: &Painter, center: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.25, ink);
    let outline = (0..32)
        .map(|point| {
            let angle = point as f32 * std::f32::consts::TAU / 32.0;
            center + vec2(angle.cos(), angle.sin()) * if point % 4 < 2 { 7.0 } else { 5.4 }
        })
        .collect::<Vec<_>>();
    painter.add(egui::Shape::closed_line(outline, stroke));
    painter.circle_stroke(center, 2.4, stroke);
}

pub(super) fn paint(painter: &Painter, center: Pos2, page: Page, ink: Color32) {
    let stroke = Stroke::new(1.6, ink);
    let rect = Rect::from_center_size(center, vec2(14.0, 12.0));
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([center + vec2(a.0, a.1), center + vec2(b.0, b.1)], stroke);
    };
    let box_outline = |radius| {
        painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    };
    match page {
        Page::General => {
            for (y, x) in [(-5.0, -2.5), (0.0, 4.0), (5.0, 0.5)] {
                line((-7.0, y), (7.0, y));
                painter.circle_filled(center + vec2(x, y), 2.2, ink);
            }
        }
        Page::Appearance => {
            painter.circle_stroke(center, 3.8, stroke);
            for index in 0..8 {
                let angle = index as f32 * std::f32::consts::TAU / 8.0;
                let offset = vec2(angle.cos(), angle.sin());
                painter.line_segment([center + 5.8 * offset, center + 7.8 * offset], stroke);
            }
        }
        Page::Terminal => {
            box_outline(3);
            line((-4.0, -2.5), (-1.5, 0.0));
            line((-1.5, 0.0), (-4.0, 2.5));
            line((0.5, 2.5), (4.0, 2.5));
        }
        Page::X11 => {
            box_outline(3);
            line((-4.0, -3.0), (4.0, 3.0));
            line((-4.0, 3.0), (4.0, -3.0));
            line((-3.0, 7.0), (3.0, 7.0));
        }
        Page::Sftp => {
            let points = [
                (-7.0, -5.0),
                (-2.0, -5.0),
                (0.0, -2.5),
                (7.0, -2.5),
                (7.0, 5.0),
                (-7.0, 5.0),
            ]
            .map(|(x, y)| center + vec2(x, y));
            painter.add(egui::Shape::closed_line(points.to_vec(), stroke));
        }
        Page::Workspace => {
            box_outline(3);
            line((-1.0, -5.0), (-1.0, 5.0));
        }
        Page::Shortcuts => {
            box_outline(3);
            for x in [-4.0, 0.0, 4.0] {
                painter.circle_filled(center + vec2(x, -2.0), 0.9, ink);
            }
            line((-2.5, 2.0), (2.5, 2.0));
        }
        Page::About => {
            painter.circle_stroke(center, 7.0, stroke);
            painter.circle_filled(center - vec2(0.0, 3.0), 1.0, ink);
            line((0.0, -0.2), (0.0, 3.5));
        }
    }
}
