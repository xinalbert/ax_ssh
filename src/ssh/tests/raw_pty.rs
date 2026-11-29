use super::*;
use crate::local_shell::{LocalShellEvent, LocalShellHandle};
use crate::terminal_input::raw_probe::{BYTES, COMMAND, RawProbe};
use russh::keys::PrivateKey;

#[derive(Default)]
struct NativePtyPeer {
    worker: Option<LocalShellHandle>,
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
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                match event {
                    LocalShellEvent::Output(output) => {
                        if handle.data(channel, output.data).await.is_err() {
                            return;
                        }
                    }
                    LocalShellEvent::Exited { .. } | LocalShellEvent::Failed(_) => break,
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
async fn ssh_raw_probe_roundtrips_bytes_and_restores_the_remote_pty() {
    let mut rng = StdRng::seed_from_u64(630);
    let host_key =
        PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519).expect("test host key");
    let fingerprint = host_key
        .public_key()
        .fingerprint(russh::keys::HashAlg::Sha256);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test SSH listener");
    let address = listener.local_addr().expect("SSH listener address");
    let server_config = Arc::new(server::Config {
        keys: vec![host_key],
        ..server::Config::default()
    });
    let server_task = tokio::spawn(async move {
        for _ in 0..3 {
            let (stream, _) = listener.accept().await.expect("test SSH connection");
            let session =
                server::run_stream(server_config.clone(), stream, NativePtyPeer::default())
                    .await
                    .expect("test SSH session starts");
            session.await.expect("test SSH session finishes");
        }
    });

    let mut profile = test_profile("raw-pty", address.ip().to_string());
    let connection = profile.ssh_mut().expect("test SSH profile");
    connection.port = address.port();
    connection.host_key_fingerprint = Some(fingerprint.to_string());

    for stop_while_raw in [false, true, false] {
        let (worker, mut events) = SshSessionHandle::spawn(
            &Handle::current(),
            Uuid::new_v4(),
            profile.clone(),
            Zeroizing::new(TEST_PASSWORD.to_owned()),
            80,
            24,
        );
        let mut probe = RawProbe::default();
        let result = timeout(Duration::from_secs(10), async {
            while let Some(event) = events.recv().await {
                match event {
                    SshSessionEvent::Connected => worker.request_send(COMMAND.to_vec())?,
                    SshSessionEvent::Output(output) => {
                        if probe.append(&output.data) {
                            if stop_while_raw {
                                return Ok(());
                            }
                            worker.request_send(BYTES.to_vec())?;
                        }
                    }
                    SshSessionEvent::ShellExited => return Ok(()),
                    SshSessionEvent::Failed(failure) => anyhow::bail!("{failure}"),
                    _ => {}
                }
            }
            anyhow::bail!("test SSH transport closed before the shell exited")
        })
        .await;
        worker.shutdown().await.expect("SSH worker should join");
        result
            .expect("SSH raw probe timed out")
            .expect("SSH raw probe failed");
        if !stop_while_raw {
            probe.verify();
        }
    }
    timeout(Duration::from_secs(3), server_task)
        .await
        .expect("test SSH listener should finish")
        .expect("test SSH peer should exit cleanly");
}
