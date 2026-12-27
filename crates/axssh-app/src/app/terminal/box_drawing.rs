//! Grid-aligned box drawing and block elements. Coordinates here are device pixels.
use eframe::egui::{Mesh, Painter, Rect, Shape, Stroke, vec2};

use super::{Grid, to_color};
use crate::terminal_render::{RenderedTerminalRun, geometry};

pub(super) fn paint(painter: &Painter, grid: Grid, row: usize, run: &RenderedTerminalRun) -> bool {
    if run.text.is_ascii()
        || run.text.chars().count() != run.cells
        || !run.text.chars().all(|ch| ('─'..='▟').contains(&ch))
    {
        return false;
    }
    let scale = painter.ctx().pixels_per_point();
    let light = (grid.width * scale / 8.0).round().max(1.0);
    let color = to_color(run.foreground);
    let mut mesh = Mesh::default();
    for (offset, ch) in run.text.chars().enumerate() {
        let cell = pixel_cell(grid, row, run.column + offset, scale);
        draw(
            painter,
            &mut mesh,
            cell,
            ch,
            Stroke::new(light, color),
            scale,
        );
    }
    if !mesh.is_empty() {
        painter.add(Shape::mesh(mesh));
    }
    true
}

// Compute the same shared edge from either side, even at fractional DPI.
fn pixel_cell(grid: Grid, row: usize, col: usize, scale: f32) -> Rect {
    let point = |x: usize, y: usize| (grid.cell(y, x, 1).min * scale).round();
    Rect::from_min_max(point(col, row), point(col + 1, row + 1))
}

fn draw(painter: &Painter, mesh: &mut Mesh, cell: Rect, ch: char, stroke: Stroke, scale: f32) {
    let Stroke { width, color } = stroke;
    let fill = |mesh: &mut Mesh, rect: Rect, tint| {
        let rect = rect.intersect(cell);
        if rect.is_positive() {
            mesh.add_colored_rect(Rect::from_min_max(rect.min / scale, rect.max / scale), tint);
        }
    };
    let point = |x: i32, y: i32| cell.min + cell.size() * vec2(x as f32, y as f32) / 128.0;
    // Square ends overlap at junctions and stop exactly at the cell boundary.
    let mut segment = |a, b, weight| {
        let half = vec2(weight, weight) * 0.5;
        let rect = Rect::from_two_pos(a, b);
        fill(
            mesh,
            Rect::from_min_max((rect.min - half).round(), (rect.max + half).round()),
            color,
        );
    };
    if let Some(edges) = geometry::box_edges(ch) {
        for (index, end) in [
            cell.left_center(),
            cell.right_center(),
            cell.center_top(),
            cell.center_bottom(),
        ]
        .into_iter()
        .enumerate()
        {
            let weight = (edges >> (2 * index)) & 3;
            if weight != 0 {
                segment(cell.center(), end, width * f32::from(weight));
            }
        }
        return;
    }
    if geometry::double_box(ch, |points| {
        for pair in points.windows(2) {
            let [(x, y), (u, v)] = [pair[0], pair[1]];
            segment(point(x, y), point(u, v), width);
        }
    }) {
        return;
    }
    if let Some((base, count)) = match ch {
        '┄'..='┇' => Some(('┄', 3)),
        '┈'..='┋' => Some(('┈', 4)),
        '╌'..='╏' => Some(('╌', 2)),
        _ => None,
    } {
        let mode = ch as u32 - base as u32;
        let vertical = mode & 2 != 0;
        let weight = if mode & 1 == 0 { width } else { width * 2.0 };
        let (along, across) = if vertical {
            (cell.height(), cell.width())
        } else {
            (cell.width(), cell.height())
        };
        let offset = ((across - weight) * 0.5).round();
        let axes = |a, b| if vertical { vec2(b, a) } else { vec2(a, b) };
        for i in 0..count {
            let start = ((i as f32 + 0.2) * along / count as f32).round();
            let end = ((i as f32 + 0.8) * along / count as f32).round();
            let origin = cell.min + axes(start, offset);
            let size = axes((end - start).max(1.0), weight);
            fill(mesh, Rect::from_min_size(origin, size), color);
        }
        return;
    }
    if geometry::block_rects(ch, |x, y, w, h| {
        let corner = |x, y| point(x as i32, y as i32).round();
        fill(
            mesh,
            Rect::from_min_max(corner(x, y), corner(x + w, y + h)),
            color.gamma_multiply(geometry::block_opacity(ch)),
        );
    }) {
        return;
    }
    let clip = painter.with_clip_rect(Rect::from_min_max(cell.min / scale, cell.max / scale));
    let stroke = Stroke::new(width / scale, color);
    if matches!(ch, '╱'..='╳') {
        if ch != '╲' {
            clip.line_segment(
                [cell.left_bottom() / scale, cell.right_top() / scale],
                stroke,
            );
        }
        if ch != '╱' {
            clip.line_segment(
                [cell.left_top() / scale, cell.right_bottom() / scale],
                stroke,
            );
        }
        return;
    }
    let dx = if matches!(ch, '╭' | '╰') {
        1.0
    } else {
        -1.0
    };
    let dy = if matches!(ch, '╭' | '╮') {
        1.0
    } else {
        -1.0
    };
    let center = (cell.center() - vec2(width, width) * 0.5).round() + vec2(width, width) * 0.5;
    let radius = (cell.width().min(cell.height()) * 0.35).max(1.0);
    let mut points = vec![(center + vec2(dx * cell.width(), 0.0)) / scale];
    for i in 0..=8 {
        let (sin, cos) = (std::f32::consts::FRAC_PI_2 * i as f32 / 8.0).sin_cos();
        points.push((center + vec2(dx * (1.0 - sin), dy * (1.0 - cos)) * radius) / scale);
    }
    points.push((center + vec2(0.0, dy * cell.height())) / scale);
    clip.add(Shape::line(points, stroke));
}

#[cfg(test)]
mod tests {
    use super::*;
    use axssh_terminal::terminal::TerminalModel;
    use eframe::egui::{self, Color32, pos2};

    #[test]
    fn shell_samples_use_all_32_columns_including_mixed_junction_runs() {
        use super::super::{TerminalRenderer, render_settings};
        use axssh_config::config::AppearanceSettings;

        let settings = AppearanceSettings::default();
        let renderer = TerminalRenderer::new(render_settings(
            &settings,
            &settings.theme.dark_palette(),
            egui::Theme::Dark,
        ));
        let samples = include_str!("box_samples.txt");
        let mut terminal = TerminalModel::new(80, 36, 10);
        terminal.process(samples.replace('\n', "\r\n").as_bytes());
        let snapshot = terminal.snapshot();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let grid = Grid {
                origin: pos2(2.25, 3.75),
                bounds: ui.max_rect(),
                width: 9.6,
                height: 21.25,
            };
            for (row, text) in samples.lines().enumerate().filter(|(_, s)| !s.is_empty()) {
                assert_eq!(terminal.selection_text(row, 0, row, 79), text);
                let line = renderer.render_line(&snapshot.lines[row]);
                let mut drawn = [false; 32];
                for run in &line.runs {
                    if paint(ui.painter(), grid, row, run) {
                        drawn[run.column..run.column + run.cells].fill(true);
                    }
                }
                assert!(drawn[0] && drawn[31], "{text}");
                if text.chars().all(|ch| ('─'..='▟').contains(&ch)) {
                    assert!(drawn.iter().all(|&v| v), "{text}");
                }
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn grid_edges_meet_at_fractional_scales() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let grid = Grid {
                origin: pos2(2.25, 3.75),
                bounds: ui.max_rect(),
                width: 9.6,
                height: 21.25,
            };
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let bounds = |row, col, ch| {
                    let mut mesh = Mesh::default();
                    let cell = pixel_cell(grid, row, col, scale);
                    draw(
                        ui.painter(),
                        &mut mesh,
                        cell,
                        ch,
                        Stroke::new((grid.width * scale / 8.0).round(), Color32::WHITE),
                        scale,
                    );
                    assert!(!mesh.is_empty());
                    mesh.calc_bounds()
                };
                for (corner, vertical, horizontal) in [
                    ('┌', '│', '─'),
                    ('┏', '┃', '━'),
                    ('╔', '║', '═'),
                    ('█', '█', '█'),
                ] {
                    let first = bounds(0, 0, corner);
                    assert_eq!(first.bottom(), bounds(1, 0, vertical).top());
                    assert_eq!(first.right(), bounds(0, 1, horizontal).left());
                    assert_eq!(
                        bounds(1, 0, vertical).bottom(),
                        bounds(2, 0, vertical).top()
                    );
                }
                assert_eq!(bounds(0, 0, '▀').bottom(), bounds(0, 0, '▄').top());
                assert!(bounds(1, 0, '┃').width() > bounds(1, 0, '│').width());
            }
        });
        output.textures_delta.clear();
    }
}
