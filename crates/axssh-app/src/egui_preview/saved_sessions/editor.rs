use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use axssh_config::config::{
    AuthMethod, MAX_HOST_CHARS, MAX_PRIVATE_KEY_PATH_CHARS, MAX_SESSION_NAME_CHARS,
    MAX_USERNAME_CHARS, SessionProfile,
};
use eframe::egui;

use super::super::controls;
use super::Sidebar;

pub(super) struct ProfileEditor {
    pub(super) expected: Option<Box<SessionProfile>>,
    group: String,
    name: String,
    ssh: Option<SshEditor>,
}

struct SshEditor {
    host: String,
    port: String,
    username: String,
    auth: Auth,
    private_key: String,
    has_password: bool,
    clear_password: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Auth {
    Password,
    PrivateKey,
    Agent,
}

impl Auth {
    fn message(self) -> &'static str {
        match self {
            Self::Password => "saved-password",
            Self::PrivateKey => "saved-private-key",
            Self::Agent => "saved-ssh-agent",
        }
    }
}

impl ProfileEditor {
    pub(super) fn new(group: String) -> Self {
        Self {
            expected: None,
            group,
            name: String::new(),
            ssh: Some(SshEditor {
                host: String::new(),
                port: "22".into(),
                username: String::new(),
                auth: Auth::Password,
                private_key: String::new(),
                has_password: false,
                clear_password: false,
            }),
        }
    }

    pub(super) fn edit(profile: &SessionProfile) -> Self {
        let ssh = profile.ssh().map(|ssh| {
            let (auth, private_key) = match &ssh.auth {
                AuthMethod::Password => (Auth::Password, String::new()),
                AuthMethod::PrivateKey { path } => {
                    (Auth::PrivateKey, path.to_string_lossy().into_owned())
                }
                AuthMethod::SshAgent => (Auth::Agent, String::new()),
            };
            SshEditor {
                host: ssh.host.clone(),
                port: ssh.port.to_string(),
                username: ssh.username.clone(),
                auth,
                private_key,
                has_password: ssh.credential_storage.is_some(),
                clear_password: false,
            }
        });
        Self {
            expected: Some(Box::new(profile.clone())),
            group: profile.group_name.clone(),
            name: profile.name.clone(),
            ssh,
        }
    }

    pub(super) fn fields(&mut self, ui: &mut egui::Ui, sidebar: &Sidebar, focus_name: bool) {
        let locale = crate::egui_preview::i18n::Localizer::current(ui.ctx());
        let name = field(
            ui,
            &locale.text("file-name"),
            &mut self.name,
            MAX_SESSION_NAME_CHARS,
        );
        if focus_name {
            name.request_focus();
        }
        ui.label(locale.text("saved-group"));
        egui::ComboBox::from_id_salt("server-group")
            .selected_text(if self.group.is_empty() {
                locale.text("sidebar-ungrouped")
            } else {
                self.group.as_str().into()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut self.group,
                    String::new(),
                    locale.text("sidebar-ungrouped"),
                );
                for name in sidebar.named_groups() {
                    ui.selectable_value(&mut self.group, name.to_owned(), name);
                }
            });
        if let Some(ssh) = &mut self.ssh {
            field(
                ui,
                &locale.text("saved-host"),
                &mut ssh.host,
                MAX_HOST_CHARS,
            );
            field(ui, &locale.text("saved-port"), &mut ssh.port, 5);
            field(
                ui,
                &locale.text("saved-username"),
                &mut ssh.username,
                MAX_USERNAME_CHARS,
            );
            ui.label(locale.text("saved-authentication"));
            egui::ComboBox::from_id_salt("server-authentication")
                .selected_text(locale.text(ssh.auth.message()))
                .show_ui(ui, |ui| {
                    for auth in [Auth::Password, Auth::PrivateKey, Auth::Agent] {
                        ui.selectable_value(&mut ssh.auth, auth, locale.text(auth.message()));
                    }
                });
            if ssh.auth == Auth::PrivateKey {
                field(
                    ui,
                    &locale.text("saved-key-path"),
                    &mut ssh.private_key,
                    MAX_PRIVATE_KEY_PATH_CHARS,
                );
            }
            if ssh.has_password {
                ui.checkbox(&mut ssh.clear_password, locale.text("saved-clear-password"));
            }
        }
    }

    pub(super) fn profile(&self) -> Result<SessionProfile> {
        let mut profile = self
            .expected
            .as_deref()
            .cloned()
            .unwrap_or_else(|| SessionProfile::new("", "", ""));
        profile.name = self.name.trim().to_owned();
        profile.group_name = self.group.clone();
        if let Some(editor) = &self.ssh {
            let ssh = profile.ssh_mut().context("server protocol changed")?;
            let host = editor.host.trim();
            let username = editor.username.trim();
            let port = editor
                .port
                .trim()
                .parse::<u16>()
                .context("port must be between 1 and 65535")?;
            let auth = match editor.auth {
                Auth::Password => AuthMethod::Password,
                Auth::PrivateKey => AuthMethod::PrivateKey {
                    path: PathBuf::from(editor.private_key.trim()),
                },
                Auth::Agent => AuthMethod::SshAgent,
            };
            let endpoint_changed = host != ssh.host.trim() || port != ssh.port;
            let user_changed = username != ssh.username.trim();
            ensure!(
                ssh.credential_storage.is_none()
                    || editor.clear_password
                    || (!endpoint_changed && !user_changed && auth == ssh.auth),
                "Select Remove saved password on save before changing the SSH endpoint, username, or authentication."
            );
            if endpoint_changed {
                ssh.host_key_fingerprint = None;
                ssh.forwarding_history.clear();
            }
            if editor.clear_password {
                ssh.credential_storage = None;
                ssh.credential_vault_key_saved = false;
            }
            ssh.host = host.to_owned();
            ssh.port = port;
            ssh.username = username.to_owned();
            ssh.auth = auth;
            if endpoint_changed || user_changed {
                profile.detected_system = None;
            }
        }
        profile.validate()?;
        Ok(profile)
    }
}

pub(super) fn field(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    limit: usize,
) -> egui::Response {
    let label = ui.label(label);
    ui.add(
        controls::text_input(value)
            .desired_width(f32::INFINITY)
            .char_limit(limit),
    )
    .labelled_by(label.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axssh_config::config::CredentialStorage;

    #[test]
    fn editing_preserves_an_existing_pin_and_requires_consent_to_clear_credentials() {
        let mut profile = SessionProfile::new("Database", "db.example.com", "alice");
        let ssh = profile.ssh_mut().unwrap();
        ssh.credential_storage = Some(CredentialStorage::SystemKeyring);
        ssh.host_key_fingerprint = Some("fixture-fingerprint".into());
        let mut editor = ProfileEditor::edit(&profile);
        editor.name = "Reporting".into();
        let renamed = editor.profile().unwrap();
        assert_eq!(renamed.id, profile.id);
        assert_eq!(renamed.ssh(), profile.ssh());
        let ssh = editor.ssh.as_mut().unwrap();
        ssh.host = "other.example.com".into();
        assert!(editor.profile().is_err());
        editor.ssh.as_mut().unwrap().clear_password = true;
        let edited = editor.profile().unwrap();
        let ssh = edited.ssh().unwrap();
        assert_eq!(ssh.host, "other.example.com");
        assert!(ssh.credential_storage.is_none());
        assert!(ssh.host_key_fingerprint.is_none());
    }
}
