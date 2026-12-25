use std::time::Duration;

use axssh_config::config::{ConfigStore, SessionProfile};
use tokio::sync::watch;
use uuid::Uuid;

use super::{Launch, ssh::ConnectError};

pub(super) const MAX_ATTEMPTS: u8 = 5;

pub(super) fn delay(completed_attempts: u8) -> Option<Duration> {
    (completed_attempts < MAX_ATTEMPTS).then(|| Duration::from_secs(1 << completed_attempts))
}

pub(in crate::egui_preview) async fn wait<T>(
    config: &ConfigStore,
    id: Uuid,
    delay: Duration,
    lifetime: &watch::Sender<T>,
) -> Option<SessionProfile> {
    tokio::select! {
        biased;
        _ = lifetime.closed() => return None,
        _ = tokio::time::sleep(delay) => {}
    }
    let config = config.clone();
    let lookup = tokio::task::spawn_blocking(move || {
        config
            .load()
            .map(|store| store.sessions.into_iter().find(|profile| profile.id == id))
    });
    tokio::select! {
        biased;
        _ = lifetime.closed() => None,
        result = lookup => match result {
            Ok(Ok(profile)) => profile,
            Ok(Err(error)) => {
                tracing::warn!(%error, "could not reload saved connection before reconnecting");
                None
            }
            Err(error) => {
                tracing::warn!(%error, "saved connection lookup ended before reconnecting");
                None
            }
        }
    }
}

pub(super) fn matches_profile(launch: &Launch, profile: &SessionProfile) -> bool {
    match launch {
        Launch::Local => false,
        Launch::Ssh(job) => job.matches_saved_profile(profile),
        Launch::Telnet(_, original) => profile.telnet() == Some(original),
        Launch::Serial(_, original) => profile.serial() == Some(original),
    }
}

pub(super) fn unavailable(message: String) -> ConnectError {
    ConnectError {
        message,
        retryable: true,
    }
}
