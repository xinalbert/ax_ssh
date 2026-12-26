use std::{path::PathBuf, sync::Arc};

use axssh_config::config::{
    AuthMethod, CredentialStorage, SessionProfile, SftpTransferPolicy, X11ForwardingMode,
    X11Settings,
};
use axssh_core::terminal_dimensions::TerminalSize;
use axssh_transport::sftp::{SftpBrowserEvent, SftpRecovery};
use axssh_transport::ssh::{
    HostKeyProbe, SshSessionEvent, SshSessionHandle, TrustDecision, probe_host_key,
};
use tokio::sync::{Semaphore, mpsc, watch};

use super::super::system_detection::Probe;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::credential_reads::{
    load_system_password, load_vault_password, load_vault_unlock_password,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::egui_preview) enum SecretKind {
    Password,
    VaultPassword,
    Passphrase,
}

#[derive(Clone)]
pub(in crate::egui_preview) enum ChallengeKind {
    HostKey(String),
    Secret {
        kind: SecretKind,
        message_id: &'static str,
    },
}

#[derive(Clone)]
pub(in crate::egui_preview) struct Challenge {
    pub(in crate::egui_preview) id: u64,
    pub(in crate::egui_preview) kind: ChallengeKind,
}

#[derive(Clone)]
pub(in crate::egui_preview) enum Status {
    Working(&'static str),
    Challenge(Challenge),
    Done,
}

pub(in crate::egui_preview) enum Decision {
    ConfirmHost,
    Secret(Zeroizing<String>),
    UseServerPassword,
    Cancel,
}

struct Response {
    id: u64,
    decision: Decision,
}

pub(in crate::egui_preview) struct ConnectionUi {
    pub(in crate::egui_preview) status: watch::Receiver<Status>,
    pub(in crate::egui_preview) endpoint: String,
    responses: mpsc::Sender<Response>,
}

impl ConnectionUi {
    pub(in crate::egui_preview) fn respond(&self, id: u64, decision: Decision) {
        // Closing or advancing a tab can retire the channel while a frame was being drawn.
        let _stale_or_already_submitted = self.responses.try_send(Response { id, decision });
    }
}

pub(in crate::egui_preview) struct Job {
    profile: SessionProfile,
    credential_access: Arc<Semaphore>,
    status: watch::Sender<Status>,
    responses: mpsc::Receiver<Response>,
    challenge_id: u64,
    pub(in crate::egui_preview) system_probe: Option<Probe>,
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::egui_preview) struct Endpoint {
    pub(in crate::egui_preview) host: String,
    port: u16,
    username: String,
}

impl Endpoint {
    pub(in crate::egui_preview) fn from_profile(profile: &SessionProfile) -> Option<Self> {
        let ssh = profile.ssh()?;
        Some(Self {
            host: ssh.host.clone(),
            port: ssh.port,
            username: ssh.username.clone(),
        })
    }

    pub(in crate::egui_preview) fn matches(&self, profile: &SessionProfile) -> bool {
        profile.ssh().is_some_and(|ssh| {
            self.host == ssh.host && self.port == ssh.port && self.username == ssh.username
        })
    }
}

pub(in crate::egui_preview) fn prepare(
    profile: SessionProfile,
    credential_access: Arc<Semaphore>,
) -> Option<(Job, ConnectionUi)> {
    let config = profile.ssh()?;
    let endpoint = if config.host.contains(':') {
        format!("{}@[{}]:{}", config.username, config.host, config.port)
    } else {
        format!("{}@{}:{}", config.username, config.host, config.port)
    };
    let (status, observed) = watch::channel(Status::Working("ssh-check-host-key"));
    let (respond, responses) = mpsc::channel(1);
    Some((
        Job {
            profile,
            credential_access,
            status,
            responses,
            challenge_id: 0,
            system_probe: None,
        },
        ConnectionUi {
            status: observed,
            endpoint,
            responses: respond,
        },
    ))
}

pub(in crate::egui_preview) enum Target {
    Terminal {
        size: TerminalSize,
        x11: X11Settings,
    },
    Sftp {
        policy: SftpTransferPolicy,
        recovery_root: Option<PathBuf>,
    },
}

pub(in crate::egui_preview) struct Connection {
    pub(in crate::egui_preview) worker: SshSessionHandle,
    pub(in crate::egui_preview) events: mpsc::Receiver<SshSessionEvent>,
    pub(in crate::egui_preview) sftp_home: String,
    pub(in crate::egui_preview) initial_directory: Option<SftpBrowserEvent>,
    pub(in crate::egui_preview) recoveries: Vec<SftpRecovery>,
    pub(in crate::egui_preview) system_probe: Option<Probe>,
}

pub(in crate::egui_preview) struct ConnectError {
    pub(in crate::egui_preview) message: String,
    pub(super) retryable: bool,
}

impl From<String> for ConnectError {
    fn from(message: String) -> Self {
        Self {
            message,
            retryable: false,
        }
    }
}

impl From<&str> for ConnectError {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

impl Job {
    pub(in crate::egui_preview) fn profile_id(&self) -> Uuid {
        self.profile.id
    }

    pub(super) fn endpoint(&self) -> Option<Endpoint> {
        Endpoint::from_profile(&self.profile)
    }

    pub(in crate::egui_preview) fn matches_saved_profile(&self, profile: &SessionProfile) -> bool {
        profile.ssh() == self.profile.ssh()
    }

    pub(super) fn enabled_forwards(&self) -> Vec<axssh_transport::ssh::ForwardRule> {
        self.profile
            .ssh()
            .into_iter()
            .flat_map(|config| &config.forwarding_history)
            .filter(|preset| preset.enabled)
            .filter_map(
                |preset| match crate::forwarding_rules::parse_forwarding_preset(preset) {
                    Ok(rule) => Some(rule),
                    Err(_) => {
                        tracing::warn!("could not validate a saved SSH forward");
                        None
                    }
                },
            )
            .collect()
    }

    pub(in crate::egui_preview) async fn connect<T>(
        &mut self,
        target: Target,
        lifetime: &watch::Sender<T>,
        wake_ui: &impl Fn(),
    ) -> Result<Connection, ConnectError> {
        self.publish(Status::Working("ssh-check-host-key"), wake_ui);
        let result = self.connect_inner(target, lifetime, wake_ui).await;
        self.publish(Status::Done, wake_ui);
        result
    }

    async fn connect_inner<T>(
        &mut self,
        target: Target,
        lifetime: &watch::Sender<T>,
        wake_ui: &impl Fn(),
    ) -> Result<Connection, ConnectError> {
        let probe = tokio::select! {
            _ = lifetime.closed() => return Err("Connection cancelled.".into()),
            result = probe_host_key(&self.profile) => result.map_err(|error| ConnectError {
                message: format!("Host-key check failed: {error}"),
                retryable: true,
            })?,
        };
        let config = self.profile.ssh().ok_or("An SSH profile is required.")?;
        let pin = config.host_key_fingerprint.as_deref();
        let trust = classify_host(&probe, pin)?;
        if trust == HostTrust::ConfirmOnce {
            let choice = self
                .ask(
                    ChallengeKind::HostKey(probe.fingerprint.clone()),
                    lifetime,
                    wake_ui,
                )
                .await;
            if !matches!(choice, Some(Decision::ConfirmHost)) {
                return Err("Connection cancelled.".into());
            }
        }

        // The pin accepted in the connection prompt belongs to this attempt.
        // A reconnect starts again with the original saved trust settings.
        let mut profile = self.profile.clone();
        let config = profile.ssh_mut().ok_or("An SSH profile is required.")?;
        if trust == HostTrust::ConfirmOnce {
            // Use the exact confirmed fingerprint in the worker's normal handshake check.
            config.host_key_fingerprint = Some(probe.fingerprint);
        }
        let recovery_directory = if let Target::Sftp { recovery_root, .. } = &target {
            config.x11_forwarding = X11ForwardingMode::Off;
            config.forward_agent = false;
            // Transport binds each checkpoint to the final authenticated host key.
            recovery_root.clone()
        } else {
            None
        };
        let auth = config.auth.clone();
        let storage = config.credential_storage;
        let saved_unlock = config.credential_vault_key_saved;
        let mut secret = if auth == AuthMethod::Password {
            self.password(storage, saved_unlock, lifetime, wake_ui)
                .await?
        } else {
            Zeroizing::new(String::new())
        };

        loop {
            if lifetime.is_closed() {
                return Err("Connection cancelled.".into());
            }
            self.publish(Status::Working("ssh-connecting"), wake_ui);
            let runtime = tokio::runtime::Handle::current();
            let id = Uuid::new_v4();
            let (worker, mut events) = match &target {
                Target::Terminal { size, x11 } => SshSessionHandle::spawn_with_terminal_settings(
                    &runtime,
                    id,
                    profile.clone(),
                    secret,
                    size.columns(),
                    size.rows(),
                    axssh_transport::ssh::SshTerminalSettings {
                        program: axssh_transport::TerminalProgram::AxSsh,
                        x11: x11.clone(),
                        ..Default::default()
                    },
                ),
                Target::Sftp { policy, .. } => SshSessionHandle::spawn_sftp_with_recovery(
                    &runtime,
                    id,
                    profile.clone(),
                    secret,
                    *policy,
                    recovery_directory.clone(),
                ),
            };
            let outcome = tokio::select! {
                _ = lifetime.closed() => Arrival::Failed("Connection cancelled.".into()),
                outcome = await_ready(&mut events, &target) => outcome,
            };
            if let Arrival::Connected {
                sftp_home,
                initial_directory,
                recoveries,
            } = outcome
            {
                let mut system_probe = self.system_probe.take();
                if system_probe.is_some()
                    && let Err(error) = worker.request_system_release()
                {
                    tracing::debug!(%error, "could not queue SSH system release probe");
                    system_probe = None;
                }
                return Ok(Connection {
                    worker,
                    events,
                    sftp_home,
                    initial_directory,
                    recoveries,
                    system_probe,
                });
            }
            drop(events);
            if let Err(error) = worker.shutdown().await {
                tracing::warn!(%error, "egui preview could not finish SSH attempt shutdown");
            }
            let (kind, message) = match outcome {
                Arrival::PasswordRejected if auth == AuthMethod::Password => {
                    (SecretKind::Password, "ssh-rejected-password")
                }
                Arrival::PrivateKeyFailed if matches!(auth, AuthMethod::PrivateKey { .. }) => {
                    (SecretKind::Passphrase, "ssh-read-key-failed")
                }
                Arrival::Failed(message) => return Err(message.into()),
                Arrival::Unavailable(message) => {
                    return Err(ConnectError {
                        message,
                        retryable: true,
                    });
                }
                _ => return Err("The server rejected SSH authentication.".into()),
            };
            secret = self.ask_secret(kind, message, lifetime, wake_ui).await?;
        }
    }

    async fn password<T>(
        &mut self,
        storage: Option<CredentialStorage>,
        saved_unlock: bool,
        lifetime: &watch::Sender<T>,
        wake_ui: &impl Fn(),
    ) -> Result<Zeroizing<String>, String> {
        let unlock = if storage == Some(CredentialStorage::EncryptedVault) && !saved_unlock {
            match self
                .ask(
                    ChallengeKind::Secret {
                        kind: SecretKind::VaultPassword,
                        message_id: "ssh-enter-vault-password",
                    },
                    lifetime,
                    wake_ui,
                )
                .await
            {
                Some(Decision::Secret(secret)) => Some(secret),
                Some(Decision::UseServerPassword) => {
                    return self
                        .ask_secret(
                            SecretKind::Password,
                            "ssh-enter-password",
                            lifetime,
                            wake_ui,
                        )
                        .await;
                }
                _ => return Err("Connection cancelled.".into()),
            }
        } else {
            None
        };
        let message = if let Some(storage) = storage {
            self.publish(Status::Working("ssh-reading-password"), wake_ui);
            let access = self.credential_access.clone();
            let _permit = tokio::select! {
                _ = lifetime.closed() => return Err("Connection cancelled.".into()),
                acquired = access.acquire_owned() => acquired.map_err(|_| "Credential access ended.")?,
            };
            // A running native keyring prompt belongs to the OS and cannot be cancelled by Tokio.
            let result = match storage {
                CredentialStorage::SystemKeyring => load_system_password(self.profile.id).await,
                CredentialStorage::EncryptedVault => {
                    let unlock = match unlock {
                        Some(unlock) => Ok(Some(unlock)),
                        None => load_vault_unlock_password(self.profile.id).await,
                    };
                    if lifetime.is_closed() {
                        return Err("Connection cancelled.".into());
                    }
                    match unlock {
                        Ok(Some(unlock)) => load_vault_password(self.profile.id, unlock).await,
                        other => other,
                    }
                }
            };
            if lifetime.is_closed() {
                return Err("Connection cancelled.".into());
            }
            match result {
                Ok(Some(secret)) => return Ok(secret),
                Ok(None) => "ssh-no-saved-password",
                Err(_) => "ssh-saved-password-unavailable",
            }
        } else {
            "ssh-enter-connection-password"
        };
        self.ask_secret(SecretKind::Password, message, lifetime, wake_ui)
            .await
    }

    async fn ask_secret<T>(
        &mut self,
        kind: SecretKind,
        message_id: &'static str,
        lifetime: &watch::Sender<T>,
        wake_ui: &impl Fn(),
    ) -> Result<Zeroizing<String>, String> {
        match self
            .ask(
                ChallengeKind::Secret { kind, message_id },
                lifetime,
                wake_ui,
            )
            .await
        {
            Some(Decision::Secret(secret)) => Ok(secret),
            _ => Err("Connection cancelled.".into()),
        }
    }

    async fn ask<T>(
        &mut self,
        kind: ChallengeKind,
        lifetime: &watch::Sender<T>,
        wake_ui: &impl Fn(),
    ) -> Option<Decision> {
        self.challenge_id = self.challenge_id.wrapping_add(1);
        let id = self.challenge_id;
        self.publish(Status::Challenge(Challenge { id, kind }), wake_ui);
        loop {
            let response = tokio::select! {
                _ = lifetime.closed() => return None,
                response = self.responses.recv() => response?,
            };
            if response.id == id {
                return Some(response.decision);
            }
        }
    }

    fn publish(&self, status: Status, wake_ui: &impl Fn()) {
        self.status.send_replace(status);
        wake_ui();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostTrust {
    Known,
    ConfirmOnce,
}

fn classify_host(probe: &HostKeyProbe, saved: Option<&str>) -> Result<HostTrust, String> {
    if probe.decision == TrustDecision::Revoked {
        return Err("The SSH host key is revoked.".into());
    }
    if probe.decision == TrustDecision::Changed || saved.is_some_and(|key| key != probe.fingerprint)
    {
        return Err(format!(
            "SSH host key differs from the trusted record. Observed {}.",
            probe.fingerprint
        ));
    }
    if saved.is_some() || probe.decision == TrustDecision::Trusted {
        Ok(HostTrust::Known)
    } else {
        Ok(HostTrust::ConfirmOnce)
    }
}

enum Arrival {
    Connected {
        sftp_home: String,
        initial_directory: Option<SftpBrowserEvent>,
        recoveries: Vec<SftpRecovery>,
    },
    PasswordRejected,
    PrivateKeyFailed,
    Failed(String),
    Unavailable(String),
}

async fn await_ready(events: &mut mpsc::Receiver<SshSessionEvent>, target: &Target) -> Arrival {
    let mut sftp_home = String::new();
    let mut initial_directory = None;
    let mut recoveries = Vec::new();
    while let Some(event) = events.recv().await {
        match event {
            SshSessionEvent::Connected => {
                return Arrival::Connected {
                    sftp_home,
                    initial_directory,
                    recoveries,
                };
            }
            SshSessionEvent::Sftp(SftpBrowserEvent::Opened { home })
                if matches!(target, Target::Sftp { .. }) =>
            {
                sftp_home = home;
            }
            // The SFTP worker publishes its first page before Connected.
            SshSessionEvent::Sftp(
                event @ SftpBrowserEvent::DirectoryPage {
                    request_id: None,
                    append: false,
                    ..
                },
            ) if matches!(target, Target::Sftp { .. }) => initial_directory = Some(event),
            SshSessionEvent::SftpRecovery(records) if matches!(target, Target::Sftp { .. }) => {
                recoveries = records
            }
            SshSessionEvent::AuthenticationFailed => return Arrival::PasswordRejected,
            SshSessionEvent::PrivateKeyFailed(_) => return Arrival::PrivateKeyFailed,
            SshSessionEvent::HostKeyRejected { actual, .. } => {
                return Arrival::Failed(format!(
                    "SSH host key was rejected by the connection check. Observed {actual}."
                ));
            }
            SshSessionEvent::HostKeyRevoked { .. } => {
                return Arrival::Failed("The SSH host key is revoked.".into());
            }
            SshSessionEvent::Failed(reason) => return Arrival::Unavailable(reason),
            SshSessionEvent::Disconnected | SshSessionEvent::ShellExited => break,
            _ => {}
        }
    }
    let service = match target {
        Target::Terminal { .. } => "the terminal",
        Target::Sftp { .. } => "SFTP",
    };
    Arrival::Unavailable(format!("SSH disconnected before starting {service}."))
}

#[cfg(test)]
mod tests;
