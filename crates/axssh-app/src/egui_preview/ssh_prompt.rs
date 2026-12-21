use eframe::egui::{self, Align2, Color32, FontId, Painter, Rect};
use zeroize::Zeroizing;

use super::controls::{DialogAction, dialog, dialog_actions};
use super::session::ssh::{Challenge, ChallengeKind, ConnectionUi, Decision, SecretKind, Status};

pub(super) struct ConnectionPrompt {
    ui: ConnectionUi,
    previous_id: Option<u64>,
    secret: Zeroizing<String>,
}

impl ConnectionPrompt {
    pub(super) fn new(ui: ConnectionUi) -> Self {
        Self {
            ui,
            previous_id: None,
            secret: Zeroizing::new(String::new()),
        }
    }

    pub(super) fn endpoint(&self) -> &str {
        &self.ui.endpoint
    }

    pub(super) fn is_waiting_for_decision(&self) -> bool {
        matches!(*self.ui.status.borrow(), Status::Challenge(_))
    }

    pub(super) fn show(
        &mut self,
        painter: &Painter,
        rect: Rect,
        tab: u64,
        text: Color32,
        backdrop: Color32,
    ) {
        let status = self.ui.status.borrow().clone();
        match status {
            Status::Working(status) => {
                self.reset();
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    status,
                    FontId::monospace(13.0),
                    text,
                );
            }
            Status::Challenge(challenge) => {
                self.show_challenge(painter.ctx(), tab, &challenge, backdrop)
            }
            Status::Done => self.reset(),
        }
    }

    pub(super) fn reset(&mut self) {
        if self.previous_id.take().is_some() {
            self.secret = Zeroizing::new(String::new());
        }
    }

    fn show_challenge(
        &mut self,
        ctx: &egui::Context,
        tab: u64,
        challenge: &Challenge,
        backdrop: Color32,
    ) {
        let first_frame = self.previous_id != Some(challenge.id);
        if first_frame {
            self.reset();
            self.previous_id = Some(challenge.id);
        }
        let id = egui::Id::new(("ssh-connection", tab, challenge.id));
        let response = dialog(ctx, id, "SSH connection", backdrop, |ui| {
            ui.weak(&self.ui.endpoint);
            match &challenge.kind {
                ChallengeKind::HostKey(fingerprint) => {
                    ui.label(
                        "Verify this fingerprint with the server administrator before connecting.",
                    );
                    ui.monospace(fingerprint);
                    dialog_actions(ui, "Trust once and connect", true).map(|action| match action {
                        DialogAction::Confirm => Decision::ConfirmHost,
                        DialogAction::Cancel => Decision::Cancel,
                    })
                }
                ChallengeKind::Secret { kind, message } => {
                    self.show_secret(ui, *kind, message, first_frame)
                }
            }
        });
        if let Some(decision) = response.inner {
            self.ui.respond(challenge.id, decision);
        } else if response.should_close() {
            self.secret = Zeroizing::new(String::new());
            self.ui.respond(challenge.id, Decision::Cancel);
        }
    }

    fn show_secret(
        &mut self,
        ui: &mut egui::Ui,
        kind: SecretKind,
        message: &str,
        first_frame: bool,
    ) -> Option<Decision> {
        ui.label(message);
        let label = match kind {
            SecretKind::Password => "SSH password",
            SecretKind::VaultPassword => "Vault password",
            SecretKind::Passphrase => "Private key passphrase",
        };
        let mut output = egui::TextEdit::singleline(&mut *self.secret)
            .password(true)
            .hint_text(label)
            .desired_width(f32::INFINITY)
            .char_limit(4096)
            .show(ui);
        // Keep submitted secrets out of the widget's undo history.
        output.state.clear_undoer();
        output.state.store(ui.ctx(), output.response.id);
        if first_frame {
            output.response.request_focus();
        }
        let enter =
            output.response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let vault = kind == SecretKind::VaultPassword;
        let use_server_password = vault && ui.button("Use SSH password instead").clicked();
        let supplied = !self.secret.is_empty();
        let submit = if vault { "Unlock" } else { "Connect" };
        let action = dialog_actions(ui, submit, supplied);
        if (supplied && enter) || action == Some(DialogAction::Confirm) {
            Some(Decision::Secret(std::mem::take(&mut self.secret)))
        } else if use_server_password {
            self.secret = Zeroizing::new(String::new());
            Some(Decision::UseServerPassword)
        } else if action == Some(DialogAction::Cancel) {
            self.secret = Zeroizing::new(String::new());
            Some(Decision::Cancel)
        } else {
            None
        }
    }
}
