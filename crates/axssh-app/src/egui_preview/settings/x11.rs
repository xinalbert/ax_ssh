use axssh_config::config::{X11ServerProvider, X11Settings};
use axssh_transport::x_server;
use eframe::egui;
use tokio::{runtime::Handle, sync::oneshot};

#[derive(Default)]
pub(super) struct Discovery {
    requested: Option<X11Settings>,
    pending: Option<oneshot::Receiver<Found>>,
    found: Option<Found>,
}

pub(super) struct Found {
    pub(super) locations: Vec<String>,
    pub(super) configurations: Vec<String>,
}

impl Discovery {
    pub(super) fn poll(&mut self, settings: &X11Settings, runtime: &Handle, ctx: &egui::Context) {
        if let Some(pending) = &mut self.pending {
            match pending.try_recv() {
                Ok(found) => self.found = Some(found),
                Err(oneshot::error::TryRecvError::Empty) => return,
                Err(oneshot::error::TryRecvError::Closed) => {
                    tracing::warn!("X server discovery worker stopped");
                }
            }
            self.pending = None;
        }
        let settings = Self::inputs(settings);
        if self.requested.as_ref() == Some(&settings) {
            return;
        }
        self.requested = Some(settings.clone());
        self.found = None;
        let (send, receive) = oneshot::channel();
        self.pending = Some(receive);
        let ctx = ctx.clone();
        runtime.spawn_blocking(move || {
            let locations = x_server::discovered_provider_locations();
            let configurations = x_server::discovered_xlaunch_configurations(&settings)
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "XLaunch configuration discovery failed");
                    Vec::new()
                });
            if send
                .send(Found {
                    locations,
                    configurations,
                })
                .is_ok()
            {
                ctx.request_repaint();
            }
        });
    }

    pub(super) fn found(&self, settings: &X11Settings) -> Option<&Found> {
        (self.requested.as_ref() == Some(&Self::inputs(settings)))
            .then_some(self.found.as_ref())
            .flatten()
    }

    fn inputs(settings: &X11Settings) -> X11Settings {
        if cfg!(target_os = "windows") {
            X11Settings::normalized(
                settings.provider.as_setting(),
                "",
                &settings.windows_app_path,
                &settings.xlaunch_config_path,
                false,
                false,
            )
        } else {
            X11Settings::default()
        }
    }
}

pub(super) fn providers() -> impl Iterator<Item = X11ServerProvider> {
    use X11ServerProvider::*;
    [Auto, System, XQuartz, MacXServer, VcXsrv, Xming, Custom]
        .into_iter()
        .filter(|&provider| x_server::provider_for_current_platform(provider) == provider)
}
