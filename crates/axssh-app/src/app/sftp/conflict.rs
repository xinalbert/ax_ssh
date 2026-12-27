use axssh_transport::sftp::{SftpConflictChoice, SftpTransferAction};
use eframe::egui::{self, Color32};
use uuid::Uuid;

use super::super::{controls, i18n::Localizer};
use super::{
    transfers::{Row, View},
    worker::{Frame, Intent},
};

#[derive(Default)]
pub(super) struct Prompt {
    transfer: Option<Uuid>,
    apply_to_batch: bool,
}

impl Prompt {
    pub(super) fn pending<'a>(&self, frame: &'a Frame) -> Option<(&'a View, &'a Row)> {
        let batch = frame.batch.as_ref()?;
        if frame.error.is_some() || batch.cancelling {
            return None;
        }
        let conflicts = || batch.rows.iter().filter(|row| row.conflict);
        let row = self
            .transfer
            .and_then(|id| conflicts().find(|row| row.id == id))
            .or_else(|| conflicts().next())?;
        Some((batch, row))
    }

    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        tab: u64,
        (batch, row): (&View, &Row),
        message: Option<&str>,
        backdrop: Color32,
    ) -> Option<Intent> {
        if self.transfer != Some(row.id) {
            self.transfer = Some(row.id);
            self.apply_to_batch = false;
        }
        let locale = Localizer::current(ctx);
        let resolve = |choice, apply_to_batch| Intent::Resolve {
            id: row.id,
            choice,
            apply_to_batch,
        };
        let response = controls::dialog(
            ctx,
            egui::Id::unique(("sftp-conflict", tab, row.id)),
            locale.text("transfer-name-conflict"),
            backdrop,
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height(84.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(locale.with(
                                "transfer-conflict-title",
                                [("path", row.target.as_str().into())],
                            ))
                            .wrap(),
                        );
                    });
                ui.checkbox(
                    &mut self.apply_to_batch,
                    locale.text("transfer-apply-batch"),
                );
                if let Some(message) = message {
                    ui.add(egui::Label::new(message).truncate())
                        .on_hover_text(message);
                }
                let cancel = ui
                    .menu_button(locale.text("transfer-all"), |ui| {
                        let clicked = ui.button(locale.text("settings-cancel")).clicked();
                        if clicked {
                            ui.close();
                        }
                        clicked
                    })
                    .inner
                    .unwrap_or(false);
                let choice = controls::dialog_footer(ui, |ui| {
                    let mut selected = None;
                    for (label, choice) in [
                        ("transfer-overwrite", SftpConflictChoice::Overwrite),
                        ("transfer-keep-both", SftpConflictChoice::KeepBoth),
                        ("transfer-skip", SftpConflictChoice::Skip),
                    ] {
                        if ui.button(locale.text(label)).clicked() {
                            selected = Some(choice);
                        }
                    }
                    selected
                });
                if cancel {
                    Some(Intent::Control(batch.id, SftpTransferAction::Cancel))
                } else {
                    choice.map(|choice| resolve(choice, self.apply_to_batch))
                }
            },
        );
        response.inner.or_else(|| {
            (response.is_top_modal
                && !response.any_popup_open
                && ctx.input_mut(|input| {
                    let pressed = input.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Key {
                                key: egui::Key::Escape,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                                ..
                            }
                        )
                    });
                    pressed && input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                }))
            .then(|| resolve(SftpConflictChoice::Skip, false))
        })
    }
}
