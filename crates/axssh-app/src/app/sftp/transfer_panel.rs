use crate::app::i18n::Localizer;
use axssh_config::config::ThemePalette;
use axssh_transport::sftp::SftpTransferAction;
use eframe::egui::{self, Rect, pos2, vec2};

use super::{
    color,
    transfers::{Outcome, Row, View},
    widgets::{band, bottom_rule, button, bytes, cell, empty, region, right_part},
    worker::{Frame, Intent},
};

const ROW: f32 = 30.0;
const TOOLBAR: f32 = 36.0;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    Active,
    Failed,
    Success,
}

impl Filter {
    fn matches(self, outcome: &Outcome) -> bool {
        matches!(
            (self, outcome),
            (Self::Failed, Outcome::Failed(_)) | (Self::Success, Outcome::Success)
        )
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    frame: &Frame,
    filter: &mut Filter,
    palette: &ThemePalette,
) -> Option<Intent> {
    let locale = Localizer::current(ui.ctx());
    let bounds = ui.max_rect();
    ui.painter().rect_filled(bounds, 0, color(&palette.panel));
    let toolbar = band(bounds, bounds.top(), TOOLBAR);
    let active_count = frame.batch.as_ref().map_or(0, View::row_count);
    let history = frame.history.rows();
    let failed = history
        .iter()
        .filter(|row| matches!(row.result, Outcome::Failed(_)))
        .count();

    let mut toolbar_ui = region(ui, toolbar, "transfer-toolbar");
    let intent = show_toolbar(
        &mut toolbar_ui,
        filter,
        [active_count, failed, history.len() - failed],
        frame,
        palette,
    );

    let mut top = toolbar.bottom();
    if *filter == Filter::Active
        && let Some(message) = &frame.transfer_message
    {
        let status = band(bounds, top, 22.0).shrink2(vec2(8.0, 0.0));
        cell(
            ui,
            status,
            message,
            12.0,
            color(&palette.muted),
            false,
            false,
        );
        ui.interact(
            status,
            ui.scope_id().with("transfer-message"),
            egui::Sense::hover(),
        )
        .on_hover_text(message);
        top += 22.0;
    }
    let header = band(bounds, top, 28.0);
    let columns = Columns::new(bounds.width());
    ui.painter()
        .rect_filled(header, 0, color(&palette.background));
    columns.paint(
        ui,
        header,
        [
            "file-name",
            "transfer-status",
            "file-size",
            "transfer-speed",
            "transfer-eta",
        ]
        .map(|key| locale.text(key))
        .each_ref()
        .map(|label| label.as_ref()),
        palette,
        RowStyle::Header,
    );
    bottom_rule(ui, header, color(&palette.border));

    top = header.bottom();
    let list = Rect::from_min_max(
        pos2(bounds.left(), top.min(bounds.bottom())),
        bounds.right_bottom(),
    );
    let mut list_ui = region(ui, list, ("transfer-list", *filter as u8));
    let entries: Vec<_> = history
        .iter()
        .filter(|row| filter.matches(&row.result))
        .collect();
    let count = if *filter == Filter::Active {
        active_count
    } else {
        entries.len()
    };

    if count == 0 {
        let text = match *filter {
            Filter::Active if frame.batch.as_ref().is_some_and(|batch| batch.discovering) => {
                "transfer-scanning"
            }
            Filter::Active => "transfer-no-active",
            Filter::Failed => "transfer-no-failed",
            Filter::Success => "transfer-no-success",
        };
        empty(ui, list, &locale.text(text), color(&palette.muted));
    } else {
        egui::ScrollArea::vertical()
            // The transfer splitter can leave less than egui's 64-point minimum for rows.
            .min_scrolled_height(0.0)
            .auto_shrink([false; 2])
            .show_rows(&mut list_ui, ROW, count, |ui, rows| {
                for index in rows {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(bounds.width(), ROW), egui::Sense::hover());
                    if *filter == Filter::Active {
                        let Some(batch) = frame.batch.as_ref() else {
                            continue;
                        };
                        let Some(row) = batch.row_at(index) else {
                            continue;
                        };
                        let waiting = index >= batch.rows.len();
                        let status = if waiting && !batch.paused {
                            locale.text("transfer-queued")
                        } else {
                            active_status(&locale, row, batch.paused, batch.cancelling)
                        };
                        let (speed, eta) = rate(row, batch.paused || batch.cancelling);
                        let size = if row.directory {
                            "–".into()
                        } else {
                            bytes(row.total)
                        };
                        columns.paint(
                            ui,
                            rect,
                            [&row.name, &status, &size, &speed, &eta],
                            palette,
                            RowStyle::Active,
                        );
                        response.on_hover_text(format!("{}\n{status}", row.target));
                    } else {
                        let row = entries[index];
                        let (status, style) = match &row.result {
                            Outcome::Success => ("transfer-completed", RowStyle::Success),
                            Outcome::Failed(_) => ("transfer-failed", RowStyle::Failed),
                        };
                        let detail = match &row.result {
                            Outcome::Success => row.target.clone(),
                            Outcome::Failed(error) => format!("{}\n{error}", row.target),
                        };
                        columns.paint(
                            ui,
                            rect,
                            [&row.name, &locale.text(status), &bytes(row.total), "–", "–"],
                            palette,
                            style,
                        );
                        response.on_hover_text(detail);
                    }
                    bottom_rule(
                        ui,
                        rect,
                        color(&palette.panel).lerp_to_gamma(color(&palette.border), 0.30),
                    );
                }
            });
    }
    intent
}

fn show_toolbar(
    ui: &mut egui::Ui,
    filter: &mut Filter,
    counts: [usize; 3],
    frame: &Frame,
    palette: &ThemePalette,
) -> Option<Intent> {
    let locale = Localizer::current(ui.ctx());
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0, color(&palette.panel_alt));
    bottom_rule(ui, rect, color(&palette.border));
    let controls = rect.shrink2(vec2(8.0, 3.0));
    let gap = 3.0;
    let [active, failed, success] = counts;
    let filters = [
        (Filter::Active, "transfer-count-active", active),
        (Filter::Failed, "transfer-count-failed", failed),
        (Filter::Success, "transfer-count-success", success),
    ]
    .map(|(choice, key, count)| (choice, locale.with(key, [("count", count.into())])));
    let batch_label = locale.text("transfer-all");
    let actions = ACTIONS.map(|(key, action)| (locale.text(key), action));

    let style = ui
        .widget_style::<egui::widget_style::ButtonStyle>(ui.next_auto_id(), &Default::default())
        .atom_layout;
    let padding = if ui.visuals().button_frame {
        style.frame.total_margin().sum().x
    } else {
        0.0
    };
    let measure = |label: &str| {
        let text = ui.painter().layout_no_wrap(
            label.to_owned(),
            style.text_style.font_id.clone(),
            egui::Color32::PLACEHOLDER,
        );
        (text.size().x + padding).ceil()
    };
    let filter_widths = filters.each_ref().map(|(_, label)| measure(label));
    let batch_width = measure(&batch_label);
    let action_widths = actions.each_ref().map(|(label, _)| measure(label));
    let inline_width = action_widths.iter().map(|width| width + gap).sum::<f32>();
    let more = right_part(controls, measure("…").max(28.0));
    let available = (more.left() - controls.left() - gap * (filters.len() + 1) as f32).max(0.0);
    let compact_width = filter_widths.iter().sum::<f32>() + batch_width;
    let inline = compact_width + inline_width <= available;
    // Preserve complete filter labels before reserving space for inline shortcuts.
    let scale = (available / compact_width).min(1.0);
    let slot = |left, width| {
        Rect::from_min_size(pos2(left, controls.top()), vec2(width, controls.height()))
    };
    let mut intent = None;
    let mut left = controls.left();

    for ((choice, label), width) in filters.into_iter().zip(filter_widths) {
        let slot = slot(left, width * scale);
        if button(ui, slot, &label, true, *filter == choice)
            .on_hover_text(label)
            .clicked()
        {
            *filter = choice;
        }
        left = slot.right() + gap;
    }

    let batch_width = batch_width * scale;
    let inline_width = if inline { inline_width } else { 0.0 };
    let batch_menu = slot(more.left() - gap - inline_width - batch_width, batch_width);
    let menu = button(ui, batch_menu, &batch_label, true, false).on_hover_text(batch_label);
    egui::Popup::menu(&menu).show(|ui| {
        for (label, action) in &actions {
            let command = control(frame.batch.as_ref(), *action);
            if ui
                .add_enabled(command.is_some(), egui::Button::new(label.as_ref()))
                .clicked()
            {
                intent = command;
                ui.close();
            }
        }
    });
    if inline {
        let mut left = batch_menu.right() + gap;
        for ((label, action), width) in actions.into_iter().zip(action_widths) {
            let slot = slot(left, width);
            let command = control(frame.batch.as_ref(), action);
            if button(ui, slot, &label, command.is_some(), false).clicked() {
                intent = command;
            }
            left = slot.right() + gap;
        }
    }
    let menu =
        button(ui, more, "…", true, false).on_hover_text(locale.text("transfer-history-actions"));
    egui::Popup::menu(&menu).show(|ui| {
        if ui
            .add_enabled(
                !frame.history.rows().is_empty(),
                egui::Button::new(locale.text("transfer-clear-history")),
            )
            .clicked()
        {
            intent = Some(Intent::ClearHistory);
            ui.close();
        }
    });
    intent
}

const ACTIONS: [(&str, SftpTransferAction); 3] = [
    ("transfer-pause", SftpTransferAction::Pause),
    ("transfer-resume", SftpTransferAction::Resume),
    ("settings-cancel", SftpTransferAction::Cancel),
];

fn control(batch: Option<&View>, action: SftpTransferAction) -> Option<Intent> {
    let batch = batch?;
    let enabled = match action {
        SftpTransferAction::Pause => !batch.paused,
        SftpTransferAction::Resume => batch.paused,
        SftpTransferAction::Cancel => true,
    };
    (enabled && !batch.cancelling).then_some(Intent::Control(batch.id, action))
}

fn active_status<'a>(
    locale: &'a Localizer,
    row: &Row,
    paused: bool,
    cancelling: bool,
) -> std::borrow::Cow<'a, str> {
    let key = if cancelling {
        "transfer-cancelling"
    } else if row.conflict {
        "transfer-name-conflict"
    } else if paused {
        "transfer-paused"
    } else if row.directory {
        "transfer-download-folder"
    } else if !row.started {
        "transfer-queued"
    } else {
        return format!("{} / {}", bytes(row.progress), bytes(row.total)).into();
    };
    locale.text(key)
}

fn rate(row: &Row, stopped: bool) -> (String, String) {
    if stopped || row.conflict || row.directory || row.rate == 0 {
        return ("–".into(), "–".into());
    }
    let remaining = row.total.saturating_sub(row.progress).div_ceil(row.rate);
    let eta = if row.total == 0 {
        "–".into()
    } else if remaining < 60 {
        format!("{remaining}s")
    } else {
        format!("{}m {:02}s", remaining / 60, remaining % 60)
    };
    (format!("{}/s", bytes(row.rate)), eta)
}

#[derive(Clone, Copy)]
enum RowStyle {
    Header,
    Active,
    Failed,
    Success,
}

struct Columns([f32; 6]);

impl Columns {
    fn new(width: f32) -> Self {
        let offsets = if width >= 690.0 {
            let content = width - 180.0;
            [
                30.0,
                30.0 + content * 0.42,
                30.0 + content * 0.62,
                30.0 + content * 0.78,
                30.0 + content * 0.90,
                30.0 + content,
            ]
        } else {
            let content = (width - 24.0).max(0.0);
            [
                12.0,
                12.0 + content * 0.50,
                12.0 + content * 0.75,
                12.0 + content * 0.88,
                12.0 + content,
                12.0 + content,
            ]
        };
        Self(offsets)
    }

    fn paint(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        values: [&str; 5],
        palette: &ThemePalette,
        style: RowStyle,
    ) {
        let header = matches!(style, RowStyle::Header);
        for (index, (edges, text)) in self.0.windows(2).zip(values).enumerate() {
            let slot = Rect::from_min_max(
                pos2(rect.left() + edges[0], rect.top()),
                pos2(rect.left() + edges[1] - 4.0, rect.bottom()),
            );
            let ink = match (style, index) {
                (RowStyle::Header, _) => &palette.muted,
                (RowStyle::Failed, 1) => &palette.danger,
                (RowStyle::Success, 1) => &palette.success,
                (_, 0 | 1) => &palette.text,
                _ => &palette.muted,
            };
            cell(
                ui,
                slot,
                text,
                if index == 0 { 13.0 } else { 12.0 },
                color(ink),
                index > 1,
                header,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn transfer_toolbar_only_elides_labels_after_folding_batch_actions() {
        let ctx = egui::Context::default();
        crate::app::configure_style(&ctx, &Default::default());
        let palette = ThemePalette::default();
        let render = |width, counts| {
            let bounds = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, TOOLBAR));
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| {
                    let mut ui = region(ui, bounds, "toolbar-test");
                    show_toolbar(
                        &mut ui,
                        &mut Filter::Active,
                        counts,
                        &Frame::default(),
                        &palette,
                    );
                },
            );
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(text) => {
                        Some((text.galley.text().to_owned(), text.galley.elided))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };

        let wide = render(1100.0, [0, 0, 0]);
        assert!(wide.contains(&("Transferring (0)".into(), false)));
        assert!(wide.contains(&("Pause".into(), false)));

        let compact = render(530.0, [0, 0, 0]);
        for label in ["Transferring (0)", "Failed (0)", "Success (0)", "All tasks"] {
            assert!(compact.contains(&(label.into(), false)), "{compact:?}");
        }
        assert!(!compact.iter().any(|(label, _)| label == "Pause"));
        let narrow = render(270.0, [0, 0, 0]);
        assert!(narrow.contains(&("Transferring (0)".into(), true)));

        let locale = Arc::new(Localizer::new("pt-BR").unwrap());
        locale.install(&ctx);
        let label = locale.with("transfer-count-active", [("count", 12_345usize.into())]);
        let localized = render(1100.0, [12_345, 24, 76]);
        assert!(localized.contains(&(label.into_owned(), false)));
    }
}
