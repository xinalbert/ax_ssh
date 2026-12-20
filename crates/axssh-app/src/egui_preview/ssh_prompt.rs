use eframe::egui::{self, Align2, Color32, FontId, Painter, Rect};
use zeroize::Zeroizing;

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

    pub(super) fn show(&mut self, painter: &Painter, rect: Rect, tab: u64, color: Color32) {
        let status = self.ui.status.borrow().clone();
        match status {
            Status::Working(status) => {
                self.reset();
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    status,
                    FontId::monospace(13.0),
                    color,
                );
            }
            Status::Challenge(challenge) => self.show_challenge(painter.ctx(), tab, &challenge),
            Status::Done => self.reset(),
        }
    }

    pub(super) fn reset(&mut self) {
        if self.previous_id.take().is_some() {
            self.secret = Zeroizing::new(String::new());
        }
    }

    fn show_challenge(&mut self, ctx: &egui::Context, tab: u64, challenge: &Challenge) {
        let first_frame = self.previous_id != Some(challenge.id);
        if first_frame {
            self.reset();
            self.previous_id = Some(challenge.id);
        }
        let id = egui::Id::new(("ssh-connection", tab, challenge.id));
        let response = egui::Modal::new(id).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading("SSH connection");
            ui.label(&self.ui.endpoint);
            match &challenge.kind {
                ChallengeKind::HostKey(fingerprint) => {
                    ui.label(
                        "Verify this fingerprint with the server administrator before connecting.",
                    );
                    ui.monospace(fingerprint);
                    ui.horizontal(|ui| {
                        if ui.button("Trust once and connect").clicked() {
                            return Some(Decision::ConfirmHost);
                        }
                        ui.button("Cancel").clicked().then_some(Decision::Cancel)
                    })
                    .inner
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
        ui.horizontal_wrapped(|ui| {
            let supplied = !self.secret.is_empty();
            let submit = if kind == SecretKind::VaultPassword {
                "Unlock"
            } else {
                "Connect"
            };
            if ui
                .add_enabled(supplied, egui::Button::new(submit))
                .clicked()
                || (supplied && enter)
            {
                return Some(Decision::Secret(std::mem::take(&mut self.secret)));
            }
            if kind == SecretKind::VaultPassword && ui.button("Use SSH password instead").clicked()
            {
                self.secret = Zeroizing::new(String::new());
                return Some(Decision::UseServerPassword);
            }
            if ui.button("Cancel").clicked() {
                self.secret = Zeroizing::new(String::new());
                return Some(Decision::Cancel);
            }
            None
        })
        .inner
    }
}
