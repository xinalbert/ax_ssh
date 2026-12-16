use super::*;
use crate::local_shell::{LocalShellEvent, LocalShellHandle};
use crate::terminal_input::raw_probe::{BYTES, COMMAND, RawProbe};
use russh::keys::PrivateKey;
use std::io::ErrorKind;
use std::sync::atomic::{AtomicBool, Ordering};

struct NativePtyPeer {
    worker: Option<LocalShellHandle>,
    shutdown_started: Arc<AtomicBool>,
}

impl server::Handler for NativePtyPeer {
    type Error = anyhow::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if user == TEST_USER && password == TEST_PASSWORD {
            Auth::Accept
        } else {
            Auth::reject()
        })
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

    async fn pty_request(
        &mut self,
        channel: russh::ChannelId,
        _term: &str,
        columns: u32,
        rows: u32,
        _pixel_width: u32,
        _pixel_height: u32,
        _modes: &[(russh::Pty, u32)],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        let (worker, mut events) = LocalShellHandle::spawn("/bin/sh".into(), columns, rows);
        let handle = session.handle();
        let shutdown_started = Arc::clone(&self.shutdown_started);
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                match event {
                    LocalShellEvent::Output(output) => {
                        if handle.data(channel, output.data).await.is_err() {
                            return;
                        }
                    }
                    LocalShellEvent::Exited { .. } => {
                        shutdown_started.store(true, Ordering::Release);
                        break;
                    }
                    LocalShellEvent::Failed(_) => break,
                    _ => {}
                }
            }
            let _ = handle.close(channel).await;
        });
        self.worker = Some(worker);
        session.channel_success(channel)?;
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: russh::ChannelId,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        anyhow::ensure!(self.worker.is_some(), "client must first request a PTY");
        session.channel_success(channel)?;
        Ok(())
    }

    async fn data(
        &mut self,
        _channel: russh::ChannelId,
        data: &[u8],
        _session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        self.worker
            .as_ref()
            .context("test peer did not open a native PTY")?
            .request_send(data.to_vec())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ssh_raw_probe_roundtrips_bytes_and_restores_the_remote_pty() -> Result<()> {
    let mut rng = StdRng::seed_from_u64(630);
    let host_key =
        PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519).expect("test host key");
    let fingerprint = host_key
        .public_key()
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    let server_config = Arc::new(server::Config {
        keys: vec![host_key],
        ..server::Config::default()
    });
    for (scenario, stop_while_raw) in [
        ("initial round trip", false),
        ("disconnect in raw mode", true),
        ("round trip after disconnect", false),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .with_context(|| format!("{scenario}: bind SSH test listener"))?;
        let address = listener.local_addr().context("SSH test listener address")?;
        let mut profile = test_profile("raw-pty", address.ip().to_string());
        let connection = profile.ssh_mut().expect("test SSH profile");
        connection.port = address.port();
        connection.host_key_fingerprint = Some(fingerprint.clone());

        let shutdown_started = Arc::new(AtomicBool::new(false));
        let peer = NativePtyPeer {
            worker: None,
            shutdown_started: Arc::clone(&shutdown_started),
        };
        let (worker, mut events) = SshSessionHandle::spawn(
            &Handle::current(),
            Uuid::new_v4(),
            profile,
            Zeroizing::new(TEST_PASSWORD.to_owned()),
            80,
            24,
        );
        let mut probe = RawProbe::default();
        let client = async {
            let result = timeout(Duration::from_secs(10), async {
                while let Some(event) = events.recv().await {
                    match event {
                        SshSessionEvent::Connected => worker.request_send(COMMAND.to_vec())?,
                        SshSessionEvent::Output(output) => {
                            if probe.append(&output.data) {
                                if stop_while_raw {
                                    shutdown_started.store(true, Ordering::Release);
                                    return Ok(());
                                }
                                worker.request_send(BYTES.to_vec())?;
                            }
                        }
                        SshSessionEvent::ShellExited if !stop_while_raw => return Ok(()),
                        SshSessionEvent::ShellExited => {
                            anyhow::bail!("SSH shell exited before AXSSH_RAW_READY");
                        }
                        SshSessionEvent::Disconnected => {
                            anyhow::bail!("SSH transport disconnected")
                        }
                        SshSessionEvent::Failed(failure) => anyhow::bail!("{failure}"),
                        _ => {}
                    }
                }
                anyhow::bail!("test SSH transport closed before the shell exited")
            })
            .await;
            worker.shutdown().await.context("join SSH worker")?;
            result.context("SSH raw probe timed out")?
        };
        let server = serve_raw_probe(listener, Arc::clone(&server_config), peer);
        let (client_result, server_result) =
            tokio::join!(client, timeout(Duration::from_secs(35), server));
        let server_result = server_result
            .context("SSH test peer timed out")
            .and_then(|r| r);
        anyhow::ensure!(
            client_result.is_ok() && server_result.is_ok(),
            "{scenario} at {address}: client {client_result:#?}, server {server_result:#?}"
        );
        if !stop_while_raw {
            probe.verify();
        }
    }
    Ok(())
}

async fn serve_raw_probe(
    listener: TcpListener,
    config: Arc<server::Config>,
    peer: NativePtyPeer,
) -> Result<()> {
    let (stream, remote) = listener.accept().await.context("accept test SSH client")?;
    drop(listener);
    let shutdown_started = Arc::clone(&peer.shutdown_started);
    let session = server::run_stream(config, stream, peer)
        .await
        .with_context(|| format!("exchange SSH banners with {remote}"))?;
    match session.await {
        // During teardown the peer can see a reset before the queued SSH disconnect.
        Err(error)
            if shutdown_started.load(Ordering::Acquire)
                && matches!(error.downcast_ref::<russh::Error>(), Some(russh::Error::IO(io)) if io.kind() == ErrorKind::ConnectionReset) =>
        {
            Ok(())
        }
        result => result.with_context(|| format!("SSH session with {remote}")),
    }
}
