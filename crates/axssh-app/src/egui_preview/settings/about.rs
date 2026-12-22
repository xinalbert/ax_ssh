use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, Ui, vec2};
use tokio::{runtime::Handle, sync::oneshot};

use super::super::i18n::Localizer;
use super::bold;

const ISSUES_URL: &str = "https://github.com/xinalbert/ax_ssh/issues/new";

#[derive(Clone, Copy)]
pub(super) enum SupportAction {
    ReportBug,
    OpenLogs,
}

pub(in crate::egui_preview) struct About {
    pub(super) version: &'static str,
    pub(super) revision: &'static str,
    icon: egui::TextureHandle,
    log_directory: PathBuf,
    runtime: Handle,
    pending: Option<oneshot::Receiver<Option<&'static str>>>,
    feedback: Option<&'static str>,
}

impl About {
    pub(in crate::egui_preview) fn new(
        ctx: &egui::Context,
        icon: &egui::IconData,
        log_directory: PathBuf,
        version: &'static str,
        revision: &'static str,
        runtime: Handle,
    ) -> Self {
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        Self {
            version,
            revision,
            icon: ctx.load_texture(
                "AxSSH application icon",
                image,
                egui::TextureOptions::LINEAR,
            ),
            log_directory,
            runtime,
            pending: None,
            feedback: None,
        }
    }

    #[cfg(test)]
    pub(in crate::egui_preview) fn fixture(ctx: &egui::Context) -> Self {
        let icon = super::super::application_icon().unwrap();
        Self::new(
            ctx,
            &icon,
            PathBuf::from("private-runtime-logs"),
            "2026.12.17",
            "abc123",
            Handle::current(),
        )
    }

    pub(super) fn header(&self, ui: &mut Ui, locale: &Localizer) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.add(egui::Image::new((self.icon.id(), vec2(52.0, 52.0))));
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.label(bold(&locale.text("settings-about-product"), 22.0));
                ui.weak(locale.description("settings-about-product"));
            });
        });
    }

    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn open(&mut self, ctx: &egui::Context, action: SupportAction) {
        if self.busy() {
            return;
        }
        let log_directory = self.log_directory.clone();
        let ctx = ctx.clone();
        let (send, receive) = oneshot::channel();
        self.pending = Some(receive);
        self.feedback = None;
        self.runtime.spawn_blocking(move || {
            let (result, message) = match action {
                SupportAction::ReportBug => (
                    open::that_detached(ISSUES_URL),
                    "settings-about-issue-error",
                ),
                SupportAction::OpenLogs => (
                    open::that_detached(log_directory),
                    "settings-about-logs-error",
                ),
            };
            let failure = result.err().map(|error| {
                tracing::warn!(%error, message, "About support action failed");
                message
            });
            if send.send(failure).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(super) fn copy_diagnostics(&mut self, ctx: &egui::Context) {
        ctx.copy_text(format!(
            "AxSSH diagnostics\nversion: {}\nbuild-revision: {}\nos: {}\narch: {}\nprofile: {}\ninterface: egui\n",
            self.version,
            self.revision,
            std::env::consts::OS,
            std::env::consts::ARCH,
            if cfg!(debug_assertions) { "debug" } else { "release" },
        ));
        self.feedback = Some("settings-about-diagnostics-copied");
    }

    pub(super) fn feedback(&mut self) -> Option<&'static str> {
        if let Some(pending) = &mut self.pending {
            self.feedback = match pending.try_recv() {
                Ok(message) => message,
                Err(oneshot::error::TryRecvError::Empty) => return self.feedback,
                Err(oneshot::error::TryRecvError::Closed) => Some("settings-about-support-error"),
            };
            self.pending = None;
        }
        self.feedback
    }
}
