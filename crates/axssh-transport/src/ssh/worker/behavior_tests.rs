//! Loopback SSH/SFTP peers exercise the worker without system trust or devices.

use super::*;
use crate::ssh::{ClientHandler, FingerprintObservation, client_config, known_hosts};
use rand::{SeedableRng, rngs::StdRng};
use russh::{Channel, ChannelId, keys::PrivateKey, server};
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle as FileHandle, Name, OpenFlags, SftpHandle, Status,
    StatusCode,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, Semaphore};
use tokio::task::JoinSet;

const CONTENT: &[u8] = b"worker download preserves every byte\n";

mod download_conflicts;
mod session_reuse;
mod transfer_controls;

struct RemoteFiles {
    files: Mutex<HashMap<String, Vec<u8>>>,
    created_directories: Mutex<HashSet<String>>,
    read_started: Notify,
    read_gate: Semaphore,
    write_started: Notify,
    write_gate: Semaphore,
    hold_writes: AtomicBool,
    completed_writes: AtomicU64,
    authentications: AtomicU64,
    initializations: AtomicU64,
    sftp_channels: Mutex<Vec<(server::Handle, ChannelId)>>,
    close_subsystems: AtomicBool,
    hold_subsystems: AtomicBool,
    subsystem_requested: Notify,
    channel_limit: AtomicU64,
    rejected_channels: AtomicU64,
    reject_next_channels: AtomicU64,
    active_channels: AtomicU64,
    peak_channels: AtomicU64,
    close_next_read: AtomicBool,
    close_next_write: AtomicBool,
}

struct Peer {
    channels: HashMap<ChannelId, Channel<server::Msg>>,
    tasks: JoinSet<()>,
    files: Arc<RemoteFiles>,
    reject_subsystem: bool,
}

impl server::Handler for Peer {
    type Error = russh::Error;

    async fn auth_password(
        &mut self,
        user: &str,
        password: &str,
    ) -> Result<server::Auth, Self::Error> {
        self.files.authentications.fetch_add(1, Ordering::Relaxed);
        Ok(if user == "fixture" && password == "fixture-ephemeral" {
            server::Auth::Accept
        } else {
            server::Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<server::Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        let remaining = self.files.reject_next_channels.load(Ordering::Acquire);
        let forced = remaining > 0;
        if forced {
            self.files
                .reject_next_channels
                .fetch_sub(1, Ordering::AcqRel);
        }
        if forced
            || self.files.active_channels.load(Ordering::Acquire)
                >= self.files.channel_limit.load(Ordering::Acquire)
        {
            self.files.rejected_channels.fetch_add(1, Ordering::Relaxed);
            reply
                .reject(russh::ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        }
        let active = self.files.active_channels.fetch_add(1, Ordering::AcqRel) + 1;
        self.files.peak_channels.fetch_max(active, Ordering::AcqRel);
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn channel_close(
        &mut self,
        id: ChannelId,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if self.channels.remove(&id).is_some() {
            self.files.active_channels.fetch_sub(1, Ordering::AcqRel);
        }
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        name: &str,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        self.files.subsystem_requested.notify_one();
        if self.files.hold_subsystems.load(Ordering::Acquire) {
            return Ok(());
        }
        if name != "sftp" || self.reject_subsystem {
            self.channels.remove(&id);
            self.files.active_channels.fetch_sub(1, Ordering::AcqRel);
            session.channel_failure(id)?;
            session.close(id)?;
        } else {
            let channel = self.channels.remove(&id).expect("accepted fixture channel");
            session.channel_success(id)?;
            self.files
                .sftp_channels
                .lock()
                .expect("fixture channels")
                .push((session.handle(), id));
            if self.files.close_subsystems.load(Ordering::Acquire) {
                self.files.active_channels.fetch_sub(1, Ordering::AcqRel);
                session.close(id)?;
                return Ok(());
            }
            let files = self.files.clone();
            let slot = FixtureSessionSlot(files.clone());
            let file_channel = (session.handle(), id);
            self.tasks.spawn(async move {
                russh_sftp::server::run(
                    channel.into_stream(),
                    FilePeer {
                        files,
                        listed: false,
                        channel: file_channel,
                        _slot: slot,
                    },
                )
                .await;
            });
        }
        Ok(())
    }

    async fn exec_request(
        &mut self,
        id: ChannelId,
        _: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        if self.channels.remove(&id).is_some() {
            self.files.active_channels.fetch_sub(1, Ordering::AcqRel);
        }
        session.channel_failure(id)?;
        session.close(id)?;
        Ok(())
    }
}

struct FixtureSessionSlot(Arc<RemoteFiles>);

impl Drop for FixtureSessionSlot {
    fn drop(&mut self) {
        self.0.active_channels.fetch_sub(1, Ordering::AcqRel);
    }
}

struct FilePeer {
    files: Arc<RemoteFiles>,
    listed: bool,
    channel: (server::Handle, ChannelId),
    // The library launcher returns immediately. Admission must follow the
    // handler owned by its actual I/O task, not the launcher future.
    _slot: FixtureSessionSlot,
}

fn attributes(path: &str, files: &RemoteFiles) -> Result<FileAttributes, StatusCode> {
    let mut attrs = FileAttributes::empty();
    if path == "/remote" || path == "/remote/child" {
        attrs.set_dir(true);
    } else {
        let files = files.files.lock().expect("fixture files");
        let bytes = files.get(path).ok_or(StatusCode::NoSuchFile)?;
        attrs.set_regular(true);
        attrs.size = Some(bytes.len() as u64);
    }
    attrs.mtime = Some(1234);
    Ok(attrs)
}

fn success(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: String::new(),
        language_tag: String::new(),
    }
}

impl russh_sftp::server::Handler for FilePeer {
    type Error = StatusCode;
    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn init(
        &mut self,
        _: u32,
        _: HashMap<String, String>,
    ) -> Result<russh_sftp::protocol::Version, StatusCode> {
        self.files.initializations.fetch_add(1, Ordering::AcqRel);
        let mut version = russh_sftp::protocol::Version::new();
        version
            .extensions
            .insert("posix-rename@openssh.com".into(), "1".into());
        Ok(version)
    }

    async fn extended(
        &mut self,
        id: u32,
        name: String,
        data: Vec<u8>,
    ) -> Result<russh_sftp::protocol::Packet, StatusCode> {
        if name != "posix-rename@openssh.com" {
            return Err(StatusCode::OpUnsupported);
        }
        let encoded = russh_sftp::ser::to_bytes(&data).map_err(|_| StatusCode::BadMessage)?;
        let mut payload = encoded.slice(4..);
        let (old, new): (String, String) =
            russh_sftp::de::from_bytes(&mut payload).map_err(|_| StatusCode::BadMessage)?;
        Ok(russh_sftp::protocol::Packet::Status(
            self.rename(id, old, new).await?,
        ))
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, StatusCode> {
        let path = if path == "." || path == "~" {
            "/remote".to_owned()
        } else {
            path
        };
        Ok(Name {
            id,
            files: vec![File::dummy(&path)],
        })
    }
    async fn opendir(&mut self, id: u32, path: String) -> Result<FileHandle, StatusCode> {
        if path != "/remote" && path != "/remote/child" {
            return Err(StatusCode::PermissionDenied);
        }
        self.listed = false;
        Ok(FileHandle {
            id,
            handle: path.into(),
        })
    }
    async fn readdir(&mut self, id: u32, _: SftpHandle) -> Result<Name, StatusCode> {
        if self.listed {
            return Err(StatusCode::Eof);
        }
        self.listed = true;
        let names = self
            .files
            .files
            .lock()
            .expect("fixture files")
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        Ok(Name {
            id,
            files: names
                .iter()
                .map(|path| {
                    File::new(
                        path.rsplit('/').next().expect("filename"),
                        attributes(path, &self.files).expect("file metadata"),
                    )
                })
                .collect(),
        })
    }
    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, StatusCode> {
        Ok(Attrs {
            id,
            attrs: attributes(&path, &self.files)?,
        })
    }
    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, StatusCode> {
        self.lstat(id, path).await
    }
    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, StatusCode> {
        self.lstat(
            id,
            String::from_utf8(handle.into_bytes()).map_err(|_| StatusCode::BadMessage)?,
        )
        .await
    }
    async fn open(
        &mut self,
        id: u32,
        path: String,
        flags: OpenFlags,
        _: FileAttributes,
    ) -> Result<FileHandle, StatusCode> {
        let mut files = self.files.files.lock().expect("fixture files");
        if flags.contains(OpenFlags::CREATE) {
            files.entry(path.clone()).or_default();
        }
        let bytes = files.get_mut(&path).ok_or(StatusCode::NoSuchFile)?;
        if flags.contains(OpenFlags::TRUNCATE) {
            bytes.clear();
        }
        Ok(FileHandle {
            id,
            handle: path.into(),
        })
    }
    async fn read(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, StatusCode> {
        if self.files.close_next_read.swap(false, Ordering::AcqRel) {
            self.channel
                .0
                .eof(self.channel.1)
                .await
                .expect("file channel EOF");
            self.channel
                .0
                .close(self.channel.1)
                .await
                .expect("close failed file channel");
            return Err(StatusCode::Failure);
        }
        if handle.as_bytes().ends_with(b"slow.bin") {
            self.files.read_started.notify_one();
            self.files
                .read_gate
                .acquire()
                .await
                .expect("read gate")
                .forget();
        }
        let files = self.files.files.lock().expect("fixture files");
        let bytes = files
            .get(std::str::from_utf8(handle.as_bytes()).map_err(|_| StatusCode::BadMessage)?)
            .ok_or(StatusCode::NoSuchFile)?;
        let start = offset as usize;
        if start >= bytes.len() {
            return Err(StatusCode::Eof);
        }
        Ok(Data {
            id,
            data: bytes[start..(start + len as usize).min(bytes.len())].to_vec(),
        })
    }
    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status, StatusCode> {
        if self.files.close_next_write.swap(false, Ordering::AcqRel) {
            self.channel
                .0
                .eof(self.channel.1)
                .await
                .expect("upload channel EOF");
            self.channel
                .0
                .close(self.channel.1)
                .await
                .expect("close failed upload channel");
            return Err(StatusCode::Failure);
        }
        if self.files.hold_writes.load(Ordering::Acquire) {
            self.files.write_started.notify_one();
            self.files
                .write_gate
                .acquire()
                .await
                .expect("write gate")
                .forget();
        }
        self.files.completed_writes.fetch_add(1, Ordering::AcqRel);
        let mut files = self.files.files.lock().expect("fixture files");
        let bytes = files
            .get_mut(std::str::from_utf8(handle.as_bytes()).map_err(|_| StatusCode::BadMessage)?)
            .ok_or(StatusCode::NoSuchFile)?;
        let start = offset as usize;
        bytes.resize(bytes.len().max(start + data.len()), 0);
        bytes[start..start + data.len()].copy_from_slice(&data);
        Ok(success(id))
    }
    async fn fsetstat(
        &mut self,
        id: u32,
        _: SftpHandle,
        _: FileAttributes,
    ) -> Result<Status, StatusCode> {
        Ok(success(id))
    }
    async fn close(&mut self, id: u32, _: SftpHandle) -> Result<Status, StatusCode> {
        Ok(success(id))
    }
    async fn rename(&mut self, id: u32, old: String, new: String) -> Result<Status, StatusCode> {
        let mut files = self.files.files.lock().expect("fixture files");
        let bytes = files.remove(&old).ok_or(StatusCode::NoSuchFile)?;
        files.insert(new, bytes);
        Ok(success(id))
    }
    async fn mkdir(
        &mut self,
        id: u32,
        path: String,
        _: FileAttributes,
    ) -> Result<Status, StatusCode> {
        if self
            .files
            .files
            .lock()
            .expect("fixture files")
            .contains_key(&path)
            || !self
                .files
                .created_directories
                .lock()
                .expect("fixture directories")
                .insert(path)
        {
            return Err(StatusCode::Failure);
        }
        Ok(success(id))
    }
    async fn remove(&mut self, id: u32, path: String) -> Result<Status, StatusCode> {
        self.files
            .files
            .lock()
            .expect("fixture files")
            .remove(&path)
            .ok_or(StatusCode::NoSuchFile)?;
        Ok(success(id))
    }
}

struct Fixture {
    profile: SessionProfile,
    files: Arc<RemoteFiles>,
    server: JoinHandle<Result<(), russh::Error>>,
    directory: PathBuf,
}

impl Fixture {
    async fn new(reject_subsystem: bool) -> Self {
        Self::with_connections(reject_subsystem, 1).await
    }

    async fn with_connections(reject_subsystem: bool, connections: usize) -> Self {
        let mut rng = StdRng::seed_from_u64(601);
        let key = PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519)
            .expect("fixture host key");
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("loopback listener");
        let address = listener.local_addr().expect("listener address");
        let mut profile = SessionProfile::new("Fixture", address.ip().to_string(), "fixture");
        let ssh = profile.ssh_mut().expect("SSH profile");
        ssh.port = address.port();
        ssh.host_key_fingerprint = Some(
            key.public_key()
                .fingerprint(russh::keys::HashAlg::Sha256)
                .to_string(),
        );
        ssh.sftp_remote_path = "/remote".into();
        let files = Arc::new(RemoteFiles {
            files: Mutex::new(HashMap::from([
                ("/remote/file.txt".into(), CONTENT.to_vec()),
                ("/remote/slow.bin".into(), vec![42; 256 * 1024]),
            ])),
            created_directories: Mutex::default(),
            read_started: Notify::new(),
            read_gate: Semaphore::new(0),
            write_started: Notify::new(),
            write_gate: Semaphore::new(0),
            hold_writes: AtomicBool::new(false),
            completed_writes: AtomicU64::new(0),
            authentications: AtomicU64::new(0),
            initializations: AtomicU64::new(0),
            sftp_channels: Mutex::new(Vec::new()),
            close_subsystems: AtomicBool::new(false),
            hold_subsystems: AtomicBool::new(false),
            subsystem_requested: Notify::new(),
            channel_limit: AtomicU64::new(u64::MAX),
            rejected_channels: AtomicU64::new(0),
            reject_next_channels: AtomicU64::new(0),
            active_channels: AtomicU64::new(0),
            peak_channels: AtomicU64::new(0),
            close_next_read: AtomicBool::new(false),
            close_next_write: AtomicBool::new(false),
        });
        let server_files = files.clone();
        let server = tokio::spawn(async move {
            let config = Arc::new(server::Config {
                keys: vec![key],
                auth_rejection_time: Duration::ZERO,
                auth_rejection_time_initial: Some(Duration::ZERO),
                ..Default::default()
            });
            let mut sessions = JoinSet::new();
            for _ in 0..connections {
                let (stream, _) = listener.accept().await.expect("loopback accept");
                let config = config.clone();
                let peer = Peer {
                    channels: HashMap::new(),
                    tasks: JoinSet::new(),
                    files: server_files.clone(),
                    reject_subsystem,
                };
                sessions.spawn(async move {
                    let (_, session) = server::start_stream(config, stream, peer).await?;
                    session.await
                });
            }
            // A disconnect error from the first client must not stop its replacement.
            for result in sessions.join_all().await {
                result?;
            }
            Ok(())
        });
        let directory = std::env::temp_dir().join(format!("axssh-worker-{}", Uuid::new_v4()));
        std::fs::create_dir(&directory).expect("isolated directory");
        Self {
            profile,
            files,
            server,
            directory,
        }
    }

    async fn close_sftp_channel(&self, index: usize) {
        let (session, channel) =
            self.files.sftp_channels.lock().expect("fixture channels")[index].clone();
        session
            .close(channel)
            .await
            .expect("close only the SFTP channel");
    }

    async fn worker(&self) -> (SshSessionHandle, mpsc::Receiver<SshSessionEvent>) {
        self.worker_with_limit(2).await
    }

    async fn connection(&self) -> SshConnection {
        // Supply a known-hosts snapshot, preserving the real Handler trust check.
        let ssh = self.profile.ssh().expect("SSH profile");
        let socket = TcpStream::connect((ssh.host.as_str(), ssh.port))
            .await
            .expect("loopback connect");
        let handler = ClientHandler::new(
            ssh.host_key_fingerprint.clone(),
            known_hosts::Snapshot::default(),
            ssh.host.clone(),
            ssh.port,
            FingerprintObservation::default(),
            None,
        );
        let mut transport = russh::client::connect_stream(client_config(), socket, handler)
            .await
            .expect("pinned host handshake");
        assert!(
            transport
                .authenticate_password("fixture", "fixture-ephemeral")
                .await
                .expect("fixture authentication")
                .success()
        );
        let sftp_slots = Arc::new(Semaphore::new(crate::ssh::sftp_stream::BACKGROUND_CHANNELS));
        SshConnection {
            handle: Arc::new(transport),
            sftp_sessions: crate::sftp::SftpSessionCache::new(sftp_slots.clone()),
            sftp_slots,
            sftp_resume_origin: String::new(),
            sftp_resume: None,
        }
    }

    async fn worker_with_limit(
        &self,
        limit: i32,
    ) -> (SshSessionHandle, mpsc::Receiver<SshSessionEvent>) {
        let connection = self.connection().await;
        let (command_tx, command_rx) = mpsc::channel(COMMAND_CAPACITY);
        let (event_tx, event_rx) = mpsc::channel(EVENT_CAPACITY);
        let (latency_foreground_tx, latency_rx) = watch::channel(false);
        let policy = axssh_config::config::SftpTransferPolicy::normalized(limit, 0);
        let id = Uuid::new_v4();
        let task = tokio::spawn(run_sftp_session(
            connection,
            id,
            "/remote".into(),
            command_rx,
            event_tx,
            policy,
            latency_rx,
            Arc::new(AtomicBool::new(false)),
        ));
        (
            SshSessionHandle {
                session_id: id,
                command_tx,
                resize_tx: watch::channel(TerminalSize::backend(1, 1)).0,
                latency_foreground_tx,
                next_input_sequence: AtomicU64::new(1),
                upload_queue_slots: Arc::new(Semaphore::new(SFTP_TRANSFER_QUEUE_WINDOW)),
                preserve_sftp_transfers: Arc::new(AtomicBool::new(false)),
                task,
            },
            event_rx,
        )
    }
}

#[tokio::test]
async fn sftp_explicit_download_publishes_a_file_larger_than_preview_limit() {
    let fixture = Fixture::new(false).await;
    let remote = "/remote/source.rs";
    let contents = vec![b'x'; 8 * 1024 * 1024 + 1];
    fixture
        .files
        .files
        .lock()
        .unwrap()
        .insert(remote.into(), contents.clone());
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    let transfer_id = Uuid::new_v4();
    let target = fixture.directory.canonicalize().unwrap().join("source.rs");
    worker
        .request_open_sftp_file_at_local_path(
            transfer_id,
            remote.into(),
            target.clone(),
            contents.len() as u64,
        )
        .unwrap();

    let completed = until(&mut events, |event| {
        matches!(event, SshSessionEvent::SftpTransfer(
            SftpTransferEvent::Completed { transfer_id: id, .. }
            | SftpTransferEvent::Failed { transfer_id: id, .. }
        ) if *id == transfer_id)
    })
    .await;
    let SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed {
        local_path,
        total_bytes,
        ..
    }) = completed
    else {
        panic!("expected completed source file download, got {completed:?}");
    };
    assert_eq!(local_path, target);
    assert_eq!(total_bytes, contents.len() as u64);
    assert_eq!(std::fs::read(local_path).unwrap(), contents);
    worker.shutdown().await.unwrap();
}

#[tokio::test]
async fn sftp_resume_to_exact_destination_reuses_the_checkpoint_prefix() {
    let fixture = Fixture::with_connections(false, 2).await;
    let recovery_root = fixture.directory.join("recovery");
    let worker = || {
        SshSessionHandle::spawn_sftp_with_recovery(
            &Handle::current(),
            Uuid::new_v4(),
            fixture.profile.clone(),
            Zeroizing::new("fixture-ephemeral".into()),
            axssh_config::config::SftpTransferPolicy::normalized(1, 0),
            Some(recovery_root.clone()),
        )
    };
    let (first, mut events) = worker();
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    let transfer_id = Uuid::new_v4();
    let remote = "/remote/slow.bin";
    let target = fixture.directory.join("slow.bin");
    first
        .request_open_sftp_file(
            transfer_id,
            remote.into(),
            fixture.directory.clone(),
            vec![],
            false,
        )
        .unwrap();
    timeout(
        Duration::from_secs(5),
        fixture.files.read_started.notified(),
    )
    .await
    .unwrap();
    fixture.files.read_gate.add_permits(1);
    // Network progress can arrive while the first chunk is still queued.
    // Wait for the local write so shutdown has a prefix to checkpoint.
    // Query the open file because NTFS directory entries can report a stale size.
    timeout(Duration::from_secs(10), async {
        loop {
            let mut entries = std::fs::read_dir(&fixture.directory).expect("fixture directory");
            if entries.any(|entry| {
                let entry = entry.expect("fixture directory entry");
                entry.path().extension().is_some_and(|ext| ext == "part")
                    && std::fs::File::open(entry.path())
                        .and_then(|file| file.metadata())
                        .expect("partial download metadata from file handle")
                        .len()
                        > 0
            }) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("local writer should write the first download chunk");
    first.preserve_sftp_transfers_on_shutdown();
    drop(events);
    first.shutdown().await.unwrap();
    assert!(!target.exists());

    fixture.files.read_gate.add_permits(64);
    let (second, mut events) = worker();
    let recovery = until(&mut events, |event| {
        matches!(event, SshSessionEvent::SftpRecovery(_))
    })
    .await;
    let SshSessionEvent::SftpRecovery(records) = recovery else {
        unreachable!()
    };
    let record = records
        .iter()
        .find(|record| record.transfer_id == transfer_id)
        .unwrap();
    assert_eq!(record.local_path, target);
    assert!((1..record.total_bytes).contains(&record.offset));
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    second
        .request_resume_sftp_download(
            transfer_id,
            remote.into(),
            target.clone(),
            record.total_bytes,
        )
        .unwrap();
    until(&mut events, |event| matches!(event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::ContinuedFromPartial { transfer_id: id, offset, .. })
            if *id == transfer_id && *offset == record.offset
    )).await;
    until(&mut events, |event| matches!(event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { transfer_id: id, .. }) if *id == transfer_id
    )).await;
    assert_eq!(std::fs::read(target).unwrap(), vec![42; 256 * 1024]);
    second.shutdown().await.unwrap();
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
        std::fs::remove_dir_all(&self.directory).expect("remove isolated directory");
    }
}

async fn until(
    events: &mut mpsc::Receiver<SshSessionEvent>,
    predicate: impl Fn(&SshSessionEvent) -> bool,
) -> SshSessionEvent {
    timeout(Duration::from_secs(10), async {
        loop {
            let event = events.recv().await.expect("worker event stream");
            if predicate(&event) {
                return event;
            }
            assert!(
                !matches!(
                    event,
                    SshSessionEvent::Failed(_)
                        | SshSessionEvent::SftpTransfer(SftpTransferEvent::Failed { .. })
                        | SshSessionEvent::SftpWrite(SftpWriteEvent::Failed { .. })
                ),
                "unexpected worker failure: {event:?}"
            );
        }
    })
    .await
    .expect("worker should make progress")
}

#[tokio::test]
async fn sftp_many_roots_and_full_discovery_queue_respect_session_budget() {
    let fixture = Fixture::new(false).await;
    fixture.files.channel_limit.store(8, Ordering::Release);
    {
        let mut files = fixture.files.files.lock().expect("fixture files");
        files.clear();
        // Exceed both the discovery channel (16) and transfer queue (512),
        // proving discovery backpressure leaves capacity for file transfers.
        for index in 0..530 {
            files.insert(format!("/remote/batch-{index}.txt"), CONTENT.to_vec());
        }
    }
    let (worker, mut events) = fixture.worker_with_limit(16).await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    let root = Uuid::new_v4();
    worker
        .sftp_download_submitter()
        .submit(
            root,
            "/remote".into(),
            fixture.directory.clone(),
            Vec::new(),
            true,
        )
        .await
        .expect("large directory accepted");
    let mut remaining = HashSet::new();
    for index in 0..12 {
        let id = Uuid::new_v4();
        remaining.insert(id);
        std::fs::create_dir(fixture.directory.join(format!("root-{index}")))
            .expect("destination directory");
        worker
            .sftp_download_submitter()
            .submit(
                id,
                format!("/remote/batch-{index}.txt"),
                fixture.directory.join(format!("root-{index}")),
                Vec::new(),
                false,
            )
            .await
            .expect("file root accepted");
    }
    let mut directory_done = false;
    timeout(Duration::from_secs(45), async {
        while !directory_done || !remaining.is_empty() {
            let event = events.recv().await.expect("live worker");
            match event {
                SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed {
                    transfer_id, ..
                }) => {
                    remaining.remove(&transfer_id);
                }
                SshSessionEvent::SftpTransfer(SftpTransferEvent::DiscoveryFinished {
                    transfer_id,
                    discovered_files,
                    failed_files,
                    ..
                }) if transfer_id == root => {
                    assert_eq!(discovered_files, 530);
                    assert_eq!(failed_files, 0);
                    directory_done = true;
                }
                SshSessionEvent::Failed(_)
                | SshSessionEvent::Disconnected
                | SshSessionEvent::SftpTransfer(
                    SftpTransferEvent::Failed { .. } | SftpTransferEvent::DiscoveryFailed { .. },
                ) => panic!("batch must finish on one transport: {event:?}"),
                _ => {}
            }
        }
    })
    .await
    .expect("bounded discovery makes progress");
    assert_eq!(fixture.files.authentications.load(Ordering::Acquire), 1);
    assert!(fixture.files.peak_channels.load(Ordering::Acquire) <= 8);
    assert!(fixture.directory.join("remote/batch-529.txt").is_file());
    worker.shutdown().await.expect("batch worker shutdown");
}

#[tokio::test]
async fn sftp_channel_refusal_retries_locally_without_stopping_another_file() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    let slow = Uuid::new_v4();
    worker
        .sftp_download_submitter()
        .submit_file(
            slow,
            "/remote/slow.bin".into(),
            fixture.directory.join("slow.bin"),
            256 * 1024,
        )
        .await
        .expect("slow download accepted");
    timeout(
        Duration::from_secs(5),
        fixture.files.read_started.notified(),
    )
    .await
    .expect("slow file in flight");
    fixture
        .files
        .reject_next_channels
        .store(1, Ordering::Release);
    let id = Uuid::new_v4();
    worker
        .sftp_download_submitter()
        .submit_file(
            id,
            "/remote/file.txt".into(),
            fixture.directory.join("file.txt"),
            CONTENT.len() as u64,
        )
        .await
        .expect("download accepted");
    until(&mut events, |event| matches!(event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { transfer_id, .. }) if *transfer_id == id
    )).await;
    assert_eq!(fixture.files.rejected_channels.load(Ordering::Acquire), 1);
    fixture.files.read_gate.add_permits(64);
    until(&mut events, |event| matches!(event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { transfer_id, .. }) if *transfer_id == slow
    )).await;
    assert_eq!(
        std::fs::read(fixture.directory.join("slow.bin")).expect("complete slow file"),
        vec![42; 256 * 1024]
    );
    assert_eq!(fixture.files.authentications.load(Ordering::Acquire), 1);
    worker.shutdown().await.expect("worker shutdown");
}

#[tokio::test]
async fn sftp_persistent_channel_refusal_finishes_only_the_failed_file() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    fixture
        .files
        .reject_next_channels
        .store(100, Ordering::Release);
    let id = Uuid::new_v4();
    worker
        .sftp_download_submitter()
        .submit_file(
            id,
            "/remote/file.txt".into(),
            fixture.directory.join("refused.txt"),
            CONTENT.len() as u64,
        )
        .await
        .expect("accepted download");
    let event = until(&mut events, |event| matches!(event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::Failed { transfer_id, .. }) if *transfer_id == id
    )).await;
    assert!(matches!(
        event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::Failed {
            recoverable: false,
            ..
        })
    ));
    assert_eq!(fixture.files.rejected_channels.load(Ordering::Acquire), 3);
    fixture
        .files
        .reject_next_channels
        .store(0, Ordering::Release);
    let request_id = 991;
    worker
        .request_list_sftp(request_id, "/remote".into())
        .expect("browser remains usable");
    until(&mut events, |event| matches!(event,
        SshSessionEvent::Sftp(SftpBrowserEvent::DirectoryPage { request_id: Some(id), .. }) if *id == request_id
    )).await;
    assert_eq!(fixture.files.authentications.load(Ordering::Acquire), 1);
    worker.shutdown().await.expect("worker shutdown");
}

#[tokio::test]
async fn sftp_file_channel_loss_retries_on_the_same_transport() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    fixture.files.close_next_read.store(true, Ordering::Release);
    let id = Uuid::new_v4();
    worker
        .sftp_download_submitter()
        .submit_file(
            id,
            "/remote/file.txt".into(),
            fixture.directory.join("retried.txt"),
            CONTENT.len() as u64,
        )
        .await
        .expect("file accepted");
    timeout(Duration::from_secs(40), async {
        loop {
            match events.recv().await.expect("live worker") {
                SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed {
                    transfer_id, ..
                }) if transfer_id == id => break,
                SshSessionEvent::Failed(message) => {
                    panic!("file retry retired transport: {message}")
                }
                SshSessionEvent::SftpTransfer(SftpTransferEvent::Failed { message, .. }) => {
                    panic!("file retry exhausted: {message}")
                }
                _ => {}
            }
        }
    })
    .await
    .expect("file retry including remote handle cleanup");
    assert_eq!(
        std::fs::read(fixture.directory.join("retried.txt")).expect("retried file"),
        CONTENT
    );
    assert_eq!(fixture.files.authentications.load(Ordering::Acquire), 1);
    worker.shutdown().await.expect("worker shutdown");
}

#[tokio::test]
async fn sftp_file_cancellation_stops_channel_backoff() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    fixture
        .files
        .reject_next_channels
        .store(100, Ordering::Release);
    let cancelled = Uuid::new_v4();
    worker
        .sftp_download_submitter()
        .submit_file(
            cancelled,
            "/remote/file.txt".into(),
            fixture.directory.join("cancelled.txt"),
            CONTENT.len() as u64,
        )
        .await
        .expect("file accepted");
    timeout(Duration::from_secs(3), async {
        while fixture.files.rejected_channels.load(Ordering::Acquire) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("channel refusal received");
    worker
        .request_cancel_sftp_transfer(cancelled)
        .expect("cancel request");
    until(&mut events, |event| matches!(event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::Cancelled { transfer_id }) if *transfer_id == cancelled
    )).await;
    assert!(!fixture.directory.join("cancelled.txt").exists());
    assert_eq!(fixture.files.authentications.load(Ordering::Acquire), 1);
    timeout(Duration::from_secs(2), worker.shutdown())
        .await
        .expect("backoff cancellation is prompt")
        .expect("worker shutdown");
}

#[tokio::test]
async fn sftp_upload_channel_loss_revalidates_and_retries_on_same_transport() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    fixture
        .files
        .close_next_write
        .store(true, Ordering::Release);
    let local = fixture.directory.join("source.txt");
    std::fs::write(&local, CONTENT).expect("upload source");
    let id = Uuid::new_v4();
    worker
        .request_open_sftp_upload_batch(
            Uuid::new_v4(),
            vec![(
                id,
                "/remote/retried-upload.txt".into(),
                local,
                CONTENT.len() as u64,
                vec![],
            )],
        )
        .await
        .expect("accepted upload");
    until(&mut events, |event| matches!(event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { transfer_id, .. }) if *transfer_id == id
    )).await;
    assert_eq!(
        fixture
            .files
            .files
            .lock()
            .expect("remote files")
            .get("/remote/retried-upload.txt")
            .expect("published upload"),
        CONTENT
    );
    assert_eq!(fixture.files.authentications.load(Ordering::Acquire), 1);
    worker.shutdown().await.expect("worker shutdown");
}

#[tokio::test]
async fn sftp_worker_lists_downloads_uploads_and_executes_writes() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(
            event,
            SshSessionEvent::Sftp(SftpBrowserEvent::DirectoryPage { .. })
        )
    })
    .await;
    worker
        .request_list_sftp(71, "/remote".into())
        .expect("navigate");
    let page = until(&mut events, |event| {
        matches!(
            event,
            SshSessionEvent::Sftp(SftpBrowserEvent::DirectoryPage {
                request_id: Some(71),
                ..
            })
        )
    })
    .await;
    assert!(
        matches!(page, SshSessionEvent::Sftp(SftpBrowserEvent::DirectoryPage { entries, .. }) if entries.iter().any(|entry| entry.name == "file.txt"))
    );
    let download = Uuid::new_v4();
    worker
        .request_open_sftp_file_at_local_path(
            download,
            "/remote/file.txt".into(),
            fixture.directory.join("download.txt"),
            CONTENT.len() as u64,
        )
        .expect("download");
    until(&mut events, |event| matches!(event, SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { transfer_id, .. }) if *transfer_id == download)).await;
    assert_eq!(
        std::fs::read(fixture.directory.join("download.txt")).expect("download bytes"),
        CONTENT
    );
    let local = fixture.directory.join("upload.txt");
    std::fs::write(&local, b"uploaded bytes").expect("fixture upload source");
    let upload = Uuid::new_v4();
    worker
        .request_open_sftp_upload_batch(
            Uuid::new_v4(),
            vec![(upload, "/remote/upload.txt".into(), local, 14, vec![])],
        )
        .await
        .expect("upload");
    until(&mut events, |event| matches!(event, SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { transfer_id, .. }) if *transfer_id == upload)).await;
    assert_eq!(
        fixture
            .files
            .files
            .lock()
            .expect("remote files")
            .get("/remote/upload.txt")
            .expect("published remote file"),
        b"uploaded bytes"
    );
    let operation = Uuid::new_v4();
    worker
        .request_sftp_write(
            operation,
            SftpWriteOperation::Rename {
                old_path: "/remote/upload.txt".into(),
                new_path: "/remote/renamed.txt".into(),
            },
        )
        .expect("rename");
    until(&mut events, |event| matches!(event, SshSessionEvent::SftpWrite(SftpWriteEvent::Completed { operation_id, .. }) if *operation_id == operation)).await;
    assert!(
        !fixture
            .files
            .files
            .lock()
            .expect("remote files")
            .contains_key("/remote/upload.txt")
    );
    let operation = Uuid::new_v4();
    worker
        .request_sftp_write(
            operation,
            SftpWriteOperation::Remove {
                path: "/remote/renamed.txt".into(),
                directory: false,
            },
        )
        .expect("remove");
    until(&mut events, |event| matches!(event, SshSessionEvent::SftpWrite(SftpWriteEvent::Completed { operation_id, .. }) if *operation_id == operation)).await;
    assert!(
        !fixture
            .files
            .files
            .lock()
            .expect("remote files")
            .contains_key("/remote/renamed.txt")
    );
    worker.request_system_release().expect("release probe");
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::SystemRelease(None))
    })
    .await;
    worker.shutdown().await.expect("worker shutdown");
    assert!(matches!(
        until(&mut events, |event| matches!(
            event,
            SshSessionEvent::Disconnected
        ))
        .await,
        SshSessionEvent::Disconnected
    ));
}

#[tokio::test]
async fn sftp_new_folder_uses_mkdir_and_reports_a_duplicate() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(
            event,
            SshSessionEvent::Sftp(SftpBrowserEvent::DirectoryPage { .. })
        )
    })
    .await;
    let path = "/remote/Team files";
    for duplicate in [false, true] {
        let operation = Uuid::new_v4();
        worker
            .request_sftp_write(
                operation,
                SftpWriteOperation::CreateDirectory { path: path.into() },
            )
            .expect("queue mkdir");
        let result = until(&mut events, |event| match event {
            SshSessionEvent::SftpWrite(
                SftpWriteEvent::Completed { operation_id, .. }
                | SftpWriteEvent::Failed { operation_id, .. },
            ) => *operation_id == operation,
            _ => false,
        })
        .await;
        if duplicate {
            assert!(matches!(
                result,
                SshSessionEvent::SftpWrite(SftpWriteEvent::Failed { .. })
            ));
        } else {
            assert!(
                matches!(result, SshSessionEvent::SftpWrite(SftpWriteEvent::Completed { path: actual, .. }) if actual == path)
            );
        }
    }
    assert!(
        fixture
            .files
            .created_directories
            .lock()
            .unwrap()
            .contains(path)
    );
    worker.shutdown().await.expect("worker shutdown");
}

#[tokio::test]
async fn sftp_browser_channel_reopens_without_reconnecting_live_transport() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    worker
        .request_list_sftp(70, "/remote/child".into())
        .expect("navigate before channel close");
    until(&mut events, |event| {
        matches!(
            event,
            SshSessionEvent::Sftp(SftpBrowserEvent::DirectoryPage {
                request_id: Some(70),
                ..
            })
        )
    })
    .await;

    let download_id = Uuid::new_v4();
    worker
        .request_open_sftp_file_at_local_path(
            download_id,
            "/remote/slow.bin".into(),
            fixture.directory.join("slow.bin"),
            256 * 1024,
        )
        .expect("start independent download");
    timeout(
        Duration::from_secs(10),
        fixture.files.read_started.notified(),
    )
    .await
    .expect("download is active before browser channel closes");
    fixture.close_sftp_channel(0).await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Sftp(SftpBrowserEvent::Closed))
    })
    .await;
    worker
        .request_list_sftp(71, "/remote".into())
        .expect("stale navigation queued during reopen");
    worker
        .request_load_more_sftp(72)
        .expect("stale page request queued during reopen");
    let mut failed_requests = Vec::new();
    timeout(Duration::from_secs(10), async {
        loop {
            let event = events.recv().await.expect("worker event stream");
            match event {
                SshSessionEvent::Sftp(SftpBrowserEvent::DirectoryPage {
                    path, entries, ..
                }) => {
                    assert_eq!(path, "/remote/child");
                    assert!(entries.iter().any(|entry| entry.name == "file.txt"));
                    break;
                }
                SshSessionEvent::Sftp(SftpBrowserEvent::Failed {
                    request_id: Some(id),
                    ..
                }) => failed_requests.push(id),
                SshSessionEvent::Failed(message) => {
                    panic!("browser channel closure escalated to session failure: {message}");
                }
                SshSessionEvent::Disconnected => {
                    panic!("browser channel closure disconnected the live SSH transport");
                }
                _ => {}
            }
        }
    })
    .await
    .expect("browser should reopen on the existing transport");
    assert_eq!(failed_requests, vec![71, 72]);
    assert_eq!(fixture.files.authentications.load(Ordering::Relaxed), 1);
    assert_eq!(
        fixture
            .files
            .sftp_channels
            .lock()
            .expect("fixture channels")
            .len(),
        3
    );
    fixture.files.read_gate.add_permits(64);
    until(&mut events, |event| matches!(event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { transfer_id, .. }) if *transfer_id == download_id
    )).await;
    assert_eq!(
        std::fs::read(fixture.directory.join("slow.bin")).expect("download bytes"),
        vec![42; 256 * 1024]
    );
    worker.shutdown().await.expect("worker shutdown");
}

#[tokio::test]
async fn sftp_browser_immediate_channel_closures_exhaust_bounded_reopens() {
    let fixture = Fixture::new(false).await;
    fixture
        .files
        .close_subsystems
        .store(true, Ordering::Release);
    let (worker, mut events) = fixture.worker().await;
    let failure = timeout(Duration::from_secs(10), async {
        loop {
            let event = events.recv().await.expect("worker event stream");
            match event {
                SshSessionEvent::Failed(message) => break message,
                SshSessionEvent::Connected | SshSessionEvent::Disconnected => {
                    panic!("unexpected event: {event:?}")
                }
                _ => {}
            }
        }
    })
    .await
    .expect("repeated channel closures must stop");
    assert!(failure.contains("closed repeatedly"), "{failure}");
    assert_eq!(fixture.files.authentications.load(Ordering::Relaxed), 1);
    assert_eq!(
        fixture
            .files
            .sftp_channels
            .lock()
            .expect("fixture channels")
            .len(),
        3
    );
    worker.shutdown().await.expect("failed worker joins");
}

#[tokio::test]
async fn sftp_browser_directory_pages_do_not_reset_unstable_reopen_budget() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    for index in 0..3 {
        fixture.close_sftp_channel(index).await;
        let event = until(&mut events, |event| {
            matches!(
                event,
                SshSessionEvent::Sftp(SftpBrowserEvent::DirectoryPage { .. })
                    | SshSessionEvent::Failed(_)
            )
        })
        .await;
        if index < 2 {
            assert!(matches!(
                event,
                SshSessionEvent::Sftp(SftpBrowserEvent::DirectoryPage { .. })
            ));
        } else {
            assert!(
                matches!(event, SshSessionEvent::Failed(message) if message.contains("closed repeatedly"))
            );
        }
    }
    assert_eq!(fixture.files.authentications.load(Ordering::Relaxed), 1);
    assert_eq!(
        fixture
            .files
            .sftp_channels
            .lock()
            .expect("fixture channels")
            .len(),
        3
    );
    worker.shutdown().await.expect("failed worker joins");
}

#[tokio::test]
async fn sftp_browser_pending_reopen_is_cancelled_on_disconnect() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    fixture.close_sftp_channel(0).await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Sftp(SftpBrowserEvent::Closed))
    })
    .await;
    timeout(Duration::from_millis(500), worker.shutdown())
        .await
        .expect("disconnect must interrupt reopen backoff")
        .expect("worker shutdown");
    assert_eq!(
        fixture
            .files
            .sftp_channels
            .lock()
            .expect("fixture channels")
            .len(),
        1
    );
}

#[tokio::test]
async fn sftp_directory_root_finishes_after_every_child_transfer() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;

    let root_id = Uuid::new_v4();
    worker
        .sftp_download_submitter()
        .submit(
            root_id,
            "/remote".to_owned(),
            fixture.directory.clone(),
            Vec::new(),
            true,
        )
        .await
        .expect("directory download accepted");

    timeout(
        Duration::from_secs(10),
        fixture.files.read_started.notified(),
    )
    .await
    .expect("slow child transfer started");
    let mut slow_id = None;
    let mut regular_child_completed = false;
    while slow_id.is_none() || !regular_child_completed {
        let event = timeout(Duration::from_secs(10), events.recv())
            .await
            .expect("directory child event timeout")
            .expect("SFTP worker event channel remains open");
        match event {
            SshSessionEvent::SftpTransfer(SftpTransferEvent::Queued {
                transfer_id, name, ..
            }) if name.ends_with("slow.bin") => slow_id = Some(transfer_id),
            SshSessionEvent::SftpTransfer(SftpTransferEvent::Started {
                transfer_id, name, ..
            }) if name.ends_with("slow.bin") => slow_id = Some(transfer_id),
            SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { transfer_id, .. })
                if slow_id != Some(transfer_id) =>
            {
                regular_child_completed = true;
            }
            SshSessionEvent::SftpTransfer(SftpTransferEvent::DiscoveryFinished {
                transfer_id,
                ..
            }) if transfer_id == root_id => {
                panic!("directory root must remain active while a child is blocked");
            }
            _ => {}
        }
    }

    let root_finished_while_blocked = timeout(Duration::from_millis(150), async {
        loop {
            if let Some(SshSessionEvent::SftpTransfer(SftpTransferEvent::DiscoveryFinished {
                transfer_id,
                ..
            })) = events.recv().await
                && transfer_id == root_id
            {
                return true;
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(!root_finished_while_blocked);

    fixture.files.read_gate.add_permits(64);
    let result = until(&mut events, |event| {
        matches!(event, SshSessionEvent::SftpTransfer(SftpTransferEvent::DiscoveryFinished { transfer_id, .. }) if *transfer_id == root_id)
    })
    .await;
    assert!(matches!(
        result,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::DiscoveryFinished {
            discovered_files: 2,
            failed_files: 0,
            cancelled: false,
            ..
        })
    ));
    worker.shutdown().await.expect("directory worker shutdown");
}

#[tokio::test]
async fn sftp_directory_filters_report_exclusions_without_discovery_errors() {
    let fixture = Fixture::new(false).await;
    {
        let mut files = fixture.files.files.lock().expect("fixture files");
        files.clear();
        for name in [".DS_Store", "Thumbs.db", ".directory", ".env", "file.txt"] {
            files.insert(format!("/remote/{name}"), CONTENT.to_vec());
        }
    }
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    let root = Uuid::new_v4();
    worker
        .sftp_download_submitter()
        .submit(
            root,
            "/remote".into(),
            fixture.directory.clone(),
            axssh_config::config::SftpTransferFilterSettings::default().effective_patterns(),
            true,
        )
        .await
        .expect("filtered directory download");
    let event = until(&mut events, |event| matches!(event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::DiscoveryFinished { transfer_id, .. }) if *transfer_id == root
    )).await;
    assert!(matches!(
        event,
        SshSessionEvent::SftpTransfer(SftpTransferEvent::DiscoveryFinished {
            discovered_files: 2,
            filtered_entries: 3,
            skipped_entries: 0,
            failed_files: 0,
            cancelled: false,
            message: None,
            ..
        })
    ));
    for name in [".env", "file.txt"] {
        assert_eq!(
            std::fs::read(fixture.directory.join("remote").join(name)).expect("downloaded content"),
            CONTENT
        );
    }
    for name in [".DS_Store", "Thumbs.db", ".directory"] {
        assert!(!fixture.directory.join("remote").join(name).exists());
    }
    worker.shutdown().await.expect("worker shutdown");
}

#[tokio::test]
async fn cancelling_sftp_directory_cancels_active_children_before_root() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;

    let root_id = Uuid::new_v4();
    worker
        .sftp_download_submitter()
        .submit(
            root_id,
            "/remote".to_owned(),
            fixture.directory.clone(),
            Vec::new(),
            true,
        )
        .await
        .expect("directory download accepted");
    let slow_id = until(&mut events, |event| {
        matches!(event, SshSessionEvent::SftpTransfer(SftpTransferEvent::Started { name, .. }) if name.ends_with("slow.bin"))
    })
    .await;
    let SshSessionEvent::SftpTransfer(SftpTransferEvent::Started {
        transfer_id: child_id,
        ..
    }) = slow_id
    else {
        panic!("slow child should start");
    };
    timeout(
        Duration::from_secs(10),
        fixture.files.read_started.notified(),
    )
    .await
    .expect("slow child read started");

    worker
        .request_cancel_sftp_transfer(root_id)
        .expect("cancel directory root");
    worker
        .request_system_release()
        .expect("cancellation barrier");
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::SystemRelease(None))
    })
    .await;
    fixture.files.read_gate.add_permits(64);

    let mut child_cancelled = false;
    loop {
        let event = timeout(Duration::from_secs(10), events.recv())
            .await
            .expect("directory cancellation event timeout")
            .expect("SFTP worker event channel remains open");
        match event {
            SshSessionEvent::SftpTransfer(SftpTransferEvent::Cancelled { transfer_id })
                if transfer_id == child_id =>
            {
                child_cancelled = true
            }
            SshSessionEvent::SftpTransfer(SftpTransferEvent::DiscoveryFinished {
                transfer_id,
                cancelled,
                ..
            }) if transfer_id == root_id => {
                assert!(child_cancelled, "child cancellation must be reported first");
                assert!(cancelled, "directory root should end as cancelled");
                break;
            }
            _ => {}
        }
    }
    worker.shutdown().await.expect("directory worker shutdown");
}

#[tokio::test]
async fn sftp_worker_cancels_in_flight_reads_and_cleans_partial_files() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    let id = Uuid::new_v4();
    worker
        .request_open_sftp_file_at_local_path(
            id,
            "/remote/slow.bin".into(),
            fixture.directory.join("slow.bin"),
            256 * 1024,
        )
        .expect("blocked download");
    timeout(
        Duration::from_secs(10),
        fixture.files.read_started.notified(),
    )
    .await
    .expect("real read request started");
    worker
        .request_cancel_sftp_transfer(id)
        .expect("cancel active read");
    // Commands are FIFO. An independent exec reply proves cancellation was
    // consumed before we allow the outstanding read/close requests to finish.
    worker
        .request_system_release()
        .expect("cancellation barrier");
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::SystemRelease(None))
    })
    .await;
    fixture.files.read_gate.add_permits(64);
    until(&mut events, |event| matches!(event, SshSessionEvent::SftpTransfer(SftpTransferEvent::Cancelled { transfer_id }) if *transfer_id == id)).await;
    worker
        .shutdown()
        .await
        .expect("worker and transfer should join");
    assert_eq!(
        std::fs::read_dir(&fixture.directory)
            .expect("isolated directory")
            .count(),
        0
    );
}

#[tokio::test]
async fn sftp_worker_reports_subsystem_rejection_without_connected_event() {
    let fixture = Fixture::new(true).await;
    let (worker, mut events) = fixture.worker().await;
    assert!(matches!(
        events.recv().await,
        Some(SshSessionEvent::Authenticated)
    ));
    timeout(Duration::from_secs(10), async {
        loop {
            let event = events.recv().await.expect("rejected subsystem event");
            assert!(!matches!(event, SshSessionEvent::Connected));
            if let SshSessionEvent::Failed(message) = event {
                assert!(
                    message.contains("server rejected the SFTP subsystem"),
                    "{message}"
                );
                assert!(!message.contains("handshake"), "{message}");
                break;
            }
        }
    })
    .await
    .expect("rejection reaches the worker");
    worker.shutdown().await.expect("failed worker joins");
}

async fn assert_no_active_sftp_channels(fixture: &Fixture) {
    timeout(Duration::from_secs(5), async {
        while fixture.files.active_channels.load(Ordering::Acquire) != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("pending subsystem channel should close");
}

#[tokio::test]
async fn sftp_subsystem_confirmation_timeout_closes_the_channel() {
    let fixture = Fixture::new(false).await;
    fixture.files.hold_subsystems.store(true, Ordering::Release);
    let connection = fixture.connection().await;
    let channel = connection
        .handle
        .channel_open_session()
        .await
        .expect("test channel");
    let error = crate::ssh::sftp_stream::request_subsystem(channel, Duration::from_millis(250))
        .await
        .err()
        .expect("unconfirmed subsystem should time out");
    assert!(
        error
            .to_string()
            .contains("waiting for SFTP subsystem confirmation")
    );
    assert!(
        error
            .downcast_ref::<tokio::time::error::Elapsed>()
            .is_some()
    );
    assert_no_active_sftp_channels(&fixture).await;
    assert!(!connection.is_closed());
    connection
        .disconnect()
        .await
        .expect("disconnect test connection");
}

#[tokio::test]
async fn sftp_subsystem_confirmation_cancellation_closes_and_releases_admission() {
    let fixture = Fixture::new(false).await;
    fixture.files.hold_subsystems.store(true, Ordering::Release);
    let connection = fixture.connection().await;
    let opening_connection = connection.clone();
    let opening = tokio::spawn(async move { opening_connection.open_sftp_stream().await });
    timeout(
        Duration::from_secs(5),
        fixture.files.subsystem_requested.notified(),
    )
    .await
    .expect("subsystem request should reach server");
    assert_eq!(
        connection.sftp_slots.available_permits(),
        crate::ssh::sftp_stream::BACKGROUND_CHANNELS - 1
    );
    opening.abort();
    assert!(
        opening
            .await
            .err()
            .expect("opening cancelled")
            .is_cancelled()
    );
    assert_no_active_sftp_channels(&fixture).await;
    assert_eq!(
        connection.sftp_slots.available_permits(),
        crate::ssh::sftp_stream::BACKGROUND_CHANNELS
    );
    assert!(!connection.is_closed());
    connection
        .disconnect()
        .await
        .expect("disconnect test connection");
}

#[tokio::test]
async fn sftp_worker_conflict_decisions_and_guarded_edits_preserve_remote_content() {
    let fixture = Fixture::new(false).await;
    let (worker, mut events) = fixture.worker().await;
    until(&mut events, |event| {
        matches!(event, SshSessionEvent::Connected)
    })
    .await;
    let local = fixture.directory.join("upload.txt");
    std::fs::write(&local, b"replacement").expect("isolated upload bytes");
    for choice in [
        SftpConflictChoice::Skip,
        SftpConflictChoice::Overwrite,
        SftpConflictChoice::KeepBoth,
    ] {
        let id = Uuid::new_v4();
        worker
            .request_open_sftp_upload_batch(
                Uuid::new_v4(),
                vec![(id, "/remote/file.txt".into(), local.clone(), 11, vec![])],
            )
            .await
            .expect("conflicting upload");
        until(&mut events, |event| matches!(event, SshSessionEvent::SftpTransfer(SftpTransferEvent::UploadConflict { transfer_id, .. }) if *transfer_id == id)).await;
        worker
            .request_resolve_sftp_conflict(id, choice, true)
            .expect("explicit conflict decision");
        let outcome = until(&mut events, |event| matches!(event, SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { transfer_id, .. } | SftpTransferEvent::Skipped { transfer_id }) if *transfer_id == id)).await;
        if choice == SftpConflictChoice::Skip {
            assert!(matches!(
                outcome,
                SshSessionEvent::SftpTransfer(SftpTransferEvent::Skipped { .. })
            ));
            assert_eq!(
                fixture
                    .files
                    .files
                    .lock()
                    .expect("remote files")
                    .get("/remote/file.txt")
                    .expect("original file"),
                CONTENT
            );
        } else {
            assert!(matches!(
                outcome,
                SshSessionEvent::SftpTransfer(SftpTransferEvent::Completed { .. })
            ));
            assert_eq!(
                fixture
                    .files
                    .files
                    .lock()
                    .expect("remote files")
                    .get("/remote/file.txt")
                    .expect("published file"),
                b"replacement"
            );
        }
    }
    assert!(
        fixture
            .files
            .files
            .lock()
            .expect("remote files")
            .keys()
            .any(|path| path.contains("file (1)")),
        "keep-both publishes a separate name"
    );
    let id = Uuid::new_v4();
    worker
        .request_sftp_write(
            id,
            SftpWriteOperation::ReadEditFile {
                path: "/remote/file.txt".into(),
                max_bytes: 4 * 1024 * 1024,
            },
        )
        .expect("read edit copy");
    let edit = until(&mut events, |event| matches!(event, SshSessionEvent::SftpWrite(SftpWriteEvent::EditFile { operation_id, .. }) if *operation_id == id)).await;
    assert!(
        matches!(edit, SshSessionEvent::SftpWrite(SftpWriteEvent::EditFile { data, expected_size: 11, .. }) if data == b"replacement")
    );
    let id = Uuid::new_v4();
    worker
        .request_sftp_write(
            id,
            SftpWriteOperation::WriteEditFile {
                path: "/remote/file.txt".into(),
                max_bytes: 4 * 1024 * 1024,
                data: b"unsafe overwrite".to_vec(),
                expected_size: 999,
                expected_modified: Some(1234),
            },
        )
        .expect("stale edit request");
    until(&mut events, |event| matches!(event, SshSessionEvent::SftpWrite(SftpWriteEvent::Failed { operation_id, .. }) if *operation_id == id)).await;
    assert_eq!(
        fixture
            .files
            .files
            .lock()
            .expect("remote files")
            .get("/remote/file.txt")
            .expect("protected file"),
        b"replacement"
    );
    let id = Uuid::new_v4();
    worker
        .request_sftp_write(
            id,
            SftpWriteOperation::WriteEditFile {
                path: "/remote/file.txt".into(),
                max_bytes: 4 * 1024 * 1024,
                data: b"edited safely".to_vec(),
                expected_size: 11,
                expected_modified: Some(1234),
            },
        )
        .expect("guarded atomic edit");
    until(&mut events, |event| matches!(event, SshSessionEvent::SftpWrite(SftpWriteEvent::Updated { operation_id, size: 13, .. }) if *operation_id == id)).await;
    assert_eq!(
        fixture
            .files
            .files
            .lock()
            .expect("remote files")
            .get("/remote/file.txt")
            .expect("edited remote file"),
        b"edited safely"
    );
    worker
        .request_list_sftp(88, "/denied".into())
        .expect("denied navigation");
    until(&mut events, |event| {
        matches!(
            event,
            SshSessionEvent::Sftp(SftpBrowserEvent::Failed {
                request_id: Some(88),
                ..
            })
        )
    })
    .await;
    worker
        .shutdown()
        .await
        .expect("worker remains available for shutdown after errors");
}

#[tokio::test]
async fn sftp_download_submitter_waits_for_worker_queue_capacity() {
    let (command_tx, mut command_rx) = mpsc::channel(1);
    let submitter = SftpDownloadSubmitter {
        command_tx,
        batch_id: Some(Uuid::new_v4()),
    };
    submitter
        .submit(
            Uuid::new_v4(),
            "/remote/one.txt".to_owned(),
            std::path::PathBuf::from("/tmp"),
            Vec::new(),
            false,
        )
        .await
        .expect("first download enters the command queue");
    let submitter_for_next = submitter.clone();
    let second = tokio::spawn(async move {
        submitter_for_next
            .submit(
                Uuid::new_v4(),
                "/remote/two.txt".to_owned(),
                std::path::PathBuf::from("/tmp"),
                Vec::new(),
                false,
            )
            .await
    });
    tokio::task::yield_now().await;
    assert!(!second.is_finished(), "full queue applies backpressure");
    assert!(matches!(
        command_rx.recv().await,
        Some(SshCommand::OpenSftpFile { .. })
    ));
    second
        .await
        .expect("second submit task")
        .expect("second download waits and enters the queue");
    assert!(matches!(
        command_rx.recv().await,
        Some(SshCommand::OpenSftpFile { .. })
    ));
}

#[tokio::test]
async fn sftp_upload_submitter_waits_for_a_queue_slot_without_losing_requests() {
    let directory = std::env::temp_dir().join(format!("axssh-upload-queue-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory).expect("isolated upload directory");
    let first_path = directory.join("first.txt");
    let second_path = directory.join("second.txt");
    std::fs::write(&first_path, b"first").expect("first upload source");
    std::fs::write(&second_path, b"second").expect("second upload source");

    let (command_tx, mut command_rx) = mpsc::channel(1);
    let submitter = SftpUploadSubmitter {
        command_tx,
        queue_slots: Arc::new(Semaphore::new(1)),
    };
    let first_id = Uuid::new_v4();
    let first_submitter = submitter.clone();
    let first = tokio::spawn(async move {
        first_submitter
            .submit(
                Uuid::new_v4(),
                vec![(
                    first_id,
                    "/remote/first.txt".into(),
                    first_path,
                    5,
                    Vec::new(),
                )],
            )
            .await
    });
    let Some(SshCommand::OpenSftpUpload {
        request,
        queue_slot,
        accepted,
    }) = command_rx.recv().await
    else {
        panic!("first upload command should be queued");
    };
    assert_eq!(request.transfer_id(), first_id);
    accepted.send(Ok(())).expect("first request accepted");
    first
        .await
        .expect("first submit task")
        .expect("first submit");

    let second_id = Uuid::new_v4();
    let second_submitter = submitter.clone();
    let second = tokio::spawn(async move {
        second_submitter
            .submit(
                Uuid::new_v4(),
                vec![(
                    second_id,
                    "/remote/second.txt".into(),
                    second_path,
                    6,
                    Vec::new(),
                )],
            )
            .await
    });
    tokio::task::yield_now().await;
    assert!(
        !second.is_finished(),
        "full transfer window applies backpressure"
    );
    drop(queue_slot);

    let Some(SshCommand::OpenSftpUpload {
        request, accepted, ..
    }) = command_rx.recv().await
    else {
        panic!("second upload command should be queued after a slot opens");
    };
    assert_eq!(request.transfer_id(), second_id);
    accepted.send(Ok(())).expect("second request accepted");
    second
        .await
        .expect("second submit task")
        .expect("second submit");
    std::fs::remove_dir_all(directory).expect("remove isolated upload directory");
}

#[tokio::test]
async fn failed_worker_rejects_commands_and_preserves_request_limits() {
    let profile = SessionProfile::new("Invalid", "", "fixture");
    let policy = axssh_config::config::SftpTransferSettings::default().policy(None);
    let (worker, mut events) = SshSessionHandle::spawn_sftp(
        &Handle::current(),
        Uuid::new_v4(),
        profile,
        Zeroizing::new(String::new()),
        policy,
    );
    assert!(matches!(
        events.recv().await,
        Some(SshSessionEvent::Failed(_))
    ));
    assert!(events.recv().await.is_none());
    assert!(worker.is_finished());
    assert!(worker.request_resize(80, 24).is_err());
    assert!(worker.request_resize(0, 24).is_err());
    assert!(worker.request_send(Vec::new()).is_ok());
    assert!(worker.request_send_paste(Vec::new()).is_ok());
    assert!(
        worker
            .request_send_motion(Vec::new())
            .expect("empty motion")
    );
    assert!(worker.request_send(vec![0; MAX_INPUT_BYTES + 1]).is_err());
    assert!(
        worker
            .request_send_paste(vec![0; TERMINAL_PASTE_MAX_BYTES + 1])
            .is_err()
    );
    assert!(
        worker
            .request_send_motion(vec![0; MAX_INPUT_BYTES + 1])
            .is_err()
    );
    assert!(worker.request_send(vec![1]).is_err());
    assert!(worker.request_send_paste(vec![1]).is_err());
    assert!(worker.request_send_motion(vec![1]).is_err());
    assert!(worker.request_clipboard_image(b"not PNG".to_vec()).is_err());
    assert!(worker.request_list_sftp(1, "\0".into()).is_err());
    assert!(worker.request_disconnect().is_err());
    worker.shutdown().await.expect("failed worker joins");
}

#[tokio::test]
async fn real_host_key_handler_denies_unknown_mismatched_changed_and_revoked_keys() {
    use russh::client::Handler as _;
    let mut rng = StdRng::seed_from_u64(609);
    let key = PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519).expect("fixture key");
    let other =
        PrivateKey::random(&mut rng, russh::keys::Algorithm::Ed25519).expect("other fixture key");
    let actual = key
        .public_key()
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    let root = std::env::temp_dir().join(format!("axssh-trust-handler-{}", Uuid::new_v4()));
    std::fs::create_dir(&root).expect("isolated trust directory");
    let path = root.join("known_hosts");
    let public = key.public_key().to_openssh().expect("fixture public key");
    let changed = other.public_key().to_openssh().expect("changed public key");
    for (expected, record, accepted) in [
        (None, String::new(), false),
        (Some("SHA256:wrong".to_owned()), String::new(), false),
        (Some(actual.clone()), String::new(), true),
        (None, format!("fixture.invalid {public}\n"), true),
        (
            Some(actual.clone()),
            format!("@revoked fixture.invalid {public}\n"),
            false,
        ),
        (
            Some(actual.clone()),
            format!("fixture.invalid {changed}\n"),
            false,
        ),
    ] {
        std::fs::write(&path, record).expect("isolated public trust record");
        let snapshot =
            known_hosts::Snapshot::load_from_path(&path).expect("deterministic trust snapshot");
        let observation = FingerprintObservation::default();
        let mut handler = ClientHandler::new(
            expected,
            snapshot,
            "fixture.invalid".into(),
            22,
            observation.clone(),
            None,
        );
        assert_eq!(
            handler
                .check_server_key(&key.public_key().clone().into())
                .await
                .expect("real trust decision"),
            accepted
        );
        assert_eq!(
            observation.was_accepted().expect("acceptance observation"),
            Some(accepted)
        );
    }
    std::fs::remove_dir_all(root).expect("remove isolated trust records");
}
