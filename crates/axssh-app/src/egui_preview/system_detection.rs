use anyhow::{Context, Result};
use axssh_config::config::{ConfigStore, SessionProfile, SystemDetection, system_icon_id};
use eframe::egui;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::Sidebar;
use crate::system_icons::platform_for_release;

pub(super) type Detection = (Uuid, SystemDetection);

const DETECTION_QUEUE_CAPACITY: usize = 8;

pub(super) struct Inbox {
    send: mpsc::Sender<Detection>,
    receive: mpsc::Receiver<Detection>,
}

impl Default for Inbox {
    fn default() -> Self {
        let (send, receive) = mpsc::channel(DETECTION_QUEUE_CAPACITY);
        Self { send, receive }
    }
}

impl Inbox {
    pub(super) fn probe(&self, profile: &SessionProfile, ctx: &egui::Context) -> Option<Probe> {
        profile.ssh()?;
        if !needs_detection(profile) {
            return None;
        }
        // Reserve room before launching the worker so a successful result can
        // be delivered even if the application is editing a profile.
        Some(Probe {
            profile: profile.clone(),
            output: self.send.clone().try_reserve_owned().ok()?,
            ctx: ctx.clone(),
        })
    }

    pub(super) fn take_ready(&mut self) -> Vec<Detection> {
        let mut detections = Vec::new();
        while let Ok(detection) = self.receive.try_recv() {
            detections.push(detection);
        }
        detections
    }
}

pub(super) struct Probe {
    profile: SessionProfile,
    output: mpsc::OwnedPermit<Detection>,
    ctx: egui::Context,
}

impl Probe {
    pub(super) fn complete(self, release: Option<&str>) {
        if let Some(release) = release
            && let Some(system) =
                SystemDetection::new(&self.profile, release, platform_for_release(release))
        {
            self.output.send((self.profile.id, system));
            self.ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

fn needs_detection(profile: &SessionProfile) -> bool {
    profile.cached_system().is_none()
        && profile
            .system_icon_override
            .as_deref()
            .and_then(system_icon_id)
            .is_none()
}

pub(super) fn save(config: &ConfigStore, detections: &[Detection]) -> Result<Option<Sidebar>> {
    let mut store = config.load().context("could not read saved sessions")?;
    let mut changed = false;
    for (id, system) in detections {
        if let Some(profile) = store.sessions.iter_mut().find(|profile| profile.id == *id)
            && needs_detection(profile)
            && system.matches_profile(profile)
        {
            profile.detected_system = Some(Box::new(system.clone()));
            changed = true;
        }
    }
    if !changed {
        return Ok(None);
    }
    config
        .save(&store)
        .context("could not save system detection")?;
    let mut sidebar = Sidebar::new(&store);
    sidebar.load_icons();
    Ok(Some(sidebar))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axssh_config::config::SessionStore;

    #[test]
    fn caches_only_current_automatic_profiles_and_restores_release_icons() {
        let temp = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(temp.path().join("sessions.json"));
        let mut store = SessionStore::default();
        let mut inbox = Inbox::default();
        let ctx = egui::Context::default();
        let mut cases = Vec::new();
        for (name, release, expected) in [
            ("sonoma", "macOS 14.8.2", "macos-14"),
            ("sequoia", "macOS 15.7.7", "macos-15"),
            ("tahoe", "macOS 26.1", "macos-26"),
            ("darwin", "Darwin 26.1.0", "macos"),
            ("windows-11", "Microsoft Windows 11 Pro", "windows-11"),
            ("debian", "Debian GNU/Linux 12 (bookworm)", "debian"),
            ("manual", "macOS 26.1", "macos-14"),
            ("moved", "macOS 26.1", ""),
        ] {
            let mut profile = SessionProfile::new(name, format!("{name}.example"), "alice");
            inbox.probe(&profile, &ctx).unwrap().complete(Some(release));
            if name == "manual" {
                profile.system_icon_override = Some(expected.into());
                assert!(inbox.probe(&profile, &ctx).is_none());
            }
            if name == "moved" {
                profile.ssh_mut().unwrap().host = "new.example".into();
            }
            cases.push((profile.id, expected));
            store.upsert(profile);
        }
        for (release, cached, expected) in [
            ("macOS 15.7.7", "macos", "macos-15"),
            ("Microsoft Windows 11 Pro", "windows", "windows-11"),
            (
                "Windows Server 2003",
                "windows-server",
                "windows-server-2003",
            ),
            (
                "Windows Server 2008",
                "windows-server",
                "windows-server-2008",
            ),
            (
                "Windows Server 2008 R2",
                "windows-server",
                "windows-server-2008-r2",
            ),
            ("Windows Server 2025", "windows-server", "windows-server"),
            (
                "Microsoft Windows 11 Pro",
                "windows-server",
                "windows-server",
            ),
            (
                "openSUSE Leap 15.5",
                "opensuse-leap",
                "opensuse-leap-legacy",
            ),
        ] {
            let mut profile = SessionProfile::new(release, "old.example", "alice");
            profile.detected_system = SystemDetection::new(&profile, release, cached).map(Box::new);
            assert!(inbox.probe(&profile, &ctx).is_none());
            cases.push((profile.id, expected));
            store.upsert(profile);
        }
        config.save(&store).unwrap();

        assert!(save(&config, &inbox.take_ready()).unwrap().is_some());
        let saved = config.load().unwrap();
        let sidebar = Sidebar::new(&saved);
        for (id, expected) in cases {
            assert_eq!(
                sidebar.tab_icon(Some(id)),
                Some(expected).filter(|id| !id.is_empty())
            );
        }
        assert!(
            saved
                .sessions
                .iter()
                .filter(|profile| matches!(profile.name.as_str(), "manual" | "moved"))
                .all(|profile| profile.cached_system().is_none())
        );
        let old = saved
            .sessions
            .iter()
            .find(|profile| profile.name == "Windows Server 2008 R2")
            .unwrap();
        assert_eq!(
            old.cached_system().unwrap().icon_id(),
            Some("windows-server")
        );
    }
}
