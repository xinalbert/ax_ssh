use std::time::Duration;

use axssh_config::config::{AppearanceSettings, TerminalSettings};
use axssh_terminal::terminal::TerminalQueryPalette;
use rand::{SeedableRng as _, rngs::StdRng};
use russh::keys::{Algorithm, HashAlg, PrivateKey};
use russh::server;
use tokio::{net::TcpListener, time::timeout};

use super::super::{Intent, Launch, Session, TerminalOptions};
use super::*;

#[test]
fn preview_requires_confirmation_for_unknown_keys_and_blocks_conflicts() {
    let mut probe = HostKeyProbe {
        fingerprint: "observed".into(),
        decision: TrustDecision::Unknown,
        public_key: None,
    };
    assert_eq!(classify_host(&probe, None).unwrap(), HostTrust::ConfirmOnce);
    assert_eq!(
        classify_host(&probe, Some("observed")).unwrap(),
        HostTrust::Known
    );
    assert!(classify_host(&probe, Some("different")).is_err());
    probe.decision = TrustDecision::Trusted;
    assert_eq!(classify_host(&probe, None).unwrap(), HostTrust::Known);
    assert!(classify_host(&probe, Some("different")).is_err());
    for decision in [TrustDecision::Changed, TrustDecision::Revoked] {
        probe.decision = decision;
        assert!(classify_host(&probe, Some("observed")).is_err());
    }
}

#[tokio::test]
async fn sftp_readiness_keeps_the_initial_page_until_connected() {
    let (send, mut events) = mpsc::channel(4);
    let page = SftpBrowserEvent::DirectoryPage {
        request_id: None,
        path: "/srv/files".into(),
        entries: Vec::new(),
        append: false,
        has_more: true,
        truncated: false,
    };
    for event in [
        SshSessionEvent::Authenticated,
        SshSessionEvent::Sftp(page.clone()),
        SshSessionEvent::Connected,
    ] {
        send.send(event).await.unwrap();
    }
    let policy = axssh_config::config::SftpTransferSettings::default().policy(None);
    match await_ready(&mut events, Target::Sftp(policy)).await {
        Arrival::Connected(Some(initial)) => assert_eq!(initial, page),
        _ => panic!("initial SFTP listing must reach the file browser"),
    }
}

struct EchoShell {
    plain: bool,
}

impl server::Handler for EchoShell {
    type Error = russh::Error;

    async fn auth_password(
        &mut self,
        user: &str,
        password: &str,
    ) -> Result<server::Auth, Self::Error> {
        Ok(if user == "preview-fixture" && password == "fixture-only" {
            server::Auth::Accept
        } else {
            server::Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        _: russh::Channel<server::Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: russh::ChannelId,
        _: &str,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: &[(russh::Pty, u32)],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)
    }

    async fn env_request(
        &mut self,
        _: russh::ChannelId,
        name: &str,
        value: &str,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if name == "TERM_PROGRAM" {
            self.plain = value == "AxSSH";
        }
        Ok(())
    }
    async fn shell_request(
        &mut self,
        channel: russh::ChannelId,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        assert!(self.plain);
        session.channel_success(channel)
    }

    async fn data(
        &mut self,
        channel: russh::ChannelId,
        data: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.data(channel, data.to_vec())
    }
}

#[tokio::test]
async fn saved_ssh_profile_uses_a_real_shell_and_joins_on_close() {
    let key = PrivateKey::random(&mut StdRng::seed_from_u64(301), Algorithm::Ed25519).unwrap();
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let mut profile = SessionProfile::new("SSH preview fixture", "127.0.0.1", "preview-fixture");
    let config = profile.ssh_mut().unwrap();
    config.port = listener.local_addr().unwrap().port();
    config.host_key_fingerprint = Some(key.public_key().fingerprint(HashAlg::Sha256).to_string());
    let peer = tokio::spawn(async move {
        let config = Arc::new(server::Config {
            keys: vec![key],
            ..server::Config::default()
        });
        // The preflight probe and the authenticated shell use independent handshakes.
        for _ in 0..2 {
            let (stream, _) = listener.accept().await.unwrap();
            if let Ok(session) =
                server::run_stream(config.clone(), stream, EchoShell { plain: false }).await
            {
                let _connection_closed = session.await;
            }
        }
    });

    let workers = Arc::new(Semaphore::new(1));
    let (job, mut ui) = prepare(profile, Arc::new(Semaphore::new(1))).unwrap();
    let mut session = Session::start(
        &tokio::runtime::Handle::current(),
        workers.clone().try_acquire_owned().unwrap(),
        TerminalOptions::new(
            &TerminalSettings::default(),
            TerminalQueryPalette::default(),
            &AppearanceSettings::default(),
        ),
        Launch::Ssh(Box::new(job)),
        String::new(),
        || {},
    );

    timeout(Duration::from_secs(10), async {
        loop {
            let status = ui.status.borrow_and_update().clone();
            match status {
                Status::Working(_) => ui.status.changed().await.unwrap(),
                Status::Challenge(Challenge {
                    id,
                    kind:
                        ChallengeKind::Secret {
                            kind: SecretKind::Password,
                            ..
                        },
                }) => {
                    ui.respond(id, Decision::Secret(Zeroizing::new("fixture-only".into())));
                    break;
                }
                _ => panic!("expected a password prompt for the already pinned server"),
            }
        }
        session.frames.changed().await.unwrap();
        assert!(!session.frames.borrow_and_update().as_ref().unwrap().exited);
        session
            .intents
            .send(Intent::Commit("egui-ssh-echo".into()))
            .await
            .unwrap();
        loop {
            session.frames.changed().await.unwrap();
            let frame = session.frames.borrow_and_update();
            let frame = frame.as_ref().unwrap();
            assert!(!frame.exited, "SSH closed before echoing terminal input");
            if frame.terminal.lines.iter().any(|line| {
                let row: String = line.runs.iter().map(|run| run.text.as_str()).collect();
                row.contains("egui-ssh-echo")
            }) {
                break;
            }
        }
    })
    .await
    .expect("SSH terminal round trip");

    let latency = timeout(Duration::from_secs(5), async {
        loop {
            if let Some(latency) = session.latency.snapshot()
                && latency.milliseconds > 0
            {
                break latency;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("authenticated SSH worker should publish RTT to the tab");
    assert!(!latency.updated_at.is_empty());
    session.disconnect();
    assert!(session.latency.snapshot().is_none());
    let _permit = timeout(Duration::from_secs(5), workers.acquire())
        .await
        .unwrap()
        .unwrap();
    timeout(Duration::from_secs(5), peer)
        .await
        .unwrap()
        .unwrap();
}
