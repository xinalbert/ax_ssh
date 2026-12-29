use std::time::Duration;

use axssh_config::config::{AppSettings, ForwardingPreset, ForwardingPresetMode};
use axssh_terminal::terminal::TerminalQueryPalette;
use axssh_transport::ssh::ForwardRule;
use rand::{SeedableRng as _, rngs::StdRng};
use russh::keys::{Algorithm, HashAlg, PrivateKey};
use russh::server;
use tokio::{
    net::TcpListener,
    sync::{Notify, oneshot},
    time::timeout,
};

use super::super::{Intent, Launch, RefreshPolicy, Session, TerminalOptions};
use super::*;
use crate::app::{
    forwarding,
    remote_command::{Failure, Outcome, Request},
};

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
    let (send, mut events) = mpsc::channel(5);
    let page = SftpBrowserEvent::DirectoryPage {
        request_id: None,
        path: "/".into(),
        entries: Vec::new(),
        append: false,
        has_more: true,
        truncated: false,
    };
    let recovery = SftpRecovery {
        transfer_id: Uuid::new_v4(),
        remote_path: "/srv/files/report.txt".into(),
        local_path: "/downloads/report.txt".into(),
        total_bytes: 20,
        offset: 5,
        upload: false,
        publication_uncertain: false,
    };
    for event in [
        SshSessionEvent::Authenticated,
        SshSessionEvent::Sftp(SftpBrowserEvent::Opened {
            home: "/G:/Users/alice".into(),
        }),
        SshSessionEvent::Sftp(page.clone()),
        SshSessionEvent::SftpRecovery(vec![recovery.clone()]),
        SshSessionEvent::Connected,
    ] {
        send.send(event).await.unwrap();
    }
    let policy = axssh_config::config::SftpTransferSettings::default().policy(None);
    match await_ready(
        &mut events,
        &Target::Sftp {
            policy,
            recovery_root: None,
        },
    )
    .await
    {
        Arrival::Connected {
            sftp_home,
            initial_directory: Some(initial),
            recoveries,
        } => {
            assert_eq!(sftp_home, "/G:/Users/alice");
            assert_eq!(initial, page);
            assert_eq!(recoveries, [recovery]);
        }
        _ => panic!("initial SFTP listing must reach the file browser"),
    }
}

struct EchoShell {
    kitty_graphics: bool,
    command_started: Arc<Notify>,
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

    async fn x11_request(
        &mut self,
        channel: russh::ChannelId,
        _: bool,
        _: &str,
        _: &str,
        _: u32,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.channel_failure(channel)
    }

    async fn env_request(
        &mut self,
        _: russh::ChannelId,
        name: &str,
        value: &str,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if name == "TERM_PROGRAM" {
            self.kitty_graphics = value == "AxSSH-KittyGraphics";
        }
        Ok(())
    }
    async fn shell_request(
        &mut self,
        channel: russh::ChannelId,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        assert!(self.kitty_graphics);
        session.channel_success(channel)?;
        session.data(
            channel,
            b"\x1b_Ga=T,t=d,i=10,f=24,s=1,v=1,c=1,r=1,C=1,q=2;AP8A\x1b\\\r\n".to_vec(),
        )
    }

    async fn data(
        &mut self,
        channel: russh::ChannelId,
        data: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.data(channel, data.to_vec())
    }

    async fn exec_request(
        &mut self,
        channel: russh::ChannelId,
        command: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        match command {
            command if command.starts_with(b"if [ -r /etc/os-release ];") => {
                session.channel_success(channel)?;
                session.data(channel, b"macOS 15.7.7\n".to_vec())?;
                session.exit_status_request(channel, 0)?;
                session.close(channel)?;
            }
            b"fixture-output" => {
                session.channel_success(channel)?;
                session.data(channel, b"fixture stdout".to_vec())?;
                session.extended_data(channel, 1, b"fixture stderr".to_vec())?;
                session.exit_status_request(channel, 7)?;
                session.close(channel)?;
            }
            b"fixture-pending" => {
                session.channel_success(channel)?;
                self.command_started.notify_one();
            }
            _ => session.channel_failure(channel)?,
        }
        Ok(())
    }
}

async fn run_command(session: &Session, command: &str) -> oneshot::Receiver<Outcome> {
    let (reply, result) = oneshot::channel();
    session
        .intents()
        .send(Intent::RemoteCommand(Request::Run {
            command: command.into(),
            reply,
        }))
        .await
        .unwrap();
    result
}

async fn command_result(result: oneshot::Receiver<Outcome>) -> Outcome {
    timeout(Duration::from_secs(5), result)
        .await
        .unwrap()
        .unwrap()
}

async fn forwarding_result(session: &Session, request: forwarding::Request) -> forwarding::Result {
    let (reply, result) = oneshot::channel();
    session
        .intents()
        .send(Intent::Forwarding(request, reply))
        .await
        .unwrap();
    timeout(Duration::from_secs(5), result)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn saved_ssh_profile_runs_a_shell_and_remote_commands_until_close() {
    let key = PrivateKey::random(&mut StdRng::seed_from_u64(301), Algorithm::Ed25519).unwrap();
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let mut profile = SessionProfile::new("SSH preview fixture", "127.0.0.1", "preview-fixture");
    let config = profile.ssh_mut().unwrap();
    config.x11_forwarding = X11ForwardingMode::Trusted;
    config.forward_agent = true;
    config.port = listener.local_addr().unwrap().port();
    config.host_key_fingerprint = Some(key.public_key().fingerprint(HashAlg::Sha256).to_string());
    let disabled_listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let disabled_port = disabled_listener.local_addr().unwrap().port();
    let mut disabled =
        ForwardingPreset::new(ForwardingPresetMode::Dynamic, disabled_port.to_string(), "")
            .unwrap();
    disabled.enabled = false;
    config.forwarding_history.extend([
        ForwardingPreset::new(ForwardingPresetMode::Dynamic, "0", "").unwrap(),
        disabled,
    ]);
    let command_started = Arc::new(Notify::new());
    let peer = tokio::spawn({
        let command_started = command_started.clone();
        async move {
            let config = Arc::new(server::Config {
                keys: vec![key],
                ..server::Config::default()
            });
            // The preflight probe and the authenticated shell use independent handshakes.
            for _ in 0..2 {
                let (stream, _) = listener.accept().await.unwrap();
                if let Ok(session) = server::run_stream(
                    config.clone(),
                    stream,
                    EchoShell {
                        kitty_graphics: false,
                        command_started: command_started.clone(),
                    },
                )
                .await
                {
                    let _connection_closed = session.await;
                }
            }
        }
    });

    let workers = tokio::sync::watch::Sender::new(());
    let mut detections = crate::app::system_detection::Inbox::default();
    let profile_id = profile.id;
    let context = eframe::egui::Context::default();
    let probe = detections.probe(&profile, &context).unwrap();
    let (mut job, mut ui) = prepare(profile, Arc::new(Semaphore::new(1))).unwrap();
    job.system_probe = Some(probe);
    let settings = AppSettings::default();
    let refresh = watch::Sender::new(RefreshPolicy::new(&settings.appearance, true));
    let mut session = Session::start(
        &tokio::runtime::Handle::current(),
        workers.subscribe(),
        TerminalOptions::new(
            &settings,
            TerminalQueryPalette::default(),
            refresh.subscribe(),
        ),
        Launch::Ssh(Box::new(job)),
        String::new(),
        |_| {},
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
        assert!(
            !session
                .frames
                .borrow_and_update()
                .as_ref()
                .unwrap()
                .exited()
        );
        session
            .intents()
            .send(Intent::Commit("egui-ssh-echo".into()))
            .await
            .unwrap();
        loop {
            session.frames.changed().await.unwrap();
            let frame = session.frames.borrow_and_update();
            let frame = frame.as_ref().unwrap();
            assert!(!frame.exited(), "SSH closed before echoing terminal input");
            if frame.terminal.lines.iter().any(|line| {
                let row: String = line.runs.iter().map(|run| run.text.as_str()).collect();
                row.contains("egui-ssh-echo")
            }) {
                assert!(matches!(
                    &frame.forwarding.x11,
                    Some(super::super::X11Status::Unavailable(reason))
                        if reason.as_ref() == "The SSH server rejected X11 forwarding"
                ));
                assert!(frame.forwarding.agent_unavailable);
                assert!(
                    frame
                        .terminal
                        .lines
                        .iter()
                        .flat_map(|line| &line.images)
                        .any(|span| span.tile.image.rgba.as_ref() == [0, 255, 0, 255]),
                    "the image should reach the terminal snapshot through SSH"
                );
                break;
            }
        }
    })
    .await
    .expect("SSH terminal round trip");

    let (id, detected) = timeout(Duration::from_secs(5), async {
        loop {
            if let Some(detection) = detections.take_ready().pop() {
                break detection;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("authenticated release probe");
    assert_eq!(id, profile_id);
    assert_eq!(detected.release(), "macOS 15.7.7");
    assert_eq!(detected.icon_id(), Some("macos-15"));

    let restored_port = timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(forwarding::Status::Active(rules)) =
                forwarding_result(&session, forwarding::Request::List).await
            {
                let [ForwardRule::Dynamic { port }] = rules.as_slice() else {
                    panic!("only the enabled rule should be restored");
                };
                assert_ne!(*port, 0);
                break *port;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        forwarding_result(
            &session,
            forwarding::Request::Status(ForwardRule::Dynamic {
                port: disabled_port
            })
        )
        .await,
        Ok(forwarding::Status::Stopped)
    ));
    drop(disabled_listener);
    let reserved = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let reserved_port = reserved.local_addr().unwrap().port();
    assert!(matches!(
        forwarding_result(
            &session,
            forwarding::Request::Start(ForwardRule::Dynamic {
                port: reserved_port
            })
        )
        .await,
        Err(forwarding::Failure::AddressInUse)
    ));
    drop(reserved);
    assert!(matches!(
        forwarding_result(&session, forwarding::Request::Start(ForwardRule::Dynamic { port: reserved_port })).await,
        Ok(forwarding::Status::Active(rules)) if rules == [ForwardRule::Dynamic { port: reserved_port }]
    ));
    assert!(matches!(
        forwarding_result(
            &session,
            forwarding::Request::Stop(ForwardRule::Dynamic {
                port: reserved_port
            })
        )
        .await,
        Ok(forwarding::Status::Stopped)
    ));
    let _released = TcpListener::bind(("127.0.0.1", reserved_port))
        .await
        .unwrap();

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

    let result = run_command(&session, "fixture-output").await;
    assert_eq!(
        command_result(result).await,
        Outcome::Finished {
            stdout: "fixture stdout".into(),
            stderr: "fixture stderr".into(),
            exit_status: Some(7),
            exit_signal: false,
            truncated: false,
        }
    );

    let result = run_command(&session, "fixture-pending").await;
    timeout(Duration::from_secs(5), command_started.notified())
        .await
        .unwrap();
    let (reply, cancelled) = oneshot::channel();
    session
        .intents()
        .send(Intent::RemoteCommand(Request::Cancel { reply }))
        .await
        .unwrap();
    assert_eq!(
        timeout(Duration::from_secs(5), cancelled)
            .await
            .unwrap()
            .unwrap(),
        Ok(())
    );
    assert_eq!(command_result(result).await, Outcome::Cancelled);

    let result = run_command(&session, "fixture-pending").await;
    timeout(Duration::from_secs(5), command_started.notified())
        .await
        .unwrap();
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(61)).await;
    tokio::time::resume();
    assert_eq!(command_result(result).await, Outcome::TimedOut);

    let result = run_command(&session, "fixture-pending").await;
    timeout(Duration::from_secs(5), command_started.notified())
        .await
        .unwrap();
    session.disconnect();
    assert_eq!(
        command_result(result).await,
        Outcome::Failed(Failure::Disconnected)
    );
    assert!(session.latency.snapshot().is_none());
    timeout(Duration::from_secs(5), workers.closed())
        .await
        .unwrap();
    let _released = TcpListener::bind(("127.0.0.1", restored_port))
        .await
        .unwrap();
    timeout(Duration::from_secs(5), peer)
        .await
        .unwrap()
        .unwrap();
}
