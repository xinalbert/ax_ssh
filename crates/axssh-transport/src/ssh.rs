//! russh transport, trust policy, authentication, and worker lifetime.

use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use russh::client;
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate};
use russh::{Channel, ChannelMsg, ChannelOpenFailure, ChannelStream, Pty};
use tokio::net::TcpStream;
use tokio::time::{Duration, timeout};
use tracing::{debug, info, warn};
use zeroize::Zeroizing;

use axssh_config::config::{AuthMethod, SessionProfile};

pub use self::forwarding::{ForwardListener, ForwardRule, ForwardTarget};
pub use self::known_hosts::TrustDecision;
pub use self::private_keys::discover_private_keys;
pub use self::worker::{
    SftpDownloadSubmitter, SftpSubmissionError, SftpUploadSubmitter, SshSessionEvent,
    SshSessionHandle, SshTerminalSettings, SshTool, SshToolResult,
};

/// Startup and final results for a worker-owned remote audio channel.
pub struct MicrophoneRequest {
    pub ready: tokio::sync::oneshot::Receiver<Result<String>>,
    pub finished: tokio::sync::oneshot::Receiver<Result<()>>,
}

pub fn append_confirmed_known_host(host: &str, port: u16, public_key: &str) -> Result<()> {
    known_hosts::Snapshot::append_confirmed_openssh(
        known_hosts::default_path()?,
        host,
        port,
        public_key,
    )
}

pub fn replace_confirmed_known_host(host: &str, port: u16, public_key: &str) -> Result<()> {
    known_hosts::Snapshot::replace_confirmed_openssh(
        known_hosts::default_path()?,
        host,
        port,
        public_key,
    )
}

pub fn remove_known_host(host: &str, port: u16, fingerprint: &str) -> Result<bool> {
    known_hosts::Snapshot::remove_key(known_hosts::default_path()?, host, port, fingerprint)
}

mod agent_forwarding;
mod forwarding;
mod known_hosts;
mod private_keys;
mod sftp_stream;
mod system_release;
mod worker;
mod x11;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const AUTH_TIMEOUT: Duration = Duration::from_secs(30);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(20);
const INACTIVITY_TIMEOUT: Duration = Duration::from_secs(90);
const KEEPALIVE_MAX: usize = 3;
const MAX_SSH_AGENT_IDENTITIES: usize = 5;

const INTERACTIVE_TERMINAL_MODES: &[(Pty, u32)] = &[(Pty::OPOST, 1), (Pty::ONLCR, 1)];

type RuntimeAgentClient = AgentClient<Box<dyn AgentStream + Send + Unpin>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SshEvent {
    Output(Vec<u8>),
    ShellExited,
    Disconnected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SshError {
    AuthenticationFailed,
    PrivateKeyLoad(String),
    SshAgentUnavailable,
    SshAgentTimedOut,
    SshAgentNoIdentities,
    SshAgentOperationFailed,
    HostKeyRejected {
        expected: Option<String>,
        actual: String,
        public_key: Option<String>,
    },
    HostKeyRevoked {
        actual: String,
        public_key: Option<String>,
    },
}

impl std::fmt::Display for SshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AuthenticationFailed => write!(f, "SSH authentication failed"),
            Self::PrivateKeyLoad(message) => write!(f, "failed to load private key: {message}"),
            Self::SshAgentUnavailable => write!(f, "SSH agent is unavailable"),
            Self::SshAgentTimedOut => write!(f, "SSH agent authentication timed out"),
            Self::SshAgentNoIdentities => write!(f, "SSH agent has no identities"),
            Self::SshAgentOperationFailed => {
                write!(f, "SSH agent could not complete authentication")
            }
            Self::HostKeyRejected {
                expected: Some(expected),
                actual,
                ..
            } => write!(
                f,
                "SSH host key mismatch: expected {expected}, received {actual}"
            ),
            Self::HostKeyRejected {
                expected: None,
                actual,
                ..
            } => write!(f, "SSH host key is not trusted: received {actual}"),
            Self::HostKeyRevoked { actual, .. } => {
                write!(f, "SSH host key is revoked: received {actual}")
            }
        }
    }
}

impl std::error::Error for SshError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostKeyObservationDecision {
    Unknown,
    Trusted,
    Changed,
    Revoked,
}

#[derive(Clone, Default)]
struct FingerprintObservation {
    fingerprint: Arc<Mutex<Option<String>>>,
    public_key: Arc<Mutex<Option<String>>>,
    decision: Arc<Mutex<Option<HostKeyObservationDecision>>>,
    accepted: Arc<Mutex<Option<bool>>>,
}

impl FingerprintObservation {
    fn record(&self, fingerprint: String) -> Result<()> {
        let mut observed = self
            .fingerprint
            .lock()
            .map_err(|_| anyhow::anyhow!("host-key observation lock poisoned"))?;
        *observed = Some(fingerprint);
        Ok(())
    }

    fn record_public_key(&self, key: String) -> Result<()> {
        let mut observed = self
            .public_key
            .lock()
            .map_err(|_| anyhow::anyhow!("host-key observation lock poisoned"))?;
        *observed = Some(key);
        Ok(())
    }

    fn get_public_key(&self) -> Result<Option<String>> {
        self.public_key
            .lock()
            .map(|key| key.clone())
            .map_err(|_| anyhow::anyhow!("host-key observation lock poisoned"))
    }

    fn record_decision(&self, decision: HostKeyObservationDecision) -> Result<()> {
        let mut observed = self
            .decision
            .lock()
            .map_err(|_| anyhow::anyhow!("host-key observation lock poisoned"))?;
        *observed = Some(decision);
        Ok(())
    }

    fn get_decision(&self) -> Result<Option<HostKeyObservationDecision>> {
        self.decision
            .lock()
            .map(|decision| *decision)
            .map_err(|_| anyhow::anyhow!("host-key observation lock poisoned"))
    }

    fn record_accepted(&self, accepted: bool) -> Result<()> {
        let mut observed = self
            .accepted
            .lock()
            .map_err(|_| anyhow::anyhow!("host-key observation lock poisoned"))?;
        *observed = Some(accepted);
        Ok(())
    }

    fn was_accepted(&self) -> Result<Option<bool>> {
        self.accepted
            .lock()
            .map(|accepted| *accepted)
            .map_err(|_| anyhow::anyhow!("host-key observation lock poisoned"))
    }

    fn get(&self) -> Result<Option<String>> {
        self.fingerprint
            .lock()
            .map(|observed| observed.clone())
            .map_err(|_| anyhow::anyhow!("host-key observation lock poisoned"))
    }
}

struct ClientHandler {
    expected_fingerprint: Option<String>,
    known_hosts: known_hosts::Snapshot,
    host: String,
    port: u16,
    observation: FingerprintObservation,
    x11_dispatcher: Option<x11::X11Dispatcher>,
    agent_dispatcher: agent_forwarding::Dispatcher,
    remote_forwarding: forwarding::RemoteDispatcher,
    worker_span: tracing::Span,
}

impl ClientHandler {
    fn new(
        expected_fingerprint: Option<String>,
        known_hosts: known_hosts::Snapshot,
        host: String,
        port: u16,
        observation: FingerprintObservation,
        x11_dispatcher: Option<x11::X11Dispatcher>,
    ) -> Self {
        Self {
            expected_fingerprint,
            known_hosts,
            host,
            port,
            observation,
            x11_dispatcher,
            agent_dispatcher: agent_forwarding::Dispatcher::default(),
            remote_forwarding: forwarding::RemoteDispatcher::default(),
            worker_span: tracing::Span::current(),
        }
    }
}

impl client::Handler for ClientHandler {
    type Error = anyhow::Error;

    async fn channel_failure(
        &mut self,
        channel: russh::ChannelId,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        warn!(parent: &self.worker_span, %channel, "SSH server rejected a channel request");
        Ok(())
    }

    async fn channel_open_failure(
        &mut self,
        channel: russh::ChannelId,
        reason: ChannelOpenFailure,
        description: &str,
        _: &str,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        warn!(
            parent: &self.worker_span,
            %channel,
            reason_code = reason.code(),
            description = ?worker::bounded_text(description),
            "SSH server rejected channel opening"
        );
        Ok(())
    }

    async fn exit_status(
        &mut self,
        channel: russh::ChannelId,
        exit_status: u32,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        if exit_status != 0 {
            warn!(parent: &self.worker_span, %channel, %exit_status, "SSH remote channel process exited unsuccessfully");
        }
        Ok(())
    }

    async fn exit_signal(
        &mut self,
        channel: russh::ChannelId,
        signal_name: russh::Sig,
        core_dumped: bool,
        error_message: &str,
        _: &str,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        warn!(
            parent: &self.worker_span,
            %channel, ?signal_name, %core_dumped,
            message = ?worker::bounded_text(error_message),
            "SSH remote channel process exited after a signal"
        );
        Ok(())
    }

    async fn disconnected(
        &mut self,
        reason: client::DisconnectReason<Self::Error>,
    ) -> Result<(), Self::Error> {
        match reason {
            client::DisconnectReason::ReceivedDisconnect(info) => {
                warn!(
                    parent: &self.worker_span,
                    host = %self.host,
                    port = self.port,
                    reason_code = ?info.reason_code,
                    message = ?worker::bounded_text(&info.message),
                    "SSH transport received a server disconnect"
                );
                Ok(())
            }
            client::DisconnectReason::Error(error) => {
                if matches!(
                    error.downcast_ref::<russh::Error>(),
                    Some(russh::Error::Disconnect)
                ) {
                    // russh also returns Disconnect after our own disconnect request.
                    info!(parent: &self.worker_span, "SSH transport task ended");
                } else {
                    warn!(
                        parent: &self.worker_span,
                        host = %self.host,
                        port = self.port,
                        error = %worker::bounded_error_message(&error),
                        "SSH transport ended with an error"
                    );
                }
                // Preserve russh's default error propagation to its join handle.
                Err(error)
            }
        }
    }

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let server_public_key = match server_public_key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key,
            PublicKeyOrCertificate::Certificate(_) => {
                // The profile and known_hosts trust stores are keyed by a
                // concrete host public key. Do not turn a certificate into
                // its embedded key: that would silently broaden the trust
                // policy without certificate-authority validation.
                self.observation.record_accepted(false)?;
                warn!("SSH host certificates are not trusted by this profile");
                return Ok(false);
            }
        };
        let actual = server_public_key
            .fingerprint(russh::keys::HashAlg::Sha256)
            .to_string();
        self.observation.record(actual.clone())?;
        self.observation
            .record_public_key(server_public_key.to_openssh()?)?;
        let decision = self
            .known_hosts
            .decision(&self.host, self.port, server_public_key);
        self.observation.record_decision(match decision {
            known_hosts::TrustDecision::Unknown => HostKeyObservationDecision::Unknown,
            known_hosts::TrustDecision::Trusted => HostKeyObservationDecision::Trusted,
            known_hosts::TrustDecision::Changed => HostKeyObservationDecision::Changed,
            known_hosts::TrustDecision::Revoked => HostKeyObservationDecision::Revoked,
        })?;
        if decision == known_hosts::TrustDecision::Revoked {
            self.observation.record_accepted(false)?;
            warn!(fingerprint = %actual, "SSH host key is revoked");
            return Ok(false);
        }
        let expected_matches =
            fingerprint_is_trusted(self.expected_fingerprint.as_deref(), &actual);
        if self.expected_fingerprint.is_some() {
            let accepted = expected_matches && decision != known_hosts::TrustDecision::Changed;
            self.observation.record_accepted(accepted)?;
            return Ok(accepted);
        }
        let trusted = matches!(decision, known_hosts::TrustDecision::Trusted);
        self.observation.record_accepted(trusted)?;
        if trusted {
            debug!(fingerprint = %actual, "SSH host key accepted");
        } else {
            warn!(
                expected = ?self.expected_fingerprint,
                fingerprint = %actual,
                "SSH host key rejected before authentication"
            );
        }
        Ok(trusted)
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<client::Msg>,
        address: &str,
        port: u32,
        origin: &str,
        _: u32,
        reply: client::ChannelOpenHandle,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        self.remote_forwarding
            .incoming_tcp(address, port, origin, channel, reply)
            .await;
        Ok(())
    }

    async fn server_channel_open_forwarded_streamlocal(
        &mut self,
        channel: Channel<client::Msg>,
        path: &str,
        reply: client::ChannelOpenHandle,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        self.remote_forwarding
            .incoming(ForwardListener::UnixSocket(path.to_owned()), channel, reply)
            .await;
        Ok(())
    }

    async fn server_channel_open_agent_forward(
        &mut self,
        channel: Channel<client::Msg>,
        reply: client::ChannelOpenHandle,
        _: &mut client::Session,
    ) -> Result<(), Self::Error> {
        self.agent_dispatcher.dispatch(channel, reply).await;
        Ok(())
    }

    fn server_channel_open_x11(
        &mut self,
        channel: Channel<client::Msg>,
        _originator_address: &str,
        _originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send {
        let dispatcher = self.x11_dispatcher.clone();
        async move {
            match dispatcher {
                Some(dispatcher) => dispatcher.dispatch(channel, reply).await,
                None => {
                    reply
                        .reject(ChannelOpenFailure::AdministrativelyProhibited)
                        .await;
                }
            }
            Ok(())
        }
    }
}

fn fingerprint_is_trusted(expected: Option<&str>, actual: &str) -> bool {
    expected.is_some_and(|expected| expected == actual)
}

fn client_config() -> Arc<client::Config> {
    Arc::new(client::Config {
        inactivity_timeout: Some(INACTIVITY_TIMEOUT),
        keepalive_interval: Some(KEEPALIVE_INTERVAL),
        keepalive_max: KEEPALIVE_MAX,
        // Interactive terminal input is usually only a few bytes. Send it
        // immediately instead of waiting for Nagle aggregation.
        nodelay: true,
        ..client::Config::default()
    })
}

#[derive(Default)]
struct ForwardingDispatchers {
    x11: Option<x11::X11Dispatcher>,
    agent: agent_forwarding::Dispatcher,
    remote: forwarding::RemoteDispatcher,
}

async fn connect_transport(
    profile: &SessionProfile,
    expected_fingerprint: Option<String>,
    observation: FingerprintObservation,
    dispatchers: ForwardingDispatchers,
) -> Result<client::Handle<ClientHandler>> {
    let ssh = profile
        .ssh()
        .context("SSH transport requires an SSH session profile")?;
    let known_hosts = match known_hosts::Snapshot::load_default() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            warn!(%error, "unable to read system known_hosts; retaining profile-only trust");
            known_hosts::Snapshot::default()
        }
    };
    let mut handler = ClientHandler::new(
        expected_fingerprint.clone(),
        known_hosts.clone(),
        ssh.host.clone(),
        ssh.port,
        observation.clone(),
        dispatchers.x11,
    );
    handler.agent_dispatcher = dispatchers.agent;
    handler.remote_forwarding = dispatchers.remote;
    // Keep TCP setup separate from russh's banner/KEX handshake.  Apart from
    // making Windows failures actionable, this prevents a refused or filtered
    // socket from being reported as if the server had rejected its host key.
    let socket = timeout(
        CONNECT_TIMEOUT,
        TcpStream::connect((ssh.host.as_str(), ssh.port)),
    )
    .await
    .with_context(|| format!("timed out connecting to {}:{}", ssh.host, ssh.port))?
    .with_context(|| format!("failed to connect to {}:{}", ssh.host, ssh.port))?;
    let config = client_config();
    if config.nodelay && socket.set_nodelay(true).is_err() {
        debug!(host = %ssh.host, port = ssh.port, "failed to enable TCP_NODELAY for SSH socket");
    }
    let result = timeout(
        CONNECT_TIMEOUT,
        client::connect_stream(config, socket, handler),
    )
    .await
    .with_context(|| {
        format!(
            "timed out during SSH banner or key exchange with {}:{}",
            ssh.host, ssh.port
        )
    })?;

    match result {
        Ok(handle) => Ok(handle),
        Err(error) => {
            debug!(
                host = %ssh.host,
                port = ssh.port,
                observed_fingerprint = ?observation.get()?,
                observed_decision = ?observation.get_decision()?,
                host_key_accepted = ?observation.was_accepted()?,
                error = ?error,
                "SSH transport handshake failed"
            );
            if let Some(actual) = observation.get()?
                && matches!(observation.was_accepted()?, Some(false))
            {
                if observation.get_decision()? == Some(HostKeyObservationDecision::Revoked) {
                    return Err(SshError::HostKeyRevoked {
                        actual,
                        public_key: observation.get_public_key()?,
                    }
                    .into());
                }
                return Err(SshError::HostKeyRejected {
                    expected: expected_fingerprint,
                    actual,
                    public_key: observation.get_public_key()?,
                }
                .into());
            }
            let phase = if observation.get()?.is_some() {
                "after the server host-key check"
            } else {
                "before the server presented a host key"
            };
            Err(error).with_context(|| {
                format!(
                    "SSH banner or key exchange with {}:{} ended {phase}",
                    ssh.host, ssh.port
                )
            })
        }
    }
}

#[cfg(unix)]
async fn connect_runtime_agent() -> std::result::Result<RuntimeAgentClient, SshError> {
    AgentClient::connect_env()
        .await
        .map(|agent| agent.dynamic())
        .map_err(|_| SshError::SshAgentUnavailable)
}

#[cfg(windows)]
async fn connect_runtime_agent() -> std::result::Result<RuntimeAgentClient, SshError> {
    const OPENSSH_AGENT_PIPE: &str = r"\\.\pipe\openssh-ssh-agent";

    let pipe = std::env::var_os("SSH_AUTH_SOCK")
        .unwrap_or_else(|| std::ffi::OsString::from(OPENSSH_AGENT_PIPE));
    AgentClient::connect_named_pipe(pipe)
        .await
        .map(|agent| agent.dynamic())
        .map_err(|_| SshError::SshAgentUnavailable)
}

#[cfg(not(any(unix, windows)))]
async fn connect_runtime_agent() -> std::result::Result<RuntimeAgentClient, SshError> {
    Err(SshError::SshAgentUnavailable)
}

const fn ssh_agent_attempt_count(identity_count: usize) -> usize {
    if identity_count < MAX_SSH_AGENT_IDENTITIES {
        identity_count
    } else {
        MAX_SSH_AGENT_IDENTITIES
    }
}

async fn authenticate_agent_identities<S>(
    handle: &mut client::Handle<ClientHandler>,
    username: &str,
    identities: Vec<AgentIdentity>,
    hash_alg: Option<HashAlg>,
    signer: &mut AgentClient<S>,
) -> std::result::Result<bool, SshError>
where
    S: AgentStream + Send + Unpin,
{
    let attempt_count = ssh_agent_attempt_count(identities.len());
    debug!(
        identity_count = identities.len(),
        attempt_count, "attempting bounded SSH agent authentication"
    );
    for identity in identities.into_iter().take(attempt_count) {
        let result = match identity {
            AgentIdentity::PublicKey { key, .. } => {
                handle
                    .authenticate_publickey_with(username, key, hash_alg, signer)
                    .await
            }
            AgentIdentity::Certificate { certificate, .. } => {
                handle
                    .authenticate_certificate_with(username, certificate, hash_alg, signer)
                    .await
            }
        }
        .map_err(|_| SshError::SshAgentOperationFailed)?;
        if result.success() {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn authenticate_with_runtime_agent(
    handle: &mut client::Handle<ClientHandler>,
    username: &str,
) -> std::result::Result<bool, SshError> {
    timeout(AUTH_TIMEOUT, async {
        let mut agent = connect_runtime_agent().await?;
        let identities = agent
            .request_identities()
            .await
            .map_err(|_| SshError::SshAgentOperationFailed)?;
        if identities.is_empty() {
            return Err(SshError::SshAgentNoIdentities);
        }

        let hash_alg = handle
            .best_supported_rsa_hash()
            .await
            .map_err(|_| SshError::SshAgentOperationFailed)?
            .flatten();
        authenticate_agent_identities(handle, username, identities, hash_alg, &mut agent).await
    })
    .await
    .map_err(|_| SshError::SshAgentTimedOut)?
}

/// Reads a host fingerprint while still rejecting the untrusted transport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostKeyProbe {
    pub fingerprint: String,
    pub decision: TrustDecision,
    pub public_key: Option<String>,
}

pub async fn probe_host_key(profile: &SessionProfile) -> Result<HostKeyProbe> {
    profile.validate()?;
    let observation = FingerprintObservation::default();
    let result = connect_transport(profile, None, observation.clone(), Default::default()).await;
    let observed = observation.get()?;

    match (result, observed) {
        (Err(error), Some(fingerprint)) => {
            let decision = match observation.get_decision()? {
                Some(HostKeyObservationDecision::Trusted) => TrustDecision::Trusted,
                Some(HostKeyObservationDecision::Changed) => TrustDecision::Changed,
                Some(HostKeyObservationDecision::Revoked) => TrustDecision::Revoked,
                _ => TrustDecision::Unknown,
            };
            match observation.was_accepted()? {
                Some(false) => {}
                Some(true) => {
                    return Err(error)
                        .context("SSH handshake failed after the server host key was accepted");
                }
                None => {
                    return Err(error)
                        .context("SSH host-key decision failed after observing the server key");
                }
            }
            Ok(HostKeyProbe {
                fingerprint,
                decision,
                public_key: observation.get_public_key()?,
            })
        }
        (Err(error), None) => Err(error),
        (Ok(handle), Some(fingerprint)) => {
            let decision = match observation.get_decision()? {
                Some(HostKeyObservationDecision::Trusted) => TrustDecision::Trusted,
                Some(HostKeyObservationDecision::Changed) => TrustDecision::Changed,
                Some(HostKeyObservationDecision::Revoked) => TrustDecision::Revoked,
                _ => TrustDecision::Unknown,
            };
            if let Err(error) = handle
                .disconnect(
                    russh::Disconnect::ByApplication,
                    "AxSSH host-key probe completed",
                    "",
                )
                .await
            {
                warn!(%error, "failed to close unexpected host-key probe transport");
            }
            Ok(HostKeyProbe {
                fingerprint,
                decision,
                public_key: observation.get_public_key()?,
            })
        }
        (Ok(handle), None) => {
            let _ = handle
                .disconnect(
                    russh::Disconnect::ByApplication,
                    "AxSSH host-key probe completed",
                    "",
                )
                .await;
            anyhow::bail!("host-key probe completed without observing a server key")
        }
    }
}

#[derive(Clone)]
pub struct SshConnection {
    handle: Arc<client::Handle<ClientHandler>>,
    sftp_slots: Arc<tokio::sync::Semaphore>,
    sftp_sessions: crate::sftp::SftpSessionCache,
    sftp_resume_origin: String,
    sftp_resume: Option<crate::sftp::ResumeStore>,
}

impl SshConnection {
    /// Measure a response on the authenticated transport without opening a channel.
    async fn measure_latency(&self) -> Result<std::time::Duration> {
        let started = std::time::Instant::now();
        match self
            .handle
            .send_global_request("keepalive@openssh.com", &[], true)
            .await
        {
            Ok(_) | Err(russh::Error::RequestDenied) => Ok(started.elapsed()),
            Err(error) => Err(error).context("SSH latency request did not receive a response"),
        }
    }

    #[cfg(test)]
    pub(crate) async fn connect(
        profile: &SessionProfile,
        secret: Zeroizing<String>,
    ) -> Result<Self> {
        Self::connect_with_dispatchers(profile, secret, Default::default(), None).await
    }

    async fn connect_with_dispatchers(
        profile: &SessionProfile,
        secret: Zeroizing<String>,
        dispatchers: ForwardingDispatchers,
        known_hosts_to_update: Option<std::path::PathBuf>,
    ) -> Result<Self> {
        profile.validate()?;
        let ssh = profile
            .ssh()
            .context("SSH connection requires an SSH session profile")?;
        info!(
            session_id = %profile.id,
            host = %ssh.host,
            port = ssh.port,
            "starting SSH connection"
        );

        let observation = FingerprintObservation::default();
        let mut handle = connect_transport(
            profile,
            ssh.host_key_fingerprint.clone(),
            observation.clone(),
            dispatchers,
        )
        .await?;

        if let Some(path) = known_hosts_to_update {
            let observed = observation
                .get_public_key()?
                .context("SSH handshake did not provide a host public key")?;
            let key = PublicKey::from_openssh(&observed).context("Invalid SSH host public key")?;
            let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
            anyhow::ensure!(
                fingerprint_is_trusted(ssh.host_key_fingerprint.as_deref(), &fingerprint),
                "Cannot save an unconfirmed SSH host key"
            );
            let host = ssh.host.clone();
            let port = ssh.port;
            // The completed key exchange verified possession of the confirmed key.
            tokio::task::spawn_blocking(move || {
                known_hosts::Snapshot::append_confirmed(path, &host, port, &key)
            })
            .await
            .context("SSH host key save task failed")?
            .context("Unable to save the SSH host key to known_hosts")?;
        }

        let authenticated = match &ssh.auth {
            AuthMethod::Password => timeout(
                AUTH_TIMEOUT,
                handle.authenticate_password(ssh.username.clone(), secret.as_str()),
            )
            .await
            .context("SSH password authentication timed out")?
            .context("SSH password authentication failed")?
            .success(),
            AuthMethod::PrivateKey { path } => {
                let private_key = private_keys::load_private_key(path.clone(), secret)
                    .await
                    .map_err(|error| SshError::PrivateKeyLoad(error.to_string()))?;
                let hash_alg = timeout(AUTH_TIMEOUT, handle.best_supported_rsa_hash())
                    .await
                    .context("SSH private-key algorithm negotiation timed out")?
                    .context("SSH private-key algorithm negotiation failed")?
                    .flatten();
                timeout(
                    AUTH_TIMEOUT,
                    handle.authenticate_publickey(
                        ssh.username.clone(),
                        PrivateKeyWithHashAlg::new(Arc::new(private_key), hash_alg),
                    ),
                )
                .await
                .context("SSH private-key authentication timed out")?
                .context("SSH private-key authentication failed")?
                .success()
            }
            AuthMethod::SshAgent => {
                authenticate_with_runtime_agent(&mut handle, &ssh.username).await?
            }
        };
        if !authenticated {
            if let Err(error) = handle
                .disconnect(
                    russh::Disconnect::NoMoreAuthMethodsAvailable,
                    "AxSSH authentication failed",
                    "",
                )
                .await
            {
                warn!(%error, "failed to close transport after authentication failure");
            }
            return Err(SshError::AuthenticationFailed.into());
        }

        info!(session_id = %profile.id, "SSH authentication succeeded");
        let sftp_slots = Arc::new(tokio::sync::Semaphore::new(
            sftp_stream::BACKGROUND_CHANNELS,
        ));
        Ok(Self {
            handle: Arc::new(handle),
            sftp_sessions: crate::sftp::SftpSessionCache::new(sftp_slots.clone()),
            sftp_slots,
            sftp_resume_origin: serde_json::to_string(&(
                profile.id,
                &ssh.host,
                ssh.port,
                &ssh.username,
                observation
                    .get()?
                    .context("authenticated SSH connection has no server fingerprint")?,
            ))?,
            sftp_resume: None,
        })
    }

    pub fn is_closed(&self) -> bool {
        self.handle.is_closed()
    }

    pub async fn disconnect(&self) -> Result<()> {
        if let Err(error) = self.sftp_sessions.clear() {
            warn!(%error, "failed to clear disconnected SFTP sessions");
        }
        self.handle
            .disconnect(russh::Disconnect::ByApplication, "AxSSH session closed", "")
            .await
            .context("failed to send SSH disconnect")
    }

    /// Read a short, best-effort release label without writing a probe command
    /// into the interactive terminal. The worker owns the call and bounds both
    /// the remote output and its lifetime; an unavailable file or shell simply
    /// produces `None`.
    pub(crate) async fn read_system_release(&self) -> Option<String> {
        const POSIX_COMMAND: &str = "if [ -r /etc/os-release ]; then cat /etc/os-release; elif command -v sw_vers >/dev/null 2>&1; then printf 'macOS '; sw_vers -productVersion; elif command -v uname >/dev/null 2>&1; then uname -sr; fi";
        const WINDOWS_COMMAND: &str = "powershell.exe -NoProfile -NonInteractive -Command \"$os = Get-CimInstance Win32_OperatingSystem; Write-Output $os.Caption; Write-Output $os.Version\"";
        const WINDOWS_CORE_COMMAND: &str = "pwsh.exe -NoProfile -NonInteractive -Command \"$os = Get-CimInstance Win32_OperatingSystem; Write-Output $os.Caption; Write-Output $os.Version\"";
        const MAX_BYTES: usize = 2048;
        const PROBE_TIMEOUT: Duration = Duration::from_secs(4);

        let result = timeout(PROBE_TIMEOUT, async {
            for command in [POSIX_COMMAND, WINDOWS_COMMAND, WINDOWS_CORE_COMMAND] {
                let mut channel = self.handle.channel_open_session().await?;
                channel.exec(true, command.as_bytes()).await?;
                let mut output = Vec::new();
                while let Some(message) = channel.wait().await {
                    match message {
                        ChannelMsg::Data { data } => {
                            let remaining = MAX_BYTES.saturating_sub(output.len());
                            output.extend_from_slice(&data[..data.len().min(remaining)]);
                            if output.len() >= MAX_BYTES {
                                break;
                            }
                        }
                        ChannelMsg::Eof | ChannelMsg::Close => break,
                        _ => {}
                    }
                }
                if let Err(error) = channel.eof().await {
                    debug!(%error, "could not send EOF to system release channel");
                }
                if let Err(error) = channel.close().await {
                    debug!(%error, "could not close system release channel");
                }
                if let Some(release) = system_release::parse(&output) {
                    return Ok::<_, anyhow::Error>(Some(release));
                }
            }
            Ok(None)
        })
        .await;

        match result {
            Ok(Ok(release)) => release,
            Ok(Err(error)) => {
                debug!(%error, "remote system release probe failed");
                None
            }
            Err(_) => {
                debug!("remote system release probe timed out");
                None
            }
        }
    }

    async fn open_shell(
        &self,
        program: crate::TerminalProgram,
        size: axssh_core::terminal_dimensions::TerminalSize,
        x11: Option<&x11::X11Forwarding>,
        audio_source: Option<&str>,
        agent_forwarding: Option<&agent_forwarding::AgentForwarding>,
    ) -> Result<(SshShell, X11RequestStatus)> {
        let mut channel = self.handle.channel_open_session().await?;
        let agent_reply_received = if let Some(forwarding) = agent_forwarding {
            // Send this before PTY, X11 and shell requests so their replies
            // cannot be mistaken for the agent-forwarding reply.
            forwarding.request(&mut channel).await
        } else {
            true
        };
        // PTY rejection has always left the shell usable. Avoid adding a
        // second outstanding reply when waiting for X11 confirmation.
        channel
            .request_pty(
                x11.is_none(),
                "xterm-256color",
                size.columns(),
                size.rows(),
                size.pixel_width(),
                size.pixel_height(),
                INTERACTIVE_TERMINAL_MODES,
            )
            .await?;
        if let Err(error) = channel.set_env(false, "COLORTERM", "truecolor").await {
            debug!(%error, "cannot publish terminal truecolor capability");
        }
        if let Err(error) = channel.set_env(false, "TERM_PROGRAM", program.name()).await {
            debug!(%error, "cannot publish terminal program identity");
        }
        let x11_status = match x11 {
            Some(x11) if agent_reply_received => {
                let fake_cookie = x11.fake_cookie_hex();
                match timeout(CONNECT_TIMEOUT, async {
                    channel
                        .request_x11(
                            true,
                            false,
                            x11::X11_AUTH_PROTOCOL,
                            fake_cookie.as_str(),
                            x11.screen(),
                        )
                        .await?;
                    Ok::<_, russh::Error>(channel_request_reply(&mut channel).await)
                })
                .await
                {
                    Ok(Ok(Some(true))) => X11RequestStatus::Enabled,
                    Ok(Ok(_)) => X11RequestStatus::Rejected,
                    Ok(Err(error)) => {
                        debug!(%error, "SSH server rejected the X11 forwarding request");
                        X11RequestStatus::Rejected
                    }
                    Err(_) => {
                        debug!("SSH X11 forwarding request timed out");
                        X11RequestStatus::Rejected
                    }
                }
            }
            // A late Agent reply would be indistinguishable from the X11 reply.
            Some(_) => X11RequestStatus::Rejected,
            None => X11RequestStatus::NotRequested,
        };
        if let Some(source) = audio_source {
            // PULSE_SOURCE is the standard client selector. Servers may deny
            // this env request; the helper also publishes the default source.
            if let Err(error) = channel.set_env(false, "PULSE_SOURCE", source).await {
                debug!(%error, "cannot publish the session audio source environment");
            }
        }
        channel.request_shell(true).await?;
        Ok((SshShell { channel }, x11_status))
    }

    async fn open_sftp_stream(&self) -> Result<sftp_stream::SftpStream> {
        let permit = match self.sftp_slots.clone().try_acquire_owned() {
            Ok(permit) => permit,
            Err(tokio::sync::TryAcquireError::NoPermits) => {
                self.sftp_sessions.evict_one()?;
                self.sftp_slots
                    .clone()
                    .acquire_owned()
                    .await
                    .context("SFTP channel admission closed")?
            }
            Err(error) => return Err(error).context("SFTP channel admission closed"),
        };
        let stream = self.open_browser_sftp_stream().await?;
        Ok(sftp_stream::SftpStream::new(stream, permit))
    }

    async fn open_sftp_session(&self) -> Result<crate::sftp::SftpSession> {
        if self.is_closed() {
            anyhow::bail!("SSH transport is disconnected");
        }
        if let Some(session) = self.sftp_sessions.take()? {
            return Ok(session);
        }
        self.sftp_sessions
            .initialize(self.open_sftp_stream().await?)
            .await
    }

    // The browser has its own reserved channel; background work cannot starve it.
    async fn open_browser_sftp_stream(&self) -> Result<ChannelStream<client::Msg>> {
        let mut attempt = 0_u32;
        loop {
            match self.try_open_sftp_stream().await {
                Err(error)
                    if !self.is_closed()
                        && attempt < 2
                        && sftp_stream::channel_open_can_retry(&error) =>
                {
                    self.sftp_sessions.evict_one()?;
                    warn!(attempt = attempt + 1, %error, "SFTP channel refused; retrying on the existing SSH connection");
                    tokio::time::sleep(Duration::from_millis(250) * (1 << attempt)).await;
                    attempt += 1;
                }
                result => return result,
            }
        }
    }

    async fn try_open_sftp_stream(&self) -> Result<ChannelStream<client::Msg>> {
        let started = std::time::Instant::now();
        let channel = timeout(CONNECT_TIMEOUT, self.handle.channel_open_session())
            .await
            .context("timed out opening the SFTP SSH channel")?
            .context("failed to open SFTP SSH channel")?;
        debug!(channel_id = %channel.id(), elapsed_ms = started.elapsed().as_millis(), "SFTP SSH channel opened");
        sftp_stream::request_subsystem(channel, CONNECT_TIMEOUT).await
    }

    pub(crate) async fn open_auxiliary_channel(&self) -> Result<Channel<client::Msg>> {
        timeout(CONNECT_TIMEOUT, self.handle.channel_open_session())
            .await
            .context("auxiliary SSH channel timed out")?
            .context("cannot open auxiliary SSH channel")
    }
}

async fn channel_request_reply(channel: &mut Channel<client::Msg>) -> Option<bool> {
    loop {
        match channel.wait().await {
            Some(ChannelMsg::Success) => return Some(true),
            Some(ChannelMsg::Failure) => return Some(false),
            Some(ChannelMsg::Eof | ChannelMsg::Close) | None => return None,
            Some(_) => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum X11RequestStatus {
    NotRequested,
    Enabled,
    Rejected,
}

pub struct SshShell {
    channel: Channel<russh::client::Msg>,
}

fn terminal_event_from_channel_message(message: Option<ChannelMsg>) -> Option<SshEvent> {
    match message {
        Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
            Some(SshEvent::Output(data.to_vec()))
        }
        Some(ChannelMsg::Eof | ChannelMsg::Close) => Some(SshEvent::ShellExited),
        None => Some(SshEvent::Disconnected),
        Some(_) => None,
    }
}

impl SshShell {
    pub async fn send(&self, data: impl Into<Vec<u8>>) -> Result<()> {
        self.channel.data_bytes(data.into()).await?;
        Ok(())
    }

    pub async fn resize(&self, size: axssh_core::terminal_dimensions::TerminalSize) -> Result<()> {
        self.channel
            .window_change(
                size.columns(),
                size.rows(),
                size.pixel_width(),
                size.pixel_height(),
            )
            .await?;
        Ok(())
    }

    pub async fn disconnect(&self) -> Result<()> {
        self.channel.close().await?;
        Ok(())
    }

    /// Wait for the next terminal event. A protocol EOF/close is a normal shell
    /// exit, while an exhausted event stream is a transport disconnect; neither
    /// is an idle state that a caller should poll again.
    pub async fn next_event(&mut self) -> Result<SshEvent> {
        loop {
            // Transport keepalive/inactivity owns liveness. A quiet interactive shell is valid.
            if let Some(event) = terminal_event_from_channel_message(self.channel.wait().await) {
                return Ok(event);
            }
        }
    }
}

#[cfg(test)]
mod tests;
