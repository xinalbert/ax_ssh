use super::*;
use rand::SeedableRng as _;
use rand::rngs::StdRng;
use russh::keys::PublicKey;
use russh::server::{self, Auth};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::{Notify, mpsc};
use tokio::time::{advance, pause, resume};
use uuid::Uuid;
use zeroize::Zeroizing;

use axssh_config::config::{X11ForwardingMode, X11ServerProvider, X11Settings};

use super::worker::{MAX_ERROR_CHARS, bounded_error_message};

#[cfg(unix)]
mod raw_pty;

const TEST_USER: &str = "ax-test-user";
const TEST_PASSWORD: &str = "ax-test-password";

#[tokio::test]
async fn disconnect_diagnostics_preserve_transport_results_and_bound_remote_messages() {
    use tracing::instrument::WithSubscriber as _;

    #[derive(Clone)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .expect("captured diagnostics")
                .extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let output = Arc::new(Mutex::new(Vec::<u8>::new()));
    let writer = Capture(output.clone());
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    async {
        let span = tracing::info_span!("ssh_worker", worker_session_id = "fixture-worker");
        let mut handler = span.in_scope(|| {
            ClientHandler::new(
                None,
                known_hosts::Snapshot::default(),
                "fixture.invalid".into(),
                22,
                FingerprintObservation::default(),
                None,
            )
        });
        client::Handler::disconnected(
            &mut handler,
            client::DisconnectReason::ReceivedDisconnect(client::RemoteDisconnectInfo {
                reason_code: russh::Disconnect::ByApplication,
                message: "remote-fixture-".repeat(1024),
                lang_tag: String::new(),
            }),
        )
        .await
        .expect("server disconnect keeps the default successful join result");
        let error = client::Handler::disconnected(
            &mut handler,
            client::DisconnectReason::Error(russh::Error::KeepaliveTimeout.into()),
        )
        .await
        .expect_err("transport error must propagate to russh's join handle");
        assert!(matches!(
            error.downcast_ref::<russh::Error>(),
            Some(russh::Error::KeepaliveTimeout)
        ));
    }
    .with_subscriber(subscriber)
    .await;
    let bytes = output.lock().expect("captured diagnostics");
    let log = std::str::from_utf8(&bytes).expect("UTF-8 logs");
    assert!(log.contains("received a server disconnect"), "{log}");
    assert!(log.contains("ByApplication"), "{log}");
    assert!(log.contains("Keepalive timeout"), "{log}");
    assert!(log.contains("fixture-worker"), "{log}");
    assert!(log.len() < 2000, "remote messages must be bounded");
}

fn test_profile(name: &str, host: String) -> SessionProfile {
    let mut profile = SessionProfile::new(name, host, TEST_USER);
    profile
        .ssh_mut()
        .expect("test profile should use SSH")
        .x11_forwarding = X11ForwardingMode::Off;
    profile
}

#[test]
fn interactive_client_config_disables_nagle() {
    assert!(client_config().nodelay);
}

#[tokio::test]
async fn host_key_policy_rejects_server_certificates() {
    let mut rng = StdRng::seed_from_u64(109);
    let ca_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test CA key should be generated");
    let host_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test host key should be generated");
    let mut builder = russh::keys::ssh_key::certificate::Builder::new_with_random_nonce(
        &mut rng,
        host_key.public_key(),
        0,
        u64::MAX,
    )
    .expect("test host certificate builder should initialize");
    builder
        .cert_type(russh::keys::ssh_key::certificate::CertType::Host)
        .expect("test host certificate type should be accepted");
    builder
        .valid_principal("example.test")
        .expect("test host principal should be accepted");
    let certificate = builder
        .sign(&ca_key)
        .expect("test host certificate should be signed");
    let observation = FingerprintObservation::default();
    let mut handler = ClientHandler::new(
        None,
        known_hosts::Snapshot::default(),
        "example.test".to_owned(),
        22,
        observation.clone(),
        None,
    );

    let accepted = client::Handler::check_server_key(
        &mut handler,
        &PublicKeyOrCertificate::Certificate(certificate),
    )
    .await
    .expect("server certificate rejection should not fail the trust callback");

    assert!(!accepted);
    assert_eq!(observation.was_accepted().unwrap(), Some(false));
    assert_eq!(observation.get().unwrap(), None);
    assert_eq!(observation.get_public_key().unwrap(), None);
}

#[tokio::test]
async fn confirmed_host_key_is_saved_after_verified_exchange_before_user_authentication() {
    let mut rng = StdRng::seed_from_u64(110);
    let host_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("fixture host key");
    let public_key = host_key.public_key().clone();
    let other_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("different fixture host key");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server_config = Arc::new(server::Config {
        auth_rejection_time: Duration::ZERO,
        keys: vec![host_key],
        ..Default::default()
    });
    let server_task = tokio::spawn(async move {
        for _ in 0..2 {
            let (stream, _) = listener.accept().await.unwrap();
            if let Ok(session) =
                server::run_stream(server_config.clone(), stream, TestServer::password_only()).await
            {
                let _result = session.await;
            }
        }
    });
    let path = std::env::temp_dir().join(format!("axssh-confirmed-host-{}", Uuid::new_v4()));
    let mut profile = test_profile("confirmed-host", address.ip().to_string());
    let ssh = profile.ssh_mut().unwrap();
    ssh.port = address.port();
    ssh.host_key_fingerprint = Some(
        other_key
            .public_key()
            .fingerprint(HashAlg::Sha256)
            .to_string(),
    );
    let result = SshConnection::connect_with_dispatchers(
        &profile,
        Zeroizing::new(TEST_PASSWORD.to_owned()),
        Default::default(),
        Some(path.clone()),
    )
    .await;
    assert!(matches!(
        result.err().and_then(|e| e.downcast::<SshError>().ok()),
        Some(SshError::HostKeyRejected { .. })
    ));
    assert!(!path.exists());

    profile.ssh_mut().unwrap().host_key_fingerprint =
        Some(public_key.fingerprint(HashAlg::Sha256).to_string());
    let result = SshConnection::connect_with_dispatchers(
        &profile,
        Zeroizing::new("incorrect fixture password".to_owned()),
        Default::default(),
        Some(path.clone()),
    )
    .await;
    assert!(matches!(
        result.err().and_then(|e| e.downcast::<SshError>().ok()),
        Some(SshError::AuthenticationFailed)
    ));
    let snapshot = known_hosts::Snapshot::load_from_path(&path).unwrap();
    assert_eq!(
        snapshot.decision(&address.ip().to_string(), address.port(), &public_key),
        TrustDecision::Trusted
    );
    std::fs::remove_file(path).unwrap();
    server_task.await.unwrap();
}

#[tokio::test]
async fn probe_reports_disconnect_before_server_host_key_as_handshake_failure() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test SSH listener should bind");
    let address = listener
        .local_addr()
        .expect("test SSH listener should have an address");
    let server_task = tokio::spawn(async move {
        let (mut stream, _) = listener
            .accept()
            .await
            .expect("test SSH connection should be accepted");
        let mut client_identification = Vec::new();
        while client_identification.len() < 256 {
            let byte = stream
                .read_u8()
                .await
                .expect("client identification should be readable");
            client_identification.push(byte);
            if byte == b'\n' {
                break;
            }
        }
        assert!(client_identification.starts_with(b"SSH-2.0-"));
        assert_eq!(client_identification.last(), Some(&b'\n'));
        stream
            .write_all(b"SSH-2.0-AxSSH-test\r\n")
            .await
            .expect("server identification should be writable");
        stream
            .shutdown()
            .await
            .expect("test SSH stream should close");
    });
    let mut profile = test_profile("early-disconnect", address.ip().to_string());
    profile.ssh_mut().expect("test profile should use SSH").port = address.port();

    let error = probe_host_key(&profile)
        .await
        .expect_err("probe should fail before observing a server host key");
    let message = format!("{error:#}");
    assert!(message.contains("SSH banner or key exchange"));
    assert!(message.contains("before the server presented a host key"));
    server_task.await.expect("test SSH server should join");
}

#[test]
fn interactive_pty_requests_crlf_output_mode() {
    assert_eq!(
        INTERACTIVE_TERMINAL_MODES,
        &[(russh::Pty::OPOST, 1), (russh::Pty::ONLCR, 1)]
    );
}

#[test]
fn closed_shell_event_channel_is_a_disconnect() {
    assert_eq!(
        terminal_event_from_channel_message(None),
        Some(SshEvent::Disconnected)
    );
}

#[test]
fn shell_eof_or_close_is_a_normal_exit() {
    assert_eq!(
        terminal_event_from_channel_message(Some(ChannelMsg::Eof)),
        Some(SshEvent::ShellExited)
    );
    assert_eq!(
        terminal_event_from_channel_message(Some(ChannelMsg::Close)),
        Some(SshEvent::ShellExited)
    );
}

#[test]
fn ssh_agent_identity_attempts_are_bounded() {
    assert_eq!(ssh_agent_attempt_count(0), 0);
    assert_eq!(ssh_agent_attempt_count(3), 3);
    assert_eq!(
        ssh_agent_attempt_count(MAX_SSH_AGENT_IDENTITIES + 20),
        MAX_SSH_AGENT_IDENTITIES
    );
}

#[test]
fn ssh_agent_errors_do_not_expose_runtime_details() {
    assert_eq!(
        SshError::SshAgentUnavailable.to_string(),
        "SSH agent is unavailable"
    );
    assert_eq!(
        SshError::SshAgentOperationFailed.to_string(),
        "SSH agent could not complete authentication"
    );
}

fn append_agent_string(frame: &mut Vec<u8>, value: &[u8]) {
    let length = u32::try_from(value.len()).expect("test agent string should fit in a u32");
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(value);
}

fn read_agent_string<'a>(frame: &'a [u8], offset: &mut usize) -> &'a [u8] {
    let length_end = offset.checked_add(4).expect("test agent offset should fit");
    let length_bytes: [u8; 4] = frame
        .get(*offset..length_end)
        .expect("test agent string length should be present")
        .try_into()
        .expect("test agent string length should contain four bytes");
    let length = u32::from_be_bytes(length_bytes) as usize;
    let value_end = length_end
        .checked_add(length)
        .expect("test agent string length should fit");
    let value = frame
        .get(length_end..value_end)
        .expect("test agent string should be present");
    *offset = value_end;
    value
}

async fn read_agent_frame(stream: &mut tokio::io::DuplexStream) -> Vec<u8> {
    let mut length = [0_u8; 4];
    stream
        .read_exact(&mut length)
        .await
        .expect("test agent frame length should be readable");
    let length = u32::from_be_bytes(length) as usize;
    assert!(length <= 256 * 1024);
    let mut frame = vec![0_u8; length];
    stream
        .read_exact(&mut frame)
        .await
        .expect("test agent frame should be readable");
    frame
}

async fn write_agent_frame(stream: &mut tokio::io::DuplexStream, frame: &[u8]) {
    let length = u32::try_from(frame.len()).expect("test agent frame should fit in a u32");
    stream
        .write_all(&length.to_be_bytes())
        .await
        .expect("test agent frame length should be writable");
    stream
        .write_all(frame)
        .await
        .expect("test agent frame should be writable");
    stream.flush().await.expect("test agent frame should flush");
}

#[tokio::test]
async fn external_agent_signer_authenticates_against_a_trusted_server() {
    let mut rng = StdRng::seed_from_u64(108);
    let host_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test host key should be generated");
    let user_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test user key should be generated");
    let expected_fingerprint = host_key
        .public_key()
        .fingerprint(HashAlg::Sha256)
        .to_string();
    let user_public_key = user_key.public_key().clone();
    let expected_public_key = user_public_key.clone();
    let server_config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(1),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys: vec![host_key],
        ..server::Config::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test SSH listener should bind");
    let address = listener
        .local_addr()
        .expect("test SSH listener should have an address");
    let server_task = tokio::spawn(async move {
        let (stream, _) = listener
            .accept()
            .await
            .expect("test SSH connection should be accepted");
        let session = server::run_stream(
            server_config,
            stream,
            TestServer {
                expected_public_key: Some(expected_public_key),
                send_initial_prompt: false,
                x11_requests: None,
                pty_modes: None,
                environment_requests: None,
                window_size: None,
                forward_startup: None,
            },
        )
        .await
        .expect("test SSH session should start");
        let _ = session.await;
    });

    let mut profile = test_profile("agent-test", address.ip().to_string());
    {
        let ssh = profile.ssh_mut().expect("test profile should use SSH");
        ssh.port = address.port();
        ssh.auth = AuthMethod::SshAgent;
        ssh.host_key_fingerprint = Some(expected_fingerprint.clone());
    }
    let observation = FingerprintObservation::default();
    let mut handle = connect_transport(
        &profile,
        Some(expected_fingerprint),
        observation,
        Default::default(),
    )
    .await
    .expect("trusted test transport should connect");
    let (agent_client_stream, mut agent_server_stream) = tokio::io::duplex(16 * 1024);
    let public_key_blob = user_public_key
        .to_bytes()
        .expect("test public key should encode");
    let expected_key_blob = public_key_blob.clone();
    let agent_task = tokio::spawn(async move {
        let identity_request = read_agent_frame(&mut agent_server_stream).await;
        assert_eq!(identity_request.as_slice(), [11]);
        let mut identity_response = vec![12];
        identity_response.extend_from_slice(&1_u32.to_be_bytes());
        append_agent_string(&mut identity_response, &public_key_blob);
        append_agent_string(&mut identity_response, b"test identity");
        write_agent_frame(&mut agent_server_stream, &identity_response).await;

        let sign_request = read_agent_frame(&mut agent_server_stream).await;
        assert_eq!(sign_request.first(), Some(&13));
        let mut offset = 1;
        let requested_key = read_agent_string(&sign_request, &mut offset);
        let signed_data = read_agent_string(&sign_request, &mut offset);
        let flags_end = offset.checked_add(4).expect("test agent flags should fit");
        let flags: [u8; 4] = sign_request
            .get(offset..flags_end)
            .expect("test agent flags should be present")
            .try_into()
            .expect("test agent flags should contain four bytes");
        assert_eq!(requested_key, expected_key_blob);
        assert_eq!(u32::from_be_bytes(flags), 0);

        let signature = russh::keys::signature::Signer::try_sign(user_key.key_data(), signed_data)
            .expect("test agent should sign the authentication request");
        let encoded_signature =
            Vec::<u8>::try_from(signature).expect("test agent signature should encode");
        let mut sign_response = vec![14];
        append_agent_string(&mut sign_response, &encoded_signature);
        write_agent_frame(&mut agent_server_stream, &sign_response).await;
    });
    let mut agent = AgentClient::connect(agent_client_stream);
    let identities = agent
        .request_identities()
        .await
        .expect("test agent should list its identity");

    assert!(
        authenticate_agent_identities(&mut handle, TEST_USER, identities, None, &mut agent)
            .await
            .expect("external signer authentication should complete")
    );
    agent_task
        .await
        .expect("test agent protocol task should complete");
    handle
        .disconnect(russh::Disconnect::ByApplication, "test complete", "")
        .await
        .expect("test transport should disconnect");
    server_task.abort();
    let _ = server_task.await;
}

#[derive(Default)]
struct ForwardStartup {
    requested: Notify,
    release: Notify,
    cancelled: Notify,
}

#[derive(Clone)]
struct TestServer {
    forward_startup: Option<Arc<ForwardStartup>>,
    expected_public_key: Option<PublicKey>,
    send_initial_prompt: bool,
    x11_requests: Option<mpsc::UnboundedSender<()>>,
    pty_modes: Option<mpsc::UnboundedSender<Vec<(russh::Pty, u32)>>>,
    environment_requests: Option<mpsc::UnboundedSender<(String, String)>>,
    window_size:
        Option<tokio::sync::watch::Sender<Option<axssh_core::terminal_dimensions::TerminalSize>>>,
}

impl TestServer {
    fn password_only() -> Self {
        Self {
            expected_public_key: None,
            send_initial_prompt: true,
            x11_requests: None,
            pty_modes: None,
            environment_requests: None,
            window_size: None,
            forward_startup: None,
        }
    }

    fn silent_password_only_with_pty_modes(
        pty_modes: mpsc::UnboundedSender<Vec<(russh::Pty, u32)>>,
        environment_requests: mpsc::UnboundedSender<(String, String)>,
    ) -> Self {
        Self {
            expected_public_key: None,
            send_initial_prompt: false,
            x11_requests: None,
            pty_modes: Some(pty_modes),
            environment_requests: Some(environment_requests),
            window_size: None,
            forward_startup: None,
        }
    }
}

impl server::Handler for TestServer {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        if user == TEST_USER && password == TEST_PASSWORD {
            Ok(Auth::Accept)
        } else {
            Ok(Auth::reject())
        }
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: server::VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        if user == TEST_USER && self.expected_public_key.as_ref() == Some(key.public_key) {
            Ok(Auth::Accept)
        } else {
            Ok(Auth::reject())
        }
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<server::Msg>,
        reply: server::ChannelOpenHandle,
        _session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: russh::ChannelId,
        data: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if data == b"fixture-command" {
            session.channel_success(channel)?;
            session.data(channel, b"standard output".to_vec())?;
            session.extended_data(channel, 1, b"standard error".to_vec())?;
            session.exit_status_request(channel, 7)?;
            session.eof(channel)?;
            session.close(channel)?;
            return Ok(());
        }
        // This fixture has no system audio/exec service. Reject it explicitly,
        // as an SSH server does, while keeping the interactive shell usable.
        session.channel_failure(channel)?;
        session.close(channel)?;
        Ok(())
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<server::Msg>,
        host: &str,
        port: u32,
        _: &str,
        _: u32,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if host != "fixture.invalid" || port != 8080 {
            reply
                .reject(ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        }
        reply.accept().await;
        channel.data(&b"forwarded bytes"[..]).await?;
        channel.eof().await?;
        channel.close().await?;
        Ok(())
    }

    async fn channel_open_direct_streamlocal(
        &mut self,
        channel: Channel<server::Msg>,
        path: &str,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if path != FORWARD_FIXTURE_SOCKET {
            reply
                .reject(ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        }
        reply.accept().await;
        channel.data(&b"socket bytes"[..]).await?;
        channel.eof().await?;
        channel.close().await?;
        Ok(())
    }

    async fn tcpip_forward(
        &mut self,
        address: &str,
        port: &mut u32,
        _: &mut server::Session,
    ) -> Result<bool, Self::Error> {
        if address != "127.0.0.1" || *port != 0 {
            return Ok(false);
        }
        if let Some(startup) = &self.forward_startup {
            startup.requested.notify_one();
            startup.release.notified().await;
        }
        *port = u32::from(FORWARD_FIXTURE_PORT);
        Ok(true)
    }

    async fn cancel_tcpip_forward(
        &mut self,
        address: &str,
        port: u32,
        _: &mut server::Session,
    ) -> Result<bool, Self::Error> {
        let accepted = address == "127.0.0.1" && port == u32::from(FORWARD_FIXTURE_PORT);
        if accepted && let Some(startup) = &self.forward_startup {
            startup.cancelled.notify_one();
        }
        Ok(accepted)
    }

    async fn streamlocal_forward(
        &mut self,
        path: &str,
        _: &mut server::Session,
    ) -> Result<bool, Self::Error> {
        Ok(path == FORWARD_FIXTURE_SOCKET)
    }

    async fn cancel_streamlocal_forward(
        &mut self,
        path: &str,
        _: &mut server::Session,
    ) -> Result<bool, Self::Error> {
        Ok(path == FORWARD_FIXTURE_SOCKET)
    }

    async fn pty_request(
        &mut self,
        channel: russh::ChannelId,
        _term: &str,
        _columns: u32,
        _rows: u32,
        _pixel_width: u32,
        _pixel_height: u32,
        modes: &[(russh::Pty, u32)],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if let Some(pty_modes) = &self.pty_modes {
            let _ = pty_modes.send(modes.to_vec());
        }
        session.channel_success(channel)?;
        Ok(())
    }

    async fn env_request(
        &mut self,
        _channel: russh::ChannelId,
        variable_name: &str,
        variable_value: &str,
        _session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if let Some(requests) = &self.environment_requests {
            let _ = requests.send((variable_name.to_owned(), variable_value.to_owned()));
        }
        Ok(())
    }

    async fn x11_request(
        &mut self,
        channel: russh::ChannelId,
        _single_connection: bool,
        _x11_auth_protocol: &str,
        _x11_auth_cookie: &str,
        _x11_screen_number: u32,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if let Some(requests) = &self.x11_requests {
            let _ = requests.send(());
        }
        session.channel_success(channel)?;
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: russh::ChannelId,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        if self.send_initial_prompt {
            session.data(channel, b"ax-test$ ".to_vec())?;
        }
        Ok(())
    }

    async fn window_change_request(
        &mut self,
        channel: russh::ChannelId,
        columns: u32,
        rows: u32,
        pixel_width: u32,
        pixel_height: u32,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if let Some(window_size) = &self.window_size {
            window_size.send_replace(Some(
                axssh_core::terminal_dimensions::TerminalSize::backend_with_pixels(
                    columns,
                    rows,
                    pixel_width,
                    pixel_height,
                ),
            ));
        }
        session.channel_success(channel)?;
        Ok(())
    }

    async fn data(
        &mut self,
        channel: russh::ChannelId,
        data: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        let command = String::from_utf8_lossy(data).trim().to_owned();
        if command == "exit" {
            session.eof(channel)?;
            session.close(channel)?;
            return Ok(());
        }
        session.data(
            channel,
            format!("\r\necho: {command}\r\nax-test$ ").into_bytes(),
        )?;
        Ok(())
    }
}

#[tokio::test]
async fn remote_shell_exit_reports_a_normal_shell_exit() {
    let mut rng = StdRng::seed_from_u64(85);
    let host_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test host key should be generated");
    let server_config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(1),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys: vec![host_key],
        ..server::Config::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test SSH listener should bind");
    let address = listener
        .local_addr()
        .expect("test SSH listener should have an address");
    let server_task = tokio::spawn(async move {
        let mut sessions = Vec::new();
        for _ in 0..2 {
            let (stream, _) = listener
                .accept()
                .await
                .expect("test SSH connection should be accepted");
            let session =
                server::run_stream(server_config.clone(), stream, TestServer::password_only())
                    .await
                    .expect("test SSH session should start");
            sessions.push(tokio::spawn(session));
        }
        sessions
    });

    let mut profile = test_profile("remote-exit", address.ip().to_string());
    profile.ssh_mut().expect("test profile should use SSH").port = address.port();
    profile
        .ssh_mut()
        .expect("test profile should use SSH")
        .host_key_fingerprint = Some(
        probe_host_key(&profile)
            .await
            .expect("unknown host-key probe should return the rejected fingerprint")
            .fingerprint,
    );

    let (worker, mut events) = SshSessionHandle::spawn(
        &Handle::current(),
        Uuid::new_v4(),
        profile,
        Zeroizing::new(TEST_PASSWORD.to_owned()),
        120,
        36,
    );
    let connected = timeout(Duration::from_secs(2), async {
        loop {
            if let Some(SshSessionEvent::Connected) = events.recv().await {
                break true;
            }
        }
    })
    .await
    .expect("SSH worker should connect promptly");
    assert!(connected);
    worker
        .request_send(b"exit\r".to_vec())
        .expect("SSH worker should accept exit input");
    let exited = timeout(Duration::from_secs(2), async {
        loop {
            match events.recv().await {
                Some(SshSessionEvent::ShellExited) => break true,
                Some(SshSessionEvent::Failed(message)) => {
                    panic!("SSH worker failed while exiting shell: {message}")
                }
                Some(_) => {}
                None => break false,
            }
        }
    })
    .await
    .expect("SSH worker should report normal shell exit promptly");
    assert!(exited);
    worker
        .shutdown()
        .await
        .expect("SSH worker should join cleanly after normal shell exit");

    let sessions = server_task
        .await
        .expect("test SSH accept task should finish");
    for session in sessions {
        let _ = session.await;
    }
}

#[tokio::test]
async fn idle_shell_does_not_disconnect_when_no_channel_data_arrives() {
    let mut rng = StdRng::seed_from_u64(6);
    let host_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test host key should be generated");
    let server_config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(1),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys: vec![host_key],
        ..server::Config::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test SSH listener should bind");
    let address = listener
        .local_addr()
        .expect("test SSH listener should have an address");
    let (pty_modes_tx, mut pty_modes_rx) = mpsc::unbounded_channel();
    let (environment_tx, mut environment_rx) = mpsc::unbounded_channel();
    let server_task = tokio::spawn(async move {
        let mut sessions = Vec::new();
        for _ in 0..2 {
            let (stream, _) = listener
                .accept()
                .await
                .expect("test SSH connection should be accepted");
            let session = server::run_stream(
                server_config.clone(),
                stream,
                TestServer::silent_password_only_with_pty_modes(
                    pty_modes_tx.clone(),
                    environment_tx.clone(),
                ),
            )
            .await
            .expect("test SSH session should start");
            sessions.push(tokio::spawn(session));
        }
        sessions
    });

    let mut profile = test_profile("idle-test", address.ip().to_string());
    profile.ssh_mut().expect("test profile should use SSH").port = address.port();
    profile
        .ssh_mut()
        .expect("test profile should use SSH")
        .host_key_fingerprint = Some(
        probe_host_key(&profile)
            .await
            .expect("unknown host-key probe should return the rejected fingerprint")
            .fingerprint,
    );

    let (worker, mut events) = SshSessionHandle::spawn(
        &Handle::current(),
        Uuid::new_v4(),
        profile,
        Zeroizing::new(TEST_PASSWORD.to_owned()),
        120,
        36,
    );
    let connected = timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("silent SSH worker should connect promptly");
    assert_eq!(connected, Some(SshSessionEvent::Connected));
    let pty_modes = timeout(Duration::from_secs(2), pty_modes_rx.recv())
        .await
        .expect("interactive SSH shell should request PTY modes")
        .expect("PTY mode capture channel should remain open");
    assert!(pty_modes.contains(&(russh::Pty::OPOST, 1)));
    assert!(pty_modes.contains(&(russh::Pty::ONLCR, 1)));
    assert_eq!(
        timeout(Duration::from_secs(2), environment_rx.recv())
            .await
            .expect("SSH shell should request the truecolor environment")
            .expect("environment request capture should remain open"),
        ("COLORTERM".to_owned(), "truecolor".to_owned())
    );
    assert_eq!(
        timeout(Duration::from_secs(2), environment_rx.recv())
            .await
            .expect("SSH shell should identify the terminal program")
            .expect("environment request capture should remain open"),
        ("TERM_PROGRAM".to_owned(), "AxSSH-KittyGraphics".to_owned())
    );

    // The SSH handshake needs real I/O time; only pause the post-connect idle interval.
    pause();
    advance(Duration::from_secs(31)).await;
    for _ in 0..3 {
        tokio::task::yield_now().await;
    }
    assert!(
        !worker.is_finished(),
        "a quiet shell must remain owned by its worker until transport liveness fails"
    );
    loop {
        match events.try_recv() {
            Ok(
                SshSessionEvent::LatencyMeasured { .. }
                | SshSessionEvent::LatencyTimedOut
                | SshSessionEvent::LatencyExpired
                | SshSessionEvent::LatencyUnavailable,
            ) => {}
            Err(mpsc::error::TryRecvError::Empty) => break,
            event => {
                panic!("a quiet shell must not report a synthetic terminal failure: {event:?}")
            }
        }
    }

    resume();
    worker
        .request_disconnect()
        .expect("idle SSH worker should accept disconnect command");
    let disconnected = timeout(Duration::from_secs(2), async {
        loop {
            match events.recv().await {
                Some(SshSessionEvent::Disconnected) => break Some(SshSessionEvent::Disconnected),
                Some(SshSessionEvent::Failed(message)) => {
                    panic!("idle SSH worker failed during disconnect: {message}")
                }
                Some(_) => {}
                None => break None,
            }
        }
    })
    .await
    .expect("idle SSH worker should disconnect promptly");
    assert_eq!(disconnected, Some(SshSessionEvent::Disconnected));
    worker
        .shutdown()
        .await
        .expect("idle SSH worker should join cleanly");

    let sessions = server_task
        .await
        .expect("test SSH accept task should finish");
    for session in sessions {
        session.abort();
        let _ = session.await;
    }
}

#[tokio::test]
async fn commands_queued_during_authentication_do_not_cancel_the_worker() {
    let mut rng = StdRng::seed_from_u64(7);
    let host_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test host key should be generated");
    let server_config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(1),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys: vec![host_key],
        ..server::Config::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test SSH listener should bind");
    let address = listener
        .local_addr()
        .expect("test SSH listener should have an address");
    let server_task = tokio::spawn(async move {
        let mut sessions = Vec::new();
        for _ in 0..2 {
            let (stream, _) = listener
                .accept()
                .await
                .expect("test SSH connection should be accepted");
            let session =
                server::run_stream(server_config.clone(), stream, TestServer::password_only())
                    .await
                    .expect("test SSH session should start");
            sessions.push(tokio::spawn(session));
        }
        sessions
    });

    let mut profile = test_profile("pre-auth-command", address.ip().to_string());
    profile.ssh_mut().expect("test profile should use SSH").port = address.port();
    profile
        .ssh_mut()
        .expect("test profile should use SSH")
        .host_key_fingerprint = Some(
        probe_host_key(&profile)
            .await
            .expect("unknown host-key probe should return the rejected fingerprint")
            .fingerprint,
    );

    let (worker, mut events) = SshSessionHandle::spawn(
        &Handle::current(),
        Uuid::new_v4(),
        profile,
        Zeroizing::new(TEST_PASSWORD.to_owned()),
        120,
        36,
    );
    worker
        .request_send(b"ignored-before-auth\r".to_vec())
        .expect("connecting worker should accept bounded terminal input");
    worker
        .request_list_sftp(1, "/ignored-before-auth".to_owned())
        .expect("connecting worker should accept bounded SFTP input");

    let connected = timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("pre-auth commands must not prevent SSH connection");
    assert_eq!(connected, Some(SshSessionEvent::Connected));

    worker
        .request_disconnect()
        .expect("connected worker should accept disconnect command");
    let disconnected = timeout(Duration::from_secs(2), async {
        loop {
            match events.recv().await {
                Some(SshSessionEvent::Disconnected) => break,
                Some(SshSessionEvent::Failed(message)) => {
                    panic!("SSH worker failed during disconnect: {message}")
                }
                Some(_) => {}
                None => panic!("SSH worker event stream closed before disconnect"),
            }
        }
    })
    .await;
    assert!(
        disconnected.is_ok(),
        "SSH worker should disconnect promptly"
    );
    worker
        .shutdown()
        .await
        .expect("SSH worker should join cleanly after disconnect");

    let sessions = server_task
        .await
        .expect("test SSH accept task should finish");
    for session in sessions {
        session.abort();
        let _ = session.await;
    }
}

#[test]
fn host_key_policy_rejects_unknown_and_mismatched_keys() {
    let actual = "SHA256:known-key";
    assert!(!fingerprint_is_trusted(None, actual));
    assert!(!fingerprint_is_trusted(Some("SHA256:other-key"), actual));
    assert!(fingerprint_is_trusted(Some(actual), actual));
}

#[test]
fn host_key_error_distinguishes_unknown_and_changed_keys() {
    let unknown = SshError::HostKeyRejected {
        expected: None,
        actual: "SHA256:new".into(),
        public_key: None,
    };
    assert!(unknown.to_string().contains("not trusted"));

    let changed = SshError::HostKeyRejected {
        expected: Some("SHA256:old".into()),
        actual: "SHA256:new".into(),
        public_key: None,
    };
    let message = changed.to_string();
    assert!(message.contains("mismatch"));
    assert!(message.contains("SHA256:old"));
    assert!(message.contains("SHA256:new"));
}

#[test]
fn client_keepalive_bounds_idle_session_lifetime() {
    let config = client_config();
    assert_eq!(config.keepalive_interval, Some(KEEPALIVE_INTERVAL));
    assert_eq!(config.keepalive_max, KEEPALIVE_MAX);
    assert_eq!(config.inactivity_timeout, Some(INACTIVITY_TIMEOUT));
}

#[test]
fn worker_errors_are_bounded_on_character_boundaries() {
    let error = anyhow::anyhow!("{}", "界".repeat(MAX_ERROR_CHARS + 20));
    let message = bounded_error_message(&error);
    assert_eq!(message.chars().count(), MAX_ERROR_CHARS + 3);
    assert!(message.ends_with("..."));
}

#[tokio::test]
async fn probe_then_password_login_preserves_host_key_verification() {
    use axssh_core::terminal_dimensions::{TerminalGridMetrics, TerminalSize};

    let mut rng = StdRng::seed_from_u64(42);
    let host_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test host key should be generated");
    let expected_fingerprint = host_key
        .public_key()
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    let server_config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(1),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys: vec![host_key],
        ..server::Config::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test SSH listener should bind");
    let address = listener
        .local_addr()
        .expect("test SSH listener should have an address");
    let (window_size_tx, mut window_size_rx) = tokio::sync::watch::channel(None);
    let server_task = tokio::spawn(async move {
        let mut sessions = Vec::new();
        for _ in 0..4 {
            let (stream, _) = listener
                .accept()
                .await
                .expect("test SSH connection should be accepted");
            let session = server::run_stream(
                server_config.clone(),
                stream,
                TestServer {
                    window_size: Some(window_size_tx.clone()),
                    ..TestServer::password_only()
                },
            )
            .await
            .expect("test SSH session should start");
            sessions.push(tokio::spawn(session));
        }
        sessions
    });

    let mut profile = test_profile("test", address.ip().to_string());
    profile.ssh_mut().expect("test profile should use SSH").port = address.port();
    let fingerprint = probe_host_key(&profile)
        .await
        .expect("unknown host-key probe should return the rejected fingerprint")
        .fingerprint;
    assert_eq!(fingerprint, expected_fingerprint);

    profile
        .ssh_mut()
        .expect("test profile should use SSH")
        .host_key_fingerprint = Some(fingerprint);
    let connection = SshConnection::connect(&profile, Zeroizing::new(TEST_PASSWORD.to_owned()))
        .await
        .expect("trusted host with valid password should authenticate");
    assert!(!connection.is_closed());
    timeout(Duration::from_secs(2), connection.measure_latency())
        .await
        .expect("trusted server should answer latency request")
        .expect("REQUEST_FAILURE is a valid RTT response");
    connection
        .disconnect()
        .await
        .expect("authenticated test connection should disconnect");
    assert!(
        timeout(Duration::from_secs(2), connection.measure_latency())
            .await
            .expect("closed transport should reject promptly")
            .is_err()
    );

    let (failed_worker, mut failed_events) = SshSessionHandle::spawn(
        &Handle::current(),
        Uuid::new_v4(),
        profile.clone(),
        Zeroizing::new("incorrect-password".to_owned()),
        120,
        36,
    );
    let authentication_failed = timeout(Duration::from_secs(2), failed_events.recv())
        .await
        .expect("SSH worker should report authentication failure promptly");
    assert_eq!(
        authentication_failed,
        Some(SshSessionEvent::AuthenticationFailed)
    );
    failed_worker
        .shutdown()
        .await
        .expect("failed authentication worker should join cleanly");

    let (worker, mut events) = SshSessionHandle::spawn(
        &Handle::current(),
        Uuid::new_v4(),
        profile,
        Zeroizing::new(TEST_PASSWORD.to_owned()),
        120,
        36,
    );
    let connected = timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("SSH worker should report connection promptly");
    assert_eq!(connected, Some(SshSessionEvent::Connected));
    let size = TerminalGridMetrics::from_physical_cells(100, 30, 9.4, 18.6)
        .unwrap()
        .size();
    worker
        .request_resize_with_pixels(
            size.columns(),
            size.rows(),
            size.pixel_width(),
            size.pixel_height(),
        )
        .expect("SSH worker should accept terminal resize");
    let resized = timeout(Duration::from_secs(2), async {
        loop {
            match events.recv().await {
                Some(SshSessionEvent::LatencyMeasured { .. }) => {}
                event => break event,
            }
        }
    })
    .await
    .expect("SSH worker should report terminal resize promptly");
    assert_eq!(
        resized,
        Some(SshSessionEvent::Resized {
            columns: 100,
            rows: 30,
        })
    );
    let received_size = timeout(
        Duration::from_secs(2),
        window_size_rx.wait_for(Option::is_some),
    )
    .await
    .expect("peer should receive window-change promptly")
    .expect("peer should keep the window size channel alive");
    assert_eq!(
        *received_size,
        Some(TerminalSize::backend_with_pixels(100, 30, 940, 558))
    );
    drop(received_size);
    worker
        .request_send(b"whoami\r".to_vec())
        .expect("SSH worker should accept terminal input");
    let output = timeout(Duration::from_secs(2), async {
        loop {
            match events.recv().await {
                Some(SshSessionEvent::Output(output))
                    if String::from_utf8_lossy(&output.data).contains("echo: whoami") =>
                {
                    break output.data;
                }
                Some(SshSessionEvent::Failed(message)) => {
                    panic!("SSH worker failed while waiting for shell output: {message}")
                }
                Some(_) => {}
                None => panic!("SSH worker event stream closed before shell output"),
            }
        }
    })
    .await
    .expect("SSH worker should return shell output");
    assert!(String::from_utf8_lossy(&output).contains("echo: whoami"));
    worker
        .request_disconnect()
        .expect("SSH worker should accept disconnect command");
    let disconnected = timeout(Duration::from_secs(2), async {
        loop {
            match events.recv().await {
                Some(SshSessionEvent::Disconnected) => break Some(SshSessionEvent::Disconnected),
                Some(SshSessionEvent::Failed(message)) => {
                    panic!("SSH worker failed during disconnect: {message}")
                }
                Some(_) => {}
                None => break None,
            }
        }
    })
    .await
    .expect("SSH worker should report disconnection promptly");
    assert_eq!(disconnected, Some(SshSessionEvent::Disconnected));
    worker
        .shutdown()
        .await
        .expect("SSH worker should join cleanly after disconnect");

    let sessions = server_task
        .await
        .expect("test SSH accept task should finish");
    for session in sessions {
        session.abort();
        match session.await {
            Err(error) if error.is_cancelled() => {}
            Err(error) => panic!("test SSH server task failed: {error}"),
            Ok(Ok(())) => {}
            Ok(Err(_)) => {}
        }
    }
}

#[tokio::test]
async fn x11_request_does_not_prepare_a_local_server_before_a_remote_channel_opens() {
    let mut rng = StdRng::seed_from_u64(91);
    let host_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test host key should be generated");
    let expected_fingerprint = host_key
        .public_key()
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    let server_config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(1),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys: vec![host_key],
        ..server::Config::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test SSH listener should bind");
    let address = listener
        .local_addr()
        .expect("test SSH listener should have an address");
    let (x11_request_tx, mut x11_request_rx) = mpsc::unbounded_channel();
    let server_task = tokio::spawn(async move {
        for _ in 0..2 {
            let (stream, _) = listener
                .accept()
                .await
                .expect("test SSH connection should be accepted");
            let handler = TestServer {
                expected_public_key: None,
                send_initial_prompt: true,
                x11_requests: Some(x11_request_tx.clone()),
                pty_modes: None,
                environment_requests: None,
                window_size: None,
                forward_startup: None,
            };
            tokio::spawn(
                server::run_stream(server_config.clone(), stream, handler)
                    .await
                    .expect("test SSH session should start"),
            );
        }
    });

    let mut profile = test_profile("x11-lazy", address.ip().to_string());
    {
        let ssh = profile.ssh_mut().expect("test profile should use SSH");
        ssh.port = address.port();
        ssh.x11_forwarding = X11ForwardingMode::Trusted;
    }
    let fingerprint = probe_host_key(&profile)
        .await
        .expect("unknown host-key probe should return the rejected fingerprint")
        .fingerprint;
    assert_eq!(fingerprint, expected_fingerprint);
    profile
        .ssh_mut()
        .expect("test profile should use SSH")
        .host_key_fingerprint = Some(fingerprint);

    let x11_settings = X11Settings {
        provider: X11ServerProvider::Custom,
        app_path: "/definitely/not/an/axssh-x-server".to_owned(),
        launch_on_connect: true,
        allow_no_auth: false,
        ..X11Settings::default()
    };
    let (worker, mut events) = SshSessionHandle::spawn_with_x11_settings(
        &Handle::current(),
        Uuid::new_v4(),
        profile,
        Zeroizing::new(TEST_PASSWORD.to_owned()),
        120,
        36,
        x11_settings,
    );

    let connected = timeout(Duration::from_secs(2), async {
        loop {
            match events.recv().await {
                Some(SshSessionEvent::Connected) => break true,
                Some(SshSessionEvent::X11ForwardingEnabled) => {}
                Some(SshSessionEvent::Failed(message)) => {
                    panic!("SSH worker failed before opening its shell: {message}")
                }
                Some(_) => {}
                None => break false,
            }
        }
    })
    .await
    .expect("SSH worker should connect without a local X server");
    assert!(connected);
    timeout(Duration::from_secs(2), x11_request_rx.recv())
        .await
        .expect("server should receive the X11 forwarding request")
        .expect("X11 request sender should remain open");

    worker
        .request_disconnect()
        .expect("worker should accept a disconnect request");
    worker
        .shutdown()
        .await
        .expect("worker should join after disconnect");
    server_task.abort();
    let _ = server_task.await;
}

#[tokio::test]
async fn private_key_login_opens_interactive_shell() {
    let mut rng = StdRng::seed_from_u64(84);
    let host_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test host key should be generated");
    let user_key = russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
        .expect("test user key should be generated");
    let expected_fingerprint = host_key
        .public_key()
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    let expected_public_key = user_key.public_key().clone();
    let key_path = std::env::temp_dir().join(format!("ax-ssh-user-key-{}", uuid::Uuid::new_v4()));
    std::fs::write(
        &key_path,
        user_key
            .to_openssh(russh::keys::ssh_key::LineEnding::LF)
            .expect("test private key should encode")
            .as_bytes(),
    )
    .expect("test private key should be written");

    let server_config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(1),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys: vec![host_key],
        ..server::Config::default()
    });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test SSH listener should bind");
    let address = listener
        .local_addr()
        .expect("test SSH listener should have an address");
    let server_task = tokio::spawn(async move {
        let mut sessions = Vec::new();
        for _ in 0..2 {
            let (stream, _) = listener
                .accept()
                .await
                .expect("test SSH connection should be accepted");
            let session = server::run_stream(
                server_config.clone(),
                stream,
                TestServer {
                    expected_public_key: Some(expected_public_key.clone()),
                    send_initial_prompt: true,
                    x11_requests: None,
                    pty_modes: None,
                    environment_requests: None,
                    window_size: None,
                    forward_startup: None,
                },
            )
            .await
            .expect("test SSH session should start");
            sessions.push(tokio::spawn(session));
        }
        sessions
    });

    let mut profile = test_profile("key-test", address.ip().to_string());
    {
        let ssh = profile.ssh_mut().expect("test profile should use SSH");
        ssh.port = address.port();
        ssh.auth = AuthMethod::PrivateKey {
            path: key_path.clone(),
        };
    }
    let fingerprint = probe_host_key(&profile)
        .await
        .expect("unknown host-key probe should return the rejected fingerprint")
        .fingerprint;
    assert_eq!(fingerprint, expected_fingerprint);
    profile
        .ssh_mut()
        .expect("test profile should use SSH")
        .host_key_fingerprint = Some(fingerprint);

    let (worker, mut events) = SshSessionHandle::spawn(
        &Handle::current(),
        Uuid::new_v4(),
        profile,
        Zeroizing::new(String::new()),
        120,
        36,
    );
    let connected = timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("private-key worker should connect promptly");
    assert_eq!(connected, Some(SshSessionEvent::Connected));
    worker
        .request_send(b"id\r".to_vec())
        .expect("private-key shell should accept input");
    timeout(Duration::from_secs(2), async {
        loop {
            if let Some(SshSessionEvent::Output(output)) = events.recv().await
                && String::from_utf8_lossy(&output.data).contains("echo: id")
            {
                break;
            }
        }
    })
    .await
    .expect("private-key shell should return output");
    worker
        .shutdown()
        .await
        .expect("private-key worker should shut down cleanly");

    let sessions = server_task
        .await
        .expect("test SSH accept task should finish");
    for session in sessions {
        session.abort();
        let _ = session.await;
    }
    std::fs::remove_file(key_path).expect("test private key should be removed");
}

const FORWARD_FIXTURE_PORT: u16 = 45138;
const FORWARD_FIXTURE_SOCKET: &str = "/tmp/axssh-fixture.sock";

async fn forward_tool(worker: &SshSessionHandle, tool: SshTool) -> SshToolResult {
    worker.request_tool(tool).unwrap().await.unwrap().unwrap()
}

#[tokio::test]
async fn ssh_tools_execute_and_forward_on_the_trusted_terminal_worker() {
    use tokio::io::AsyncReadExt;

    timeout(Duration::from_secs(15), async {
        let mut rng = StdRng::seed_from_u64(305);
        let key =
            russh::keys::PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut profile = test_profile("SSH tools fixture", address.ip().to_string());
        let ssh = profile.ssh_mut().unwrap();
        ssh.port = address.port();
        ssh.host_key_fingerprint = Some(key.public_key().fingerprint(HashAlg::Sha256).to_string());
        ssh.x11_forwarding = axssh_config::config::X11ForwardingMode::Off;
        let (send_peer, receive_peer) = tokio::sync::oneshot::channel();
        let startup = Arc::new(ForwardStartup::default());
        let server_startup = startup.clone();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let config = Arc::new(server::Config {
                keys: vec![key],
                ..Default::default()
            });
            let session = server::run_stream(
                config,
                stream,
                TestServer {
                    forward_startup: Some(server_startup),
                    ..TestServer::password_only()
                },
            )
            .await
            .unwrap();
            assert!(send_peer.send(session.handle()).is_ok());
            session.await
        });
        let (worker, mut events) = SshSessionHandle::spawn(
            &Handle::current(),
            Uuid::new_v4(),
            profile,
            Zeroizing::new(TEST_PASSWORD.to_owned()),
            80,
            24,
        );
        loop {
            match events.recv().await {
                Some(SshSessionEvent::Connected) => break,
                Some(SshSessionEvent::Failed(error)) => panic!("test connection failed: {error}"),
                None => panic!("worker closed before connecting"),
                _ => {}
            }
        }
        let peer = receive_peer.await.unwrap();
        assert!(matches!(
            peer.channel_open_agent().await,
            Err(russh::Error::ChannelOpenFailure(
                ChannelOpenFailure::AdministrativelyProhibited
            ))
        ));
        let command = worker
            .request_tool(SshTool::Execute {
                command: "fixture-command".to_owned(),
            })
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        match command {
            SshToolResult::Command {
                stdout,
                stderr,
                exit_status,
                exit_signal,
                truncated,
            } => {
                assert_eq!(stdout, b"standard output");
                assert_eq!(stderr, b"standard error");
                assert_eq!(exit_status, Some(7));
                assert!(!exit_signal);
                assert!(!truncated);
            }
            _ => panic!("expected a command result"),
        }
        let forward = worker
            .request_tool(SshTool::StartForward(ForwardRule::Local {
                listen: ForwardListener::Tcp(0),
                target: ForwardTarget::Tcp {
                    host: "fixture.invalid".to_owned(),
                    port: 8080,
                },
            }))
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        let SshToolResult::Forward(ForwardRule::Local {
            listen: ForwardListener::Tcp(port),
            ..
        }) = forward
        else {
            panic!("expected a bound listener");
        };
        let mut client = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        let mut output = Vec::new();
        client.read_to_end(&mut output).await.unwrap();
        assert_eq!(output, b"forwarded bytes");
        let requested = ForwardRule::Local {
            listen: ForwardListener::Tcp(0),
            target: ForwardTarget::Tcp {
                host: "fixture.invalid".to_owned(),
                port: 8080,
            },
        };
        assert!(matches!(
            forward_tool(&worker, SshTool::ForwardRuleStatus(requested.clone())).await,
            SshToolResult::Forward(ForwardRule::Local { listen: ForwardListener::Tcp(actual), .. })
                if actual == port
        ));
        assert!(matches!(
            forward_tool(&worker, SshTool::EnsureForward(requested)).await,
            SshToolResult::Forward(ForwardRule::Local { listen: ForwardListener::Tcp(actual), .. })
                if actual == port
        ));
        assert!(matches!(
            forward_tool(
                &worker,
                SshTool::ForwardRuleStatus(ForwardRule::Dynamic { port: 0 })
            )
            .await,
            SshToolResult::ForwardStopped
        ));
        let second_forward = forward_tool(
            &worker,
            SshTool::StartForward(ForwardRule::Local {
                listen: ForwardListener::Tcp(0),
                target: ForwardTarget::Tcp {
                    host: "fixture.invalid".to_owned(),
                    port: 8080,
                },
            }),
        )
        .await;
        let SshToolResult::Forward(ForwardRule::Local {
            listen: ForwardListener::Tcp(second_port),
            ..
        }) = second_forward
        else {
            panic!("expected a second bound listener");
        };
        let mut second_client = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, second_port))
            .await
            .unwrap();
        let mut second_output = Vec::new();
        second_client.read_to_end(&mut second_output).await.unwrap();
        assert_eq!(second_output, b"forwarded bytes");
        assert!(matches!(
            forward_tool(
                &worker,
                SshTool::StopForwardRule(ForwardRule::Local {
                    listen: ForwardListener::Tcp(port),
                    target: ForwardTarget::Tcp {
                        host: "fixture.invalid".to_owned(),
                        port: 8080,
                    },
                })
            )
            .await,
            SshToolResult::Forward(_) | SshToolResult::Forwarding(_)
        ));
        assert!(
            TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
                .await
                .is_err()
        );
        let mut remaining_client = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, second_port))
            .await
            .unwrap();
        let mut remaining_output = Vec::new();
        remaining_client
            .read_to_end(&mut remaining_output)
            .await
            .unwrap();
        assert_eq!(remaining_output, b"forwarded bytes");
        assert!(matches!(
            forward_tool(&worker, SshTool::StopForward).await,
            SshToolResult::ForwardStopped
        ));
        assert!(
            TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
                .await
                .is_err()
        );
        exercise_dynamic_forward(&worker).await;
        exercise_remote_start_cancellation(&worker, &peer, &startup, &mut events).await;
        startup.release.notify_one();
        exercise_remote_forward(&worker, &peer).await;
        #[cfg(unix)]
        exercise_unix_forward(&worker, &peer).await;
        let final_forward = forward_tool(
            &worker,
            SshTool::StartForward(ForwardRule::Dynamic { port: 0 }),
        )
        .await;
        let SshToolResult::Forward(ForwardRule::Dynamic { port }) = final_forward else {
            panic!("expected an allocated dynamic port");
        };
        worker.shutdown().await.unwrap();
        assert!(
            TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
                .await
                .is_err()
        );
        match server.await.unwrap() {
            Ok(()) => {}
            Err(russh::Error::IO(error))
                if error.kind() == std::io::ErrorKind::ConnectionReset
                    || (cfg!(windows) && error.kind() == std::io::ErrorKind::ConnectionAborted) => {
            }
            Err(error) => panic!("unexpected peer shutdown error: {error}"),
        }
    })
    .await
    .expect("SSH tools fixture must complete");
}

async fn exercise_dynamic_forward(worker: &SshSessionHandle) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let result = forward_tool(
        worker,
        SshTool::StartForward(ForwardRule::Dynamic { port: 0 }),
    )
    .await;
    let SshToolResult::Forward(ForwardRule::Dynamic { port }) = result else {
        panic!("expected a dynamic listener");
    };
    let mut socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    socket.write_all(&[5, 1, 0]).await.unwrap();
    let mut methods = [0u8; 2];
    socket.read_exact(&mut methods).await.unwrap();
    assert_eq!(methods, [5, 0]);
    let host = b"fixture.invalid";
    let mut connect = vec![5, 1, 0, 3, host.len() as u8];
    connect.extend_from_slice(host);
    connect.extend_from_slice(&8080u16.to_be_bytes());
    socket.write_all(&connect).await.unwrap();
    let mut response = [0u8; 10];
    socket.read_exact(&mut response).await.unwrap();
    assert_eq!(response[0..4], [5, 0, 0, 1]);
    let mut body = Vec::new();
    socket.read_to_end(&mut body).await.unwrap();
    assert_eq!(body, b"forwarded bytes");
    assert!(matches!(
        forward_tool(worker, SshTool::StopForward).await,
        SshToolResult::ForwardStopped
    ));
}

async fn exercise_remote_start_cancellation(
    worker: &SshSessionHandle,
    peer: &server::Handle,
    startup: &ForwardStartup,
    events: &mut mpsc::Receiver<SshSessionEvent>,
) {
    let surviving = ForwardRule::Dynamic { port: 0 };
    let SshToolResult::Forward(surviving_listener) =
        forward_tool(worker, SshTool::EnsureForward(surviving.clone())).await
    else {
        panic!("expected an unrelated listener");
    };
    let remote = ForwardRule::Remote {
        listen: ForwardListener::Tcp(0),
        target: ForwardTarget::Tcp {
            host: "127.0.0.1".to_owned(),
            port: 8080,
        },
    };
    let started = worker
        .request_tool(SshTool::StartForward(remote.clone()))
        .unwrap();
    startup.requested.notified().await;
    assert!(matches!(
        forward_tool(worker, SshTool::ForwardRuleStatus(remote.clone())).await,
        SshToolResult::ForwardStarting
    ));
    let stopped = worker
        .request_tool(SshTool::StopForwardRule(remote.clone()))
        .unwrap();
    assert!(matches!(
        forward_tool(worker, SshTool::ForwardRuleStatus(remote.clone())).await,
        SshToolResult::ForwardStopped
    ));
    let retry = worker.request_tool(SshTool::EnsureForward(remote)).unwrap();
    assert!(retry.await.unwrap().is_err());

    startup.release.notify_one();
    assert!(started.await.unwrap().is_err());
    startup.cancelled.notified().await;
    assert!(matches!(
        stopped.await.unwrap().unwrap(),
        SshToolResult::Forward(rule) if rule == surviving_listener
    ));
    assert!(matches!(
        peer.channel_open_forwarded_tcpip(
            "127.0.0.1",
            u32::from(FORWARD_FIXTURE_PORT),
            "127.0.0.1",
            0
        )
        .await,
        Err(russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited
        ))
    ));
    assert!(matches!(
        forward_tool(worker, SshTool::ForwardRuleStatus(surviving)).await,
        SshToolResult::Forward(rule) if rule == surviving_listener
    ));
    worker.request_send(b"after-stop\r".to_vec()).unwrap();
    while let Some(event) = events.recv().await {
        if let SshSessionEvent::Output(output) = event
            && String::from_utf8_lossy(&output.data).contains("echo: after-stop")
        {
            return;
        }
    }
    panic!("terminal stopped before returning input");
}

async fn exercise_remote_forward(worker: &SshSessionHandle, peer: &server::Handle) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let port = u32::from(FORWARD_FIXTURE_PORT);
    assert!(matches!(
        peer.channel_open_forwarded_tcpip("127.0.0.1", port, "127.0.0.1", 0)
            .await,
        Err(russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited
        ))
    ));
    assert!(matches!(
        peer.channel_open_forwarded_streamlocal(FORWARD_FIXTURE_SOCKET)
            .await,
        Err(russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited
        ))
    ));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local_port = listener.local_addr().unwrap().port();
    let target = ForwardTarget::Tcp {
        host: "127.0.0.1".to_owned(),
        port: local_port,
    };
    let result = forward_tool(
        worker,
        SshTool::StartForward(ForwardRule::Remote {
            listen: ForwardListener::Tcp(0),
            target: target.clone(),
        }),
    )
    .await;
    assert!(matches!(
        result,
        SshToolResult::Forward(ForwardRule::Remote {
            listen: ForwardListener::Tcp(FORWARD_FIXTURE_PORT),
            ..
        })
    ));
    assert!(matches!(
        peer.channel_open_forwarded_tcpip("0.0.0.0", port, "127.0.0.1", 12345)
            .await,
        Err(russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited
        ))
    ));
    assert!(matches!(
        peer.channel_open_forwarded_tcpip("127.0.0.1", port + 1, "127.0.0.1", 12345)
            .await,
        Err(russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited
        ))
    ));

    assert!(matches!(
        peer.channel_open_forwarded_tcpip("127.0.0.1", port, "192.0.2.10", 12345)
            .await,
        Err(russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited
        ))
    ));
    let forwarded = peer
        .channel_open_forwarded_tcpip("127.0.0.1", port, "127.0.0.1", 12345)
        .await
        .unwrap();
    let mut stream = forwarded.into_stream();
    let (mut local, _) = listener.accept().await.unwrap();
    stream.write_all(b"hello").await.unwrap();
    let mut bytes = [0; 5];
    local.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"hello");
    local.write_all(b"world").await.unwrap();
    stream.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"world");
    assert!(matches!(
        forward_tool(worker, SshTool::StopForward).await,
        SshToolResult::ForwardStopped
    ));
    assert!(matches!(
        peer.channel_open_forwarded_tcpip("127.0.0.1", port, "127.0.0.1", 12345)
            .await,
        Err(russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited
        ))
    ));

    assert!(matches!(
        forward_tool(
            worker,
            SshTool::StartForward(ForwardRule::Remote {
                listen: ForwardListener::UnixSocket(FORWARD_FIXTURE_SOCKET.to_owned()),
                target,
            })
        )
        .await,
        SshToolResult::Forward(ForwardRule::Remote { .. })
    ));
    let forwarded = peer
        .channel_open_forwarded_streamlocal(FORWARD_FIXTURE_SOCKET)
        .await
        .unwrap();
    let (mut local, _) = listener.accept().await.unwrap();
    local.write_all(b"socket-to-tcp").await.unwrap();
    let mut stream = forwarded.into_stream();
    let mut bytes = [0; 13];
    stream.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"socket-to-tcp");
    assert!(matches!(
        forward_tool(worker, SshTool::StopForward).await,
        SshToolResult::ForwardStopped
    ));
    assert!(matches!(
        peer.channel_open_forwarded_streamlocal(FORWARD_FIXTURE_SOCKET)
            .await,
        Err(russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited
        ))
    ));
}

#[cfg(unix)]
async fn exercise_unix_forward(worker: &SshSessionHandle, peer: &server::Handle) {
    use std::os::unix::fs::DirBuilderExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let id = Uuid::new_v4().simple().to_string();
    let directory = std::path::Path::new("/tmp").join(format!("axssh-{}", &id[..12]));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&directory)
        .unwrap();
    let path = directory.join("local.sock");
    let local_path = path.to_str().unwrap().to_owned();
    std::fs::write(&path, b"existing file").unwrap();
    let conflict = worker
        .request_tool(SshTool::StartForward(ForwardRule::Local {
            listen: ForwardListener::UnixSocket(local_path.clone()),
            target: ForwardTarget::UnixSocket(FORWARD_FIXTURE_SOCKET.to_owned()),
        }))
        .unwrap()
        .await
        .unwrap();
    assert!(conflict.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"existing file");
    std::fs::remove_file(&path).unwrap();
    let remote_path = FORWARD_FIXTURE_SOCKET.to_owned();
    let result = forward_tool(
        worker,
        SshTool::StartForward(ForwardRule::Local {
            listen: ForwardListener::UnixSocket(local_path.clone()),
            target: ForwardTarget::UnixSocket(remote_path.clone()),
        }),
    )
    .await;
    assert!(matches!(
        result,
        SshToolResult::Forward(ForwardRule::Local { .. })
    ));
    let mut client = tokio::net::UnixStream::connect(&path).await.unwrap();
    let mut output = Vec::new();
    client.read_to_end(&mut output).await.unwrap();
    assert_eq!(output, b"socket bytes");
    assert!(matches!(
        forward_tool(worker, SshTool::StopForward).await,
        SshToolResult::ForwardStopped
    ));
    assert!(!path.exists());

    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let result = forward_tool(
        worker,
        SshTool::StartForward(ForwardRule::Remote {
            listen: ForwardListener::UnixSocket(remote_path.clone()),
            target: ForwardTarget::UnixSocket(local_path),
        }),
    )
    .await;
    assert!(matches!(
        result,
        SshToolResult::Forward(ForwardRule::Remote { .. })
    ));
    let forwarded = peer
        .channel_open_forwarded_streamlocal(remote_path)
        .await
        .unwrap();
    let (mut local, _) = listener.accept().await.unwrap();
    local.write_all(b"socket-to-socket").await.unwrap();
    let mut bytes = [0; 16];
    forwarded
        .into_stream()
        .read_exact(&mut bytes)
        .await
        .unwrap();
    assert_eq!(&bytes, b"socket-to-socket");
    assert!(matches!(
        forward_tool(worker, SshTool::StopForward).await,
        SshToolResult::ForwardStopped
    ));
    drop(listener);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(directory).unwrap();
}
