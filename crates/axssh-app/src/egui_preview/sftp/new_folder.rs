use eframe::egui::{self, Color32};
use uuid::Uuid;

use super::directory::MAX_PATH;
use super::transfers::Destination;
use super::worker::{Frame, Intent};
use crate::egui_preview::{
    controls::{DialogAction, dialog, dialog_actions, text_input},
    i18n::Localizer,
};
use crate::sftp_paths::{remote_display_path, validate_remote_entry_name};

pub(super) struct Prompt {
    connection: Uuid,
    destination: Destination,
    name: String,
    focus: bool,
}

impl Prompt {
    pub(super) fn capture(frame: &Frame) -> Option<Self> {
        Some(Self {
            connection: frame.connection,
            destination: Destination::capture(&frame.remote)?,
            name: String::new(),
            focus: true,
        })
    }

    pub(super) fn matches(&self, frame: &Frame) -> bool {
        frame.error.is_none()
            && self.connection == frame.connection
            && self.destination.matches(&frame.remote)
    }

    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        tab: u64,
        queue_busy: bool,
        backdrop: Color32,
    ) -> Option<DialogAction> {
        let locale = Localizer::current(ctx);
        let response = dialog(
            ctx,
            egui::Id::unique(("sftp-new-folder", tab)),
            locale.text("sftp-new-folder"),
            backdrop,
            |ui| {
                let path = remote_display_path(&self.destination.path);
                ui.add(egui::Label::new(&path).truncate())
                    .on_hover_text(path);
                let label = ui.label(locale.text("sftp-folder-name"));
                let input = ui
                    .add(
                        text_input(&mut self.name)
                            .desired_width(f32::INFINITY)
                            .char_limit(MAX_PATH),
                    )
                    .labelled_by(label.id);
                if std::mem::take(&mut self.focus) {
                    input.request_focus();
                }
                let valid = validate_remote_entry_name(&self.name).is_ok_and(|name| {
                    self.destination.path.trim_end_matches('/').len() + 1 + name.len() <= MAX_PATH
                });
                if !valid && !self.name.is_empty() {
                    ui.label(locale.text("sftp-folder-name-invalid"));
                }
                if queue_busy {
                    ui.label(locale.text("sftp-busy"));
                }
                let action = dialog_actions(ui, &locale.text("sftp-create-folder"), valid);
                let submit = valid
                    && (input.has_focus() || input.lost_focus())
                    && ui.input(|input| input.key_pressed(egui::Key::Enter));
                action.or_else(|| submit.then_some(DialogAction::Confirm))
            },
        );
        response
            .inner
            .or_else(|| response.should_close().then_some(DialogAction::Cancel))
    }

    pub(super) fn into_intent(self) -> Intent {
        Intent::CreateFolder {
            connection: self.connection,
            destination: self.destination,
            name: self.name,
        }
    }
}
