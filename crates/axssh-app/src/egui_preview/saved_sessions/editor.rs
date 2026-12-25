use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use axssh_config::config::{
    AuthMethod, MAX_HOST_CHARS, MAX_PRIVATE_KEY_PATH_CHARS, MAX_SESSION_NAME_CHARS,
    MAX_SFTP_PER_TAB_TRANSFERS, MAX_SFTP_RATE_LIMIT_MIB_PER_SECOND, MAX_USERNAME_CHARS,
    MIN_SFTP_PER_TAB_TRANSFERS, SessionProfile, SessionProtocol, SftpTransferPolicy,
    X11ForwardingMode,
};
use axssh_transport::serial::SerialPortDescriptor;
use base64::{Engine as _, engine::general_purpose::STANDARD_NO_PAD};
use eframe::egui;
use zeroize::Zeroizing;

use super::super::controls;
use super::Sidebar;

mod direct;
use direct::DirectEditor;

pub(super) struct ProfileEditor {
    pub(super) expected: Option<Box<SessionProfile>>,
    group: String,
    name: String,
    ssh: Option<SshEditor>,
    protocol: SessionProtocol,
    direct: Option<DirectEditor>,
}

struct SshEditor {
    host: String,
    port: String,
    username: String,
    auth: Auth,
    private_key: String,
    has_password: bool,
    clear_password: bool,
    password: Zeroizing<String>,
    host_key: String,
    host_key_edited: bool,
    forward_agent: bool,
    x11_forwarding: X11ForwardingMode,
    sftp: SftpEditor,
}

#[derive(Default)]
struct SftpEditor {
    remote_path: String,
    local_path: String,
    use_custom_limits: bool,
    limits: Option<SftpTransferPolicy>,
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
            protocol: SessionProtocol::Ssh,
            direct: None,
            ssh: Some(SshEditor {
                host: String::new(),
                port: "22".into(),
                username: String::new(),
                auth: Auth::Password,
                private_key: String::new(),
                has_password: false,
                clear_password: false,
                password: Zeroizing::default(),
                host_key: String::new(),
                host_key_edited: false,
                forward_agent: false,
                x11_forwarding: X11ForwardingMode::default(),
                sftp: SftpEditor::default(),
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
                password: Zeroizing::default(),
                host_key: ssh.host_key_fingerprint.clone().unwrap_or_default(),
                host_key_edited: false,
                forward_agent: ssh.forward_agent,
                x11_forwarding: ssh.x11_forwarding,
                sftp: SftpEditor {
                    remote_path: ssh.sftp_remote_path.clone(),
                    local_path: ssh.sftp_local_path.clone(),
                    use_custom_limits: ssh.sftp_transfer_policy.is_some(),
                    limits: ssh.sftp_transfer_policy,
                },
            }
        });
        Self {
            expected: Some(Box::new(profile.clone())),
            group: profile.group_name.clone(),
            name: profile.name.clone(),
            ssh,
            protocol: profile.protocol(),
            direct: DirectEditor::from_profile(profile),
        }
    }

    pub(super) fn fields(
        &mut self,
        ui: &mut egui::Ui,
        sidebar: &Sidebar,
        focus_name: bool,
        default_limits: SftpTransferPolicy,
    ) -> bool {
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
        if self.expected.is_none() {
            let protocol = self.protocol;
            let label = ui.label(locale.text("saved-protocol"));
            egui::ComboBox::from_id_salt("server-protocol")
                .selected_text(direct::protocol_label(&locale, self.protocol))
                .show_ui(ui, |ui| {
                    for protocol in [
                        SessionProtocol::Ssh,
                        SessionProtocol::Telnet,
                        SessionProtocol::Serial,
                    ] {
                        ui.selectable_value(
                            &mut self.protocol,
                            protocol,
                            direct::protocol_label(&locale, protocol),
                        );
                    }
                })
                .response
                .labelled_by(label.id);
            if protocol != self.protocol {
                self.direct = DirectEditor::new(self.protocol);
                if let Some(ssh) = &mut self.ssh {
                    ssh.password = Zeroizing::default();
                }
            }
        }
        if let Some(direct) = &mut self.direct {
            return direct.fields(ui, &locale);
        }
        if let Some(ssh) = &mut self.ssh {
            let host = field(
                ui,
                &locale.text("saved-host"),
                &mut ssh.host,
                MAX_HOST_CHARS,
            );
            let port = field(ui, &locale.text("saved-port"), &mut ssh.port, 5);
            let username = field(
                ui,
                &locale.text("saved-username"),
                &mut ssh.username,
                MAX_USERNAME_CHARS,
            );
            if host.changed() || port.changed() || username.changed() {
                ssh.forward_agent = false;
                ssh.password = Zeroizing::default();
            }
            if host.changed() || port.changed() {
                ssh.host_key.clear();
                ssh.host_key_edited = false;
            }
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
            if ssh.auth == Auth::Password && !ssh.clear_password {
                let label = ui.label(locale.text("saved-password-on-save"));
                let mut output = controls::text_input(&mut *ssh.password)
                    .password(true)
                    .desired_width(f32::INFINITY)
                    .char_limit(4096)
                    .show(ui);
                output.state.clear_undoer();
                output.state.store(ui.ctx(), output.response.id);
                (*output.response).clone().labelled_by(label.id);
            } else {
                ssh.password = Zeroizing::default();
            }
            ssh.host_key_edited |= field(
                ui,
                &locale.text("saved-host-key-fingerprint"),
                &mut ssh.host_key,
                64,
            )
            .on_hover_text(locale.description("saved-host-key-fingerprint"))
            .changed();
            let label = ui.label(locale.text("saved-x11-forwarding"));
            egui::ComboBox::from_id_salt("server-x11-forwarding")
                .selected_text(locale.text(x11_message(ssh.x11_forwarding)))
                .show_ui(ui, |ui| {
                    for mode in [
                        X11ForwardingMode::Off,
                        X11ForwardingMode::Untrusted,
                        X11ForwardingMode::Trusted,
                    ] {
                        ui.selectable_value(
                            &mut ssh.x11_forwarding,
                            mode,
                            locale.text(x11_message(mode)),
                        );
                    }
                })
                .response
                .labelled_by(label.id);
            let help = locale.description("saved-forward-agent");
            ui.checkbox(&mut ssh.forward_agent, locale.text("saved-forward-agent"))
                .on_hover_text(help.as_ref());
            if ssh.forward_agent {
                ui.label(egui::RichText::new(help).small());
            }
            ssh.sftp.fields(ui, &locale, default_limits);
        }
        false
    }

    pub(super) fn set_serial_ports(&mut self, ports: Vec<SerialPortDescriptor>) {
        if let Some(DirectEditor::Serial(serial)) = &mut self.direct {
            serial.ports = ports;
        }
    }

    pub(super) fn take_password(&mut self) -> Option<Zeroizing<String>> {
        let editor = self.ssh.as_mut()?;
        (editor.auth == Auth::Password && !editor.clear_password && !editor.password.is_empty())
            .then(|| std::mem::take(&mut editor.password))
    }

    pub(super) fn profile(&self) -> Result<SessionProfile> {
        let mut profile = self
            .expected
            .as_deref()
            .cloned()
            .unwrap_or_else(|| SessionProfile::new("", "", ""));
        profile.name = self.name.trim().to_owned();
        profile.group_name = self.group.clone();
        if let Some(direct) = &self.direct {
            profile.connection = direct.connection()?;
            profile.validate()?;
            return Ok(profile);
        }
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
                    || (editor.auth == Auth::Password && !editor.password.is_empty())
                    || (!endpoint_changed && !user_changed && auth == ssh.auth),
                "Remove or replace the saved password before changing the SSH endpoint, username, or authentication."
            );
            if endpoint_changed {
                ssh.host_key_fingerprint = None;
                ssh.forwarding_history.clear();
            }
            if editor.host_key_edited {
                ssh.host_key_fingerprint = profile_fingerprint(&editor.host_key)?;
            }
            if editor.clear_password {
                ssh.credential_storage = None;
                ssh.credential_vault_key_saved = false;
            }
            ssh.host = host.to_owned();
            ssh.port = port;
            ssh.username = username.to_owned();
            ssh.auth = auth;
            ssh.x11_forwarding = editor.x11_forwarding;
            ssh.forward_agent = editor.forward_agent;
            ssh.sftp_remote_path = editor.sftp.remote_path.trim().to_owned();
            ssh.sftp_local_path = editor.sftp.local_path.trim().to_owned();
            ssh.sftp_transfer_policy = editor.sftp.limits.filter(|_| editor.sftp.use_custom_limits);
            if endpoint_changed || user_changed {
                profile.detected_system = None;
            }
        }
        profile.validate()?;
        Ok(profile)
    }
}

fn profile_fingerprint(text: &str) -> Result<Option<String>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let digest = text
        .strip_prefix("SHA256:")
        .context("Enter a SHA256: host-key fingerprint")?;
    ensure!(
        digest.len() == 43
            && STANDARD_NO_PAD
                .decode(digest)
                .is_ok_and(|bytes| bytes.len() == 32),
        "Enter a valid SHA256: host-key fingerprint"
    );
    Ok(Some(text.to_owned()))
}

impl SftpEditor {
    fn fields(
        &mut self,
        ui: &mut egui::Ui,
        locale: &crate::egui_preview::i18n::Localizer,
        default_limits: SftpTransferPolicy,
    ) {
        const PATH_CHAR_LIMIT: usize = 4096;

        ui.separator();
        ui.label(egui::RichText::new(locale.text("saved-sftp-directories")).strong());
        ui.label(
            egui::RichText::new(locale.description("saved-sftp-directories"))
                .small()
                .weak(),
        );
        field(
            ui,
            &locale.text("saved-sftp-remote-directory"),
            &mut self.remote_path,
            PATH_CHAR_LIMIT,
        );
        field(
            ui,
            &locale.text("saved-sftp-local-directory"),
            &mut self.local_path,
            PATH_CHAR_LIMIT,
        );

        ui.separator();
        ui.label(egui::RichText::new(locale.text("saved-sftp-limits")).strong());
        ui.checkbox(
            &mut self.use_custom_limits,
            locale.text("saved-sftp-custom-limits"),
        );
        let mut limits = self
            .limits
            .filter(|_| self.use_custom_limits)
            .unwrap_or(default_limits);
        ui.add_enabled_ui(self.use_custom_limits, |ui| {
            let bandwidth = ui.label(locale.text("settings-bandwidth-limit"));
            ui.add(
                egui::DragValue::new(&mut limits.rate_limit_mib_per_second)
                    .range(0..=MAX_SFTP_RATE_LIMIT_MIB_PER_SECOND),
            )
            .labelled_by(bandwidth.id)
            .on_hover_text(locale.description("settings-bandwidth-limit"));

            let transfers = ui.label(locale.text("settings-per-tab-transfers"));
            ui.add(
                egui::DragValue::new(&mut limits.per_tab_transfers)
                    .range(MIN_SFTP_PER_TAB_TRANSFERS..=MAX_SFTP_PER_TAB_TRANSFERS),
            )
            .labelled_by(transfers.id)
            .on_hover_text(locale.description("settings-per-tab-transfers"));
        });
        if self.use_custom_limits {
            self.limits = Some(limits);
        }
    }
}

fn x11_message(mode: X11ForwardingMode) -> &'static str {
    match mode {
        X11ForwardingMode::Off => "saved-x11-off",
        X11ForwardingMode::Untrusted => "saved-x11-untrusted",
        X11ForwardingMode::Trusted => "saved-x11-trusted",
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
        ssh.forward_agent = true;
        ssh.x11_forwarding = X11ForwardingMode::Trusted;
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

    #[test]
    fn sftp_profile_edits_round_trip_and_can_return_to_defaults() {
        use crate::egui_preview::saved_sessions::Operation;
        use axssh_config::config::{ConfigStore, SessionStore};

        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path().join("sessions.json"));
        let mut profile = SessionProfile::new("Database", "db.example.test", "alice");
        let persisted = profile.ssh_mut().unwrap();
        let previous_limits = SftpTransferPolicy::normalized(4, 16);
        persisted.sftp_remote_path = "/srv/reports".into();
        persisted.sftp_local_path = dir.path().to_string_lossy().into_owned();
        persisted.sftp_transfer_policy = Some(previous_limits);
        let mut initial = SessionStore::default();
        initial.upsert(profile.clone());
        store.save(&initial).unwrap();

        let save = |editor: &ProfileEditor| {
            let updated = editor.profile().unwrap();
            Operation::SaveServer {
                expected: editor.expected.clone(),
                profile: Box::new(updated),
                password: None,
                connect: false,
            }
            .execute(&store)
            .unwrap();
            store.load().unwrap().sessions.remove(0)
        };

        let mut editor = ProfileEditor::edit(&profile);
        let sftp = &mut editor.ssh.as_mut().unwrap().sftp;
        assert_eq!(sftp.remote_path, "/srv/reports");
        assert_eq!(sftp.local_path, dir.path().to_string_lossy());
        assert_eq!(sftp.limits, Some(previous_limits));
        assert!(sftp.use_custom_limits);
        sftp.remote_path = " ~/incoming files ".into();
        let local = dir.path().join("new local");
        sftp.local_path = format!(" {} ", local.display());
        let limits = SftpTransferPolicy::normalized(3, 8);
        sftp.limits = Some(limits);

        let updated = save(&editor);
        let ssh = updated.ssh().unwrap();
        assert_eq!(ssh.sftp_remote_path, "~/incoming files");
        assert_eq!(ssh.sftp_local_path, local.to_string_lossy());
        assert_eq!(ssh.sftp_transfer_policy, Some(limits));

        let mut editor = ProfileEditor::edit(&updated);
        let sftp = &mut editor.ssh.as_mut().unwrap().sftp;
        sftp.remote_path.clear();
        sftp.local_path.clear();
        sftp.use_custom_limits = false;
        let reset = save(&editor);
        let ssh = reset.ssh().unwrap();
        assert!(ssh.sftp_remote_path.is_empty());
        assert!(ssh.sftp_local_path.is_empty());
        assert_eq!(ssh.sftp_transfer_policy, None);
    }
}
