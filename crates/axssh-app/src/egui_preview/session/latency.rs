use std::{future::pending, time::Instant};

use tokio::sync::watch;

use crate::connection_latency::{ConnectionLatency, ConnectionLatencySnapshot, Observation};

pub(in crate::egui_preview) struct Latency {
    snapshot: watch::Receiver<Option<ConnectionLatencySnapshot>>,
    foreground: watch::Sender<bool>,
}

pub(in crate::egui_preview) struct Publisher {
    state: ConnectionLatency,
    snapshot: watch::Sender<Option<ConnectionLatencySnapshot>>,
    foreground: watch::Receiver<bool>,
}

impl Latency {
    pub(in crate::egui_preview) fn channel() -> (Self, Publisher) {
        let (updates, snapshot) = watch::channel(None);
        let (foreground, observed) = watch::channel(false);
        (
            Self {
                snapshot,
                foreground,
            },
            Publisher {
                state: ConnectionLatency::default(),
                snapshot: updates,
                foreground: observed,
            },
        )
    }

    pub(in crate::egui_preview) fn snapshot(&self) -> Option<ConnectionLatencySnapshot> {
        self.snapshot.borrow().clone()
    }

    pub(in crate::egui_preview) fn set_foreground(&self, foreground: bool) {
        self.foreground.send_if_modified(|current| {
            let changed = *current != foreground;
            *current = foreground;
            changed
        });
    }
}

impl Publisher {
    pub(in crate::egui_preview) fn connected(&mut self, wake_ui: &impl Fn()) {
        self.publish(Some(self.state.snapshot(Instant::now())), wake_ui);
    }

    pub(in crate::egui_preview) fn disconnected(&mut self) {
        self.state = ConnectionLatency::default();
        self.snapshot.send_replace(None);
    }

    pub(in crate::egui_preview) fn observe(&mut self, event: Observation, wake_ui: &impl Fn()) {
        self.state.observe(event);
        self.publish(Some(self.state.snapshot(Instant::now())), wake_ui);
    }

    fn publish(&self, snapshot: Option<ConnectionLatencySnapshot>, wake_ui: &impl Fn()) {
        if self.snapshot.send_if_modified(|current| {
            if *current == snapshot {
                return false;
            }
            *current = snapshot;
            true
        }) {
            wake_ui();
        }
    }

    pub(in crate::egui_preview) fn foreground(&mut self) -> bool {
        *self.foreground.borrow_and_update()
    }

    pub(in crate::egui_preview) async fn foreground_changed(&mut self) -> bool {
        if self.foreground.changed().await.is_err() {
            return pending().await;
        }
        self.foreground()
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, time::Duration};

    use super::*;

    #[tokio::test]
    async fn foreground_switches_and_rtt_updates_are_coalesced_per_connection() {
        let (view, mut worker) = Latency::channel();
        let repaints = Cell::new(0);
        let repaint = || repaints.set(repaints.get() + 1);
        assert!(!worker.foreground());
        assert!(view.snapshot().is_none());

        view.set_foreground(true);
        assert!(worker.foreground_changed().await);
        view.set_foreground(false);
        assert!(!worker.foreground_changed().await);

        worker.connected(&repaint);
        assert_eq!(view.snapshot().unwrap().state, "measuring");
        let now = Instant::now();
        worker.observe(
            Observation::Measured(Duration::from_millis(42), now),
            &repaint,
        );
        worker.observe(
            Observation::Measured(Duration::from_millis(77), now),
            &repaint,
        );
        assert_eq!(view.snapshot().unwrap().milliseconds, 42);
        assert_eq!(repaints.get(), 2);

        worker.observe(Observation::TimedOut, &repaint);
        assert_eq!(view.snapshot().unwrap().state, "timeout");
        worker.observe(Observation::Expired, &repaint);
        assert_eq!(view.snapshot().unwrap().state, "stale");
        worker.disconnected();
        assert!(view.snapshot().is_none());
        worker.connected(&repaint);
        assert_eq!(view.snapshot().unwrap().milliseconds, 0);
    }
}
