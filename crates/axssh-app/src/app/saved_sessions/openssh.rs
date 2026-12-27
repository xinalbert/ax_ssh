use std::{path::PathBuf, sync::Arc};

use axssh_config::config::{AuthMethod, OpenSshImport};
use eframe::egui;

use super::super::{
    controls::{self, DialogAction},
    i18n::Localizer,
};

pub(super) enum Dialog {
    Select(Selection),
    Imported(usize),
}

pub(super) struct Selection {
    path: String,
    dropped_path: Option<PathBuf>,
    focus_path: bool,
    pub(super) preview: Option<Arc<OpenSshImport>>,
}

pub(super) enum Action {
    Preview(PathBuf),
    Import(Arc<OpenSshImport>),
    Close,
}

impl Dialog {
    pub(super) fn new() -> Self {
        Self::Select(Selection {
            path: "~/.ssh/config".into(),
            dropped_path: None,
            focus_path: true,
            preview: None,
        })
    }

    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        error: &mut Option<String>,
        backdrop: egui::Color32,
    ) -> Option<Action> {
        let locale = Localizer::current(ctx);
        let response = controls::dialog(
            ctx,
            egui::Id::unique("openssh-import-dialog"),
            locale.text("openssh-title"),
            backdrop,
            |ui| match self {
                Self::Select(selection) => selection.show(ui, &locale, error),
                Self::Imported(count) => {
                    ui.label(locale.with("openssh-imported", [("count", (*count).into())]));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.button(locale.text("action-close"))
                            .clicked()
                            .then_some(Action::Close)
                    })
                    .inner
                }
            },
        );
        if response.should_close() {
            Some(Action::Close)
        } else {
            response.inner
        }
    }
}

impl Selection {
    pub(super) fn select_file(&mut self, path: PathBuf) {
        self.path = path.to_string_lossy().into_owned();
        self.dropped_path = Some(path);
        self.preview = None;
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        locale: &Localizer,
        error: &mut Option<String>,
    ) -> Option<Action> {
        let label = ui.label(locale.text("openssh-config-path"));
        let field = ui
            .add(controls::text_input(&mut self.path).desired_width(f32::INFINITY))
            .labelled_by(label.id);
        if std::mem::take(&mut self.focus_path) {
            field.request_focus();
        }
        if field.changed() {
            self.dropped_path = None;
            self.preview = None;
            *error = None;
        }
        ui.label(
            egui::RichText::new(locale.text("openssh-drop-hint"))
                .small()
                .weak(),
        );
        let has_path = self.dropped_path.is_some() || !self.path.trim().is_empty();
        let preview_clicked = ui
            .add_enabled(has_path, egui::Button::new(locale.text("openssh-preview")))
            .clicked();
        let path_entered =
            field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if has_path && (preview_clicked || path_entered) {
            self.preview = None;
            let path = self
                .dropped_path
                .clone()
                .unwrap_or_else(|| PathBuf::from(self.path.trim()));
            return Some(Action::Preview(path));
        }

        if self.preview.is_some() || error.is_some() {
            egui::ScrollArea::vertical()
                .max_height((ui.ctx().content_rect().height() - 250.0).max(64.0))
                .show(ui, |ui| {
                    if let Some(error) = error {
                        ui.colored_label(ui.visuals().error_fg_color, error.as_str());
                    }
                    if let Some(preview) = &self.preview {
                        show_preview(ui, locale, preview);
                    }
                });
        }
        let importable = self
            .preview
            .as_ref()
            .filter(|preview| !preview.profiles.is_empty());
        match controls::dialog_actions(ui, &locale.text("openssh-import"), importable.is_some()) {
            Some(DialogAction::Confirm) => importable.cloned().map(Action::Import),
            Some(DialogAction::Cancel) => Some(Action::Close),
            None => None,
        }
    }
}

fn show_preview(ui: &mut egui::Ui, locale: &Localizer, preview: &OpenSshImport) {
    ui.strong(locale.with(
        "openssh-importable",
        [("count", preview.profiles.len().into())],
    ));
    for profile in &preview.profiles {
        if let Some(ssh) = profile.ssh() {
            let authentication = locale.text(match ssh.auth {
                AuthMethod::PrivateKey { .. } => "saved-private-key",
                AuthMethod::SshAgent => "saved-ssh-agent",
                AuthMethod::Password => "saved-password",
            });
            let host = if ssh.host.contains(':') && !ssh.host.starts_with('[') {
                format!("[{}]", ssh.host)
            } else {
                ssh.host.clone()
            };
            ui.label(format!(
                "{} → {}@{}:{} ({authentication})",
                profile.name, ssh.username, host, ssh.port
            ));
        }
    }
    if !preview.notes.is_empty() {
        ui.separator();
        ui.strong(locale.text("openssh-preview-notes"));
        for note in &preview.notes {
            ui.label(note);
        }
    }
}
