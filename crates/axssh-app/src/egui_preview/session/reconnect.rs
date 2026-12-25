use std::time::Duration;

use axssh_config::config::{ConfigStore, SessionProfile};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use super::{Launch, ssh::ConnectError};

pub(super) const MAX_ATTEMPTS: u8 = 5;

#[derive(Clone, Copy)]
pub(in crate::egui_preview) enum Offer {
    Closing,
    Retry,
    Backoff { until: Instant, attempt: u8 },
    Busy,
    Unavailable,
}

impl Offer {
    pub(in crate::egui_preview) fn countdown(self) -> Option<(u8, u8, u8)> {
        let Self::Backoff { until, attempt } = self else {
            return None;
        };
        let remaining = until.saturating_duration_since(Instant::now());
        let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0);
        Some((seconds as u8, attempt, MAX_ATTEMPTS))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::egui_preview) enum Action {
    Retry,
    Stop,
}

pub(super) fn delay(completed_attempts: u8) -> Option<Duration> {
    (completed_attempts < MAX_ATTEMPTS).then(|| Duration::from_secs(1 << completed_attempts))
}

pub(super) async fn decision<T>(
    lifetime: &watch::Sender<T>,
    decisions: &mut mpsc::Receiver<(u64, Action)>,
    revision: u64,
    until: Option<Instant>,
) -> Option<Action> {
    let deadline = async {
        match until {
            Some(until) => sleep_until(until).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            biased;
            _ = lifetime.closed() => return None,
            command = decisions.recv() => {
                let (target, action) = command?;
                if target == revision && (until.is_some() || action == Action::Retry) {
                    return Some(action);
                }
            }
            _ = &mut deadline => return Some(Action::Retry),
        }
    }
}

pub(in crate::egui_preview) async fn load_profile<T>(
    config: &ConfigStore,
    id: Uuid,
    lifetime: &watch::Sender<T>,
) -> Option<SessionProfile> {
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
