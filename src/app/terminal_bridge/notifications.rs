//! Deliver terminal-originated notifications through the desktop service.

use super::*;
use ax_ssh::terminal::TerminalNotification;
use std::sync::atomic::{AtomicBool, Ordering};

const GLOBAL_INTERVAL: Duration = Duration::from_secs(2);
const TAB_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Timing {
    last: Option<Instant>,
    tabs: HashMap<Uuid, Instant>,
}

impl Timing {
    fn admit(&mut self, tab: Uuid, now: Instant) -> bool {
        self.tabs
            .retain(|_, sent| now.duration_since(*sent) < TAB_INTERVAL);
        if self
            .last
            .is_some_and(|sent| now.duration_since(sent) < GLOBAL_INTERVAL)
            || self.tabs.contains_key(&tab)
        {
            return false;
        }
        self.last = Some(now);
        self.tabs.insert(tab, now);
        true
    }
}

static TIMING: Mutex<Option<Timing>> = Mutex::new(None);
static SENDING: AtomicBool = AtomicBool::new(false);

struct Sending;

impl Drop for Sending {
    fn drop(&mut self) {
        SENDING.store(false, Ordering::Release);
    }
}

pub(super) fn deliver(
    state: &Arc<Mutex<AppState>>,
    tab: Uuid,
    connection: state::TerminalConnectionId,
    notification: TerminalNotification,
) {
    let Ok(runtime) = Handle::try_current() else {
        return;
    };
    if source(state, tab, connection).is_none() || SENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let sending = Sending;
    let state = Arc::clone(state);
    runtime.spawn_blocking(move || {
        let _sending = sending;
        let Some(source) = source(&state, tab, connection) else {
            return;
        };
        if !TIMING.lock().ok().is_some_and(|mut timing| {
            timing.get_or_insert_with(Timing::default).admit(tab, Instant::now())
        }) {
            return;
        }
        if show(&source, &notification).is_err() {
            tracing::warn!(target: "ax_ssh::diagnostics", "terminal desktop notification delivery failed");
        }
    });
}

fn source(
    state: &Arc<Mutex<AppState>>,
    tab: Uuid,
    connection: state::TerminalConnectionId,
) -> Option<String> {
    let app = state.lock().ok()?;
    if !app.sessions.settings.terminal.osc_notifications {
        return None;
    }
    let terminal = app.terminal(tab)?;
    if !terminal.connected || !terminal.worker_running || terminal.connection_id() != connection {
        return None;
    }
    if let Some(profile_id) = terminal.profile_id() {
        let profile = app
            .sessions
            .sessions
            .iter()
            .find(|profile| profile.id == profile_id)?;
        let name: String = profile
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect();
        return Some(format!("AxSSH · {name}"));
    }
    Some("AxSSH · Local terminal".into())
}

fn show(source: &str, message: &TerminalNotification) -> Result<()> {
    let body = match (message.title.is_empty(), message.body.is_empty()) {
        (true, _) => message.body.clone(),
        (_, true) => message.title.clone(),
        _ => format!("{}\n{}", message.title, message.body),
    };
    #[cfg(target_os = "linux")]
    let body = body
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    show_platform(source, &body)
}

#[cfg(any(target_os = "linux", windows))]
fn show_platform(source: &str, body: &str) -> Result<()> {
    notify_rust::Notification::new()
        .appname("AxSSH")
        .summary(source)
        .body(body)
        .show()
        .map(|_| ())
        .map_err(|_| anyhow::anyhow!("desktop notification service rejected the request"))
}

#[cfg(target_os = "macos")]
fn show_platform(source: &str, body: &str) -> Result<()> {
    static REGISTERED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !REGISTERED.get_or_init(|| mac_notification_sys::set_application("com.axssh.AxSSH").is_ok())
    {
        anyhow::bail!("AxSSH is unavailable to the notification service");
    }
    mac_notification_sys::send_notification(source, None, body, None)
        .map(|_| ())
        .map_err(|_| anyhow::anyhow!("desktop notification service rejected the request"))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn show_platform(_source: &str, _body: &str) -> Result<()> {
    anyhow::bail!("desktop notifications are unavailable on this platform")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc_extensions_notification_rate_limits_apply_globally_and_per_tab() {
        let mut timing = Timing::default();
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let now = Instant::now();
        assert!(timing.admit(first, now));
        assert!(!timing.admit(second, now + Duration::from_secs(1)));
        assert!(timing.admit(second, now + GLOBAL_INTERVAL));
        assert!(!timing.admit(first, now + Duration::from_secs(4)));
        assert!(timing.admit(first, now + TAB_INTERVAL));
    }
}
