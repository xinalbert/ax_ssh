use std::path::PathBuf;

use axssh_config::config::MAX_PRIVATE_KEY_PATH_CHARS;
use axssh_transport::ssh::discover_private_keys;
use eframe::egui::{self, Ui};
use tokio::{runtime::Handle, sync::oneshot};

use crate::egui_preview::i18n::Localizer;

const MAX_CHOICES: usize = 256;

#[derive(Default)]
pub(super) enum Options {
    #[default]
    Unrequested,
    Loading(oneshot::Receiver<anyhow::Result<Vec<String>>>),
    Ready(Vec<String>),
    Unavailable,
}

impl Options {
    fn poll(&mut self, ctx: &egui::Context, runtime: &Handle) {
        match self {
            Self::Unrequested => {
                let (send, receive) = oneshot::channel();
                let ctx = ctx.clone();
                runtime.spawn_blocking(move || {
                    let result = discover_private_keys().map(usable_paths);
                    if send.send(result).is_ok() {
                        ctx.request_repaint();
                    }
                });
                *self = Self::Loading(receive);
            }
            Self::Loading(receiver) => {
                *self = match receiver.try_recv() {
                    Ok(Ok(paths)) => Self::Ready(paths),
                    Ok(Err(error)) => {
                        tracing::warn!(%error, "could not discover local SSH private keys");
                        Self::Unavailable
                    }
                    Err(oneshot::error::TryRecvError::Closed) => Self::Unavailable,
                    Err(oneshot::error::TryRecvError::Empty) => return,
                };
            }
            _ => {}
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        locale: &Localizer,
        runtime: &Handle,
        selected: &mut String,
    ) {
        self.poll(ui.ctx(), runtime);
        match self {
            Self::Ready(paths) if !paths.is_empty() => {
                egui::ComboBox::from_id_salt("detected-private-keys")
                    .width(ui.available_width().clamp(1.0, 220.0))
                    .truncate()
                    .selected_text(locale.text("saved-select-key"))
                    .show_ui(ui, |ui| {
                        for path in paths.iter() {
                            let response = ui
                                .selectable_label(path == selected, path)
                                .on_hover_text(path);
                            if response.clicked() {
                                selected.clone_from(path);
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text(locale.text("saved-detected-keys"));
            }
            Self::Ready(_) => {
                ui.weak(locale.text("saved-no-local-keys"));
            }
            Self::Unavailable => {
                ui.weak(locale.text("saved-key-discovery-failed"));
            }
            Self::Loading(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.weak(locale.text("saved-detected-keys"));
                });
            }
            Self::Unrequested => {}
        }
    }
}

fn usable_paths(paths: Vec<PathBuf>) -> Vec<String> {
    paths
        .into_iter()
        .filter_map(|path| path.into_os_string().into_string().ok())
        .filter(|path| {
            path.trim() == path
                && path.chars().count() <= MAX_PRIVATE_KEY_PATH_CHARS
                && !path.chars().any(char::is_control)
        })
        .take(MAX_CHOICES)
        .collect()
}

#[cfg(test)]
mod tests;
