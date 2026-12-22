use crate::egui_preview::i18n::Localizer;
use axssh_config::config::ThemePalette;
use axssh_transport::sftp::{SftpConflictChoice, SftpTransferAction};
use eframe::egui::{self, Rect, pos2, vec2};

use super::{
    color,
    transfers::{Outcome, Row, View},
    widgets::{band, bottom_rule, button, bytes, cell, empty, left_part, region, right_part},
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
    apply_to_batch: &mut bool,
    palette: &ThemePalette,
) -> Option<Intent> {
    let locale = Localizer::current(ui.ctx());
    let bounds = ui.max_rect();
    ui.painter().rect_filled(bounds, 0, color(&palette.panel));
    let toolbar = band(bounds, bounds.top(), TOOLBAR);
    let active_count = frame
        .batch
        .as_ref()
        .map_or(0, |batch| batch.rows.len() + batch.waiting);
    let history = frame.history.rows();
    let failed = history
        .iter()
        .filter(|row| matches!(row.result, Outcome::Failed(_)))
        .count();

    let mut toolbar_ui = region(ui, toolbar, "transfer-toolbar");
    let mut intent = show_toolbar(
        &mut toolbar_ui,
        filter,
        [active_count, failed, history.len() - failed],
        frame,
        palette,
    );

    let mut top = toolbar.bottom();
    if *filter == Filter::Active {
        if let Some(batch) = frame.batch.as_ref()
            && !batch.cancelling
            && let Some(row) = batch.rows.iter().find(|row| row.conflict)
        {
            let mut prompt = region(ui, band(bounds, top, 77.0), "transfer-conflict");
            intent = intent.or(conflict(&mut prompt, row, apply_to_batch, palette));
            top += 77.0;
        } else if let Some(message) = &frame.transfer_message {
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
                ui.id().with("transfer-message"),
                egui::Sense::hover(),
            )
            .on_hover_text(message);
            top += 22.0;
        }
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
    let active_rows = frame
        .batch
        .as_ref()
        .map_or(&[][..], |batch| batch.rows.as_ref());
    let count = if *filter == Filter::Active {
        active_rows.len()
    } else {
        entries.len()
    };

    if count == 0 {
        let text = match *filter {
            Filter::Active if frame.batch.as_ref().is_some_and(|batch| batch.discovering) => {
                "transfer-scanning"
            }
            Filter::Active if active_count > 0 => "transfer-waiting",
            Filter::Active => "transfer-no-active",
            Filter::Failed => "transfer-no-failed",
            Filter::Success => "transfer-no-success",
        };
        empty(ui, list, &locale.text(text), color(&palette.muted));
    } else {
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show_rows(&mut list_ui, ROW, count, |ui, rows| {
                for index in rows {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(bounds.width(), ROW), egui::Sense::hover());
                    if *filter == Filter::Active {
                        let row = &active_rows[index];
                        let batch = frame.batch.as_ref();
                        let paused = batch.is_some_and(|batch| batch.paused);
                        let cancelling = batch.is_some_and(|batch| batch.cancelling);
                        let status = active_status(&locale, row, paused, cancelling);
                        let (speed, eta) = rate(row, paused || cancelling);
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
    let wide = rect.width() >= 690.0;
    let more = right_part(controls, 28.0);
    let actions = right_part(
        Rect::from_min_max(controls.min, more.left_bottom()),
        if wide { 312.0 } else { 82.0 },
    );
    let filters = Rect::from_min_max(controls.min, actions.left_bottom());
    let mut intent = None;
    let mut left = filters.left();

    for (index, (choice, name)) in [
        (Filter::Active, "transfer-count-active"),
        (Filter::Failed, "transfer-count-failed"),
        (Filter::Success, "transfer-count-success"),
    ]
    .into_iter()
    .enumerate()
    {
        let label = locale.with(name, [("count", counts[index].into())]);
        let desired: f32 = if choice == Filter::Active {
            130.0
        } else {
            100.0
        };
        let width = desired.min(if choice == Filter::Active {
            filters.width() * 0.44
        } else {
            filters.width() * 0.28
        });
        let slot = Rect::from_min_size(pos2(left, filters.top()), vec2(width, controls.height()));
        if button(ui, slot, &label, true, *filter == choice)
            .on_hover_text(label)
            .clicked()
        {
            *filter = choice;
        }
        left = slot.right();
    }

    let (batch_menu, action_width) = (left_part(actions, 82.0), 76.0);
    let menu = button(ui, batch_menu, &locale.text("transfer-all"), true, false);
    egui::Popup::menu(&menu).show(|ui| {
        for (label, action) in ACTIONS {
            let command = control(frame.batch.as_ref(), action);
            if ui
                .add_enabled(command.is_some(), egui::Button::new(locale.text(label)))
                .clicked()
            {
                intent = command;
                ui.close();
            }
        }
    });
    if wide {
        for (index, (label, action)) in ACTIONS.into_iter().enumerate() {
            let slot = Rect::from_min_size(
                pos2(
                    batch_menu.right() + 2.0 + action_width * index as f32,
                    controls.top(),
                ),
                vec2(action_width - 3.0, controls.height()),
            );
            let command = control(frame.batch.as_ref(), action);
            if button(ui, slot, &locale.text(label), command.is_some(), false).clicked() {
                intent = command;
            }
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

fn conflict(
    ui: &mut egui::Ui,
    row: &Row,
    apply_to_batch: &mut bool,
    palette: &ThemePalette,
) -> Option<Intent> {
    let locale = Localizer::current(ui.ctx());
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0, color(&palette.panel_alt));
    let title = locale.with(
        "transfer-conflict-title",
        [("path", row.target.as_str().into())],
    );
    let label = band(rect, rect.top(), 24.0).shrink2(vec2(8.0, 0.0));
    cell(ui, label, &title, 12.0, color(&palette.text), false, false);
    ui.interact(label, ui.id().with(row.id), egui::Sense::hover())
        .on_hover_text(title);
    ui.place(
        band(rect, label.bottom(), 22.0).shrink2(vec2(8.0, 0.0)),
        egui::Checkbox::new(apply_to_batch, locale.text("transfer-apply-batch")),
    );
    let actions = band(rect, label.bottom() + 25.0, 24.0).shrink2(vec2(8.0, 0.0));
    let width = (actions.width() / 3.0).min(110.0);
    for (index, (name, choice)) in [
        ("transfer-skip", SftpConflictChoice::Skip),
        ("transfer-keep-both", SftpConflictChoice::KeepBoth),
        ("transfer-overwrite", SftpConflictChoice::Overwrite),
    ]
    .into_iter()
    .enumerate()
    {
        let slot = left_part(actions, width - 4.0).translate(vec2(index as f32 * width, 0.0));
        if button(ui, slot, &locale.text(name), true, false)
            .on_hover_text(locale.text(name))
            .clicked()
        {
            return Some(Intent::Resolve {
                id: row.id,
                choice,
                apply_to_batch: *apply_to_batch,
            });
        }
    }
    None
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
