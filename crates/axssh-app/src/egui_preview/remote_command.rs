use eframe::egui::{self, Color32, Id, Key, Modifiers};
use tokio::sync::{mpsc, oneshot};

use super::{
    controls::{self, DialogAction},
    i18n::Localizer,
    session::Intent,
};

// Match the existing terminal worker request limit.
const MAX_COMMAND_BYTES: usize = 8 * 1024;

pub(super) enum Request {
    Run {
        command: String,
        reply: oneshot::Sender<Outcome>,
    },
    Cancel {
        reply: oneshot::Sender<Result<(), Failure>>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Busy,
    Disconnected,
    Execution,
}

impl Failure {
    fn message(self) -> &'static str {
        match self {
            Self::Busy => "remote-command-busy",
            Self::Disconnected => "remote-command-disconnected",
            Self::Execution => "remote-command-failed",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Finished {
        stdout: String,
        stderr: String,
        exit_status: Option<u32>,
        exit_signal: bool,
        truncated: bool,
    },
    Cancelled,
    TimedOut,
    Failed(Failure),
}

#[derive(Default)]
pub(super) struct Dialog {
    command: String,
    result: Option<Outcome>,
    running: Option<Running>,
    request_error: Option<Failure>,
    shown: bool,
}

struct Running {
    reply: oneshot::Receiver<Outcome>,
    cancel_reply: Option<oneshot::Receiver<Result<(), Failure>>>,
    stopping: bool,
}

impl Dialog {
    /// Returns true when the dialog can close and hand focus back to its pane.
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        pane: u64,
        endpoint: &str,
        connected: bool,
        intents: &mpsc::Sender<Intent>,
        backdrop: Color32,
    ) -> bool {
        self.poll();
        let first_frame = !std::mem::replace(&mut self.shown, true);
        let locale = Localizer::current(ctx);
        let response = controls::dialog(
            ctx,
            Id::new(("remote-command", pane)),
            locale.text("remote-command"),
            backdrop,
            |ui| {
                ui.weak(endpoint);
                let label = locale.text("remote-command-input");
                ui.label(label.as_ref());
                let edit = ui.add_enabled(
                    connected && self.running.is_none(),
                    controls::text_input(&mut self.command)
                        .desired_width(ui.available_width())
                        .char_limit(MAX_COMMAND_BYTES),
                );
                edit.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::TextEdit,
                        connected && self.running.is_none(),
                        label.as_ref(),
                    )
                });
                if first_frame && connected {
                    edit.request_focus();
                }
                if !connected
                    && self.running.is_none()
                    && self.result != Some(Outcome::Failed(Failure::Disconnected))
                {
                    ui.label(locale.text(Failure::Disconnected.message()));
                } else if let Some(error) = self.request_error {
                    ui.label(locale.text(error.message()));
                }
                if let Some(running) = &self.running {
                    let message = if running.stopping {
                        "remote-command-cancelling"
                    } else {
                        "remote-command-running"
                    };
                    ui.label(locale.text(message));
                    ui.separator();
                    return ui
                        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().interact_size.y = 30.0;
                            ui.add_enabled(
                                !running.stopping,
                                egui::Button::new(locale.text("remote-command-cancel")),
                            )
                            .clicked()
                            .then_some(DialogAction::Cancel)
                        })
                        .inner;
                }
                if self.command.len() > MAX_COMMAND_BYTES {
                    ui.label(locale.text("remote-command-too-long"));
                }
                if let Some(result) = &self.result {
                    result.show(ui, &locale);
                }
                controls::dialog_actions_with_cancel(
                    ui,
                    &locale.text("remote-command-run"),
                    connected && valid(&self.command),
                    &locale.text("action-close"),
                )
            },
        );

        if self.running.is_some() {
            if response.inner == Some(DialogAction::Cancel)
                || (response.is_top_modal
                    && !response.any_popup_open
                    && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)))
            {
                self.cancel(intents);
            }
            return false;
        }
        if response.inner == Some(DialogAction::Confirm) && connected {
            self.run(intents);
            return false;
        }
        response.inner == Some(DialogAction::Cancel) || response.should_close()
    }

    fn run(&mut self, intents: &mpsc::Sender<Intent>) {
        if self.running.is_some() || !valid(&self.command) {
            return;
        }
        self.request_error = None;
        let (reply, receive) = oneshot::channel();
        let request = Request::Run {
            command: self.command.clone(),
            reply,
        };
        if let Err(error) = intents.try_send(Intent::RemoteCommand(request)) {
            self.request_error = Some(queue_failure(error));
            return;
        }
        self.result = None;
        self.running = Some(Running {
            reply: receive,
            cancel_reply: None,
            stopping: false,
        });
    }

    fn cancel(&mut self, intents: &mpsc::Sender<Intent>) {
        let Some(running) = self.running.as_mut().filter(|running| !running.stopping) else {
            return;
        };
        let (reply, receive) = oneshot::channel();
        match intents.try_send(Intent::RemoteCommand(Request::Cancel { reply })) {
            Ok(()) => {
                self.request_error = None;
                running.stopping = true;
                running.cancel_reply = Some(receive);
            }
            Err(error) => self.request_error = Some(queue_failure(error)),
        }
    }

    fn poll(&mut self) {
        use oneshot::error::TryRecvError::{Closed, Empty};
        let Some(running) = &mut self.running else {
            return;
        };
        let result = match running.reply.try_recv() {
            Ok(result) => Some(result),
            Err(Closed) => Some(Outcome::Failed(Failure::Disconnected)),
            Err(Empty) => None,
        };
        if let Some(result) = result {
            self.running = None;
            self.request_error = None;
            self.result = Some(result);
        } else if let Some(reply) = &mut running.cancel_reply {
            let error = match reply.try_recv() {
                Ok(result) => result.err(),
                Err(Closed) => Some(Failure::Disconnected),
                Err(Empty) => return,
            };
            running.cancel_reply = None;
            if let Some(error) = error {
                running.stopping = false;
                self.request_error = Some(error);
            }
        }
    }
}

#[cfg(test)]
mod tests;

fn valid(command: &str) -> bool {
    !command.trim().is_empty() && command.len() <= MAX_COMMAND_BYTES && !command.contains('\0')
}

fn queue_failure(error: mpsc::error::TrySendError<Intent>) -> Failure {
    match error {
        mpsc::error::TrySendError::Full(_) => Failure::Busy,
        mpsc::error::TrySendError::Closed(_) => Failure::Disconnected,
    }
}

impl Outcome {
    fn show(&self, ui: &mut egui::Ui, locale: &Localizer) {
        match self {
            Self::Finished {
                stdout,
                stderr,
                exit_status,
                exit_signal,
                truncated,
            } => {
                if *exit_signal {
                    ui.label(locale.text("remote-command-signal"));
                } else if let Some(code) = exit_status {
                    ui.label(
                        locale.with("remote-command-exit", [("code", code.to_string().into())]),
                    );
                } else {
                    ui.label(locale.text("remote-command-no-status"));
                }
                if *truncated {
                    ui.weak(locale.text("remote-command-truncated"));
                }
                egui::ScrollArea::vertical()
                    .max_height((ui.ctx().content_rect().height() * 0.42).min(320.0))
                    .show(ui, |ui| {
                        for (label, output) in [
                            ("remote-command-stdout", stdout),
                            ("remote-command-stderr", stderr),
                        ] {
                            ui.strong(locale.text(label));
                            if output.is_empty() {
                                ui.weak(locale.text("remote-command-empty"));
                            } else {
                                ui.add(
                                    egui::Label::new(egui::RichText::new(output).monospace())
                                        .wrap()
                                        .selectable(true),
                                );
                            }
                        }
                    });
            }
            Self::Cancelled => {
                ui.label(locale.text("remote-command-cancelled"));
            }
            Self::TimedOut => {
                ui.label(locale.text("remote-command-timed-out"));
            }
            Self::Failed(failure) => {
                ui.label(locale.text(failure.message()));
            }
        }
    }
}
