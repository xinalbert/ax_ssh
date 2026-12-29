//! Explicit SFTP file activation. Remote copies are never written back.
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result, ensure};
use axssh_transport::sftp::{SftpTransferEvent, SftpWriteEvent, SftpWriteOperation};
use axssh_transport::ssh::SshSessionHandle;
use tempfile::{TempDir, TempPath};
use tokio::sync::watch;
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::terminal_targets::SourcePosition;

use super::directory::{Directory, Entry, Side};
use super::worker::Frame;

const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_COPIES: usize = 8;

pub(super) fn suffix(path: &str) -> Result<String> {
    let ext = path
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    ensure!(
        matches!(
            ext.as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "bmp"
                | "webp"
                | "tif"
                | "tiff"
                | "heic"
                | "avif"
                | "pdf"
                | "txt"
                | "log"
                | "md"
                | "json"
                | "yaml"
                | "yml"
                | "toml"
                | "xml"
                | "csv"
                | "tsv"
                | "docx"
                | "xlsx"
                | "pptx"
                | "odt"
                | "ods"
                | "odp"
                | "mp3"
                | "wav"
                | "flac"
                | "m4a"
                | "mp4"
                | "mov"
                | "mkv"
                | "webm"
        ),
        "This file type is not enabled for direct opening."
    );
    Ok(format!(".{ext}"))
}

fn source_suffix(path: &str) -> String {
    path.rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| {
            matches!(
                ext.as_str(),
                "c" | "cc"
                    | "cpp"
                    | "cs"
                    | "css"
                    | "go"
                    | "h"
                    | "hpp"
                    | "html"
                    | "java"
                    | "jsx"
                    | "kt"
                    | "lua"
                    | "md"
                    | "py"
                    | "rb"
                    | "rs"
                    | "sql"
                    | "swift"
                    | "toml"
                    | "ts"
                    | "tsx"
                    | "txt"
                    | "yaml"
                    | "yml"
            )
        })
        .map_or_else(|| ".txt".into(), |ext| format!(".{ext}"))
}

fn local_target(path: &str, directory: &str, size: u64) -> Result<PathBuf> {
    let path = Path::new(path);
    let metadata = std::fs::symlink_metadata(path).context("Cannot inspect local file")?;
    ensure!(
        metadata.is_file()
            && metadata.len() == size
            && path.parent() == Some(Path::new(directory))
            && path.canonicalize()? == path,
        "Local file changed. Refresh the directory."
    );
    Ok(path.to_owned())
}

fn copy(extension: &str, data: &[u8]) -> Result<TempPath> {
    ensure!(
        data.len() as u64 <= MAX_BYTES,
        "File exceeds the 8 MiB limit."
    );
    let mut file = tempfile::Builder::new()
        .prefix("axssh-view-")
        .suffix(extension)
        .tempfile()
        .context("Cannot create private copy")?;
    file.write_all(data).context("Cannot write private copy")?;
    file.flush().context("Cannot finish private copy")?;
    Ok(file.into_temp_path())
}

pub(super) enum Copy {
    Preview(TempPath),
    Source(TempDir),
}

impl Copy {
    fn close(self) {
        let result = match self {
            Self::Preview(file) => file.close(),
            Self::Source(directory) => directory.close(),
        };
        if let Err(error) = result {
            tracing::warn!(%error, "Cannot remove SFTP temporary copy");
        }
    }
}

pub(super) struct SourceDownload {
    id: Uuid,
    remote: String,
    size: u64,
    position: SourcePosition,
    directory: TempDir,
    path: PathBuf,
}

impl SourceDownload {
    fn prepare(remote: String, size: u64, position: SourcePosition) -> Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix("axssh-source-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let directory = builder
            .tempdir()
            .context("Cannot create source download directory")?;
        let path = directory
            .path()
            .canonicalize()
            .context("Cannot resolve source download directory")?
            .join(format!("source{}", source_suffix(&remote)));
        Ok(Self {
            id: Uuid::new_v4(),
            remote,
            size,
            position,
            directory,
            path,
        })
    }
}

pub(super) enum Work {
    Opened(Option<Copy>),
    Prepared(SourceDownload),
}

#[derive(Default)]
pub(super) struct Opener {
    pending: Option<(Uuid, String)>,
    source: Option<SourceDownload>,
    pub(super) tasks: JoinSet<Result<Work>>,
    copies: VecDeque<Copy>,
    stopped: Arc<AtomicBool>,
}

fn ready_file<'a>(directory: &'a Directory, path: &str) -> Result<&'a Entry> {
    ensure!(directory.transfer_ready(), "Refresh the directory first.");
    directory
        .listing
        .entries
        .iter()
        .find(|entry| entry.path == path && entry.regular_file)
        .context("File is no longer listed.")
}

impl Opener {
    fn ensure_idle(&self) -> Result<()> {
        ensure!(
            self.pending.is_none() && self.source.is_none() && self.tasks.is_empty(),
            "A file is already opening."
        );
        Ok(())
    }

    pub(super) fn start(
        &mut self,
        worker: &SshSessionHandle,
        directory: &Directory,
        side: Side,
        path: String,
        updates: &watch::Sender<Option<Frame>>,
    ) -> Result<()> {
        self.ensure_idle()?;
        let entry = ready_file(directory, &path)?;
        suffix(&path)?;
        if side == Side::Local {
            let directory = directory.listing.path.clone();
            let size = entry.size;
            let updates = updates.clone();
            let stopped = self.stopped.clone();
            self.tasks.spawn_blocking(move || {
                let path = local_target(&path, &directory, size)?;
                if !updates.is_closed() && !stopped.load(Ordering::Acquire) {
                    crate::file_open::open_regular_file(&path)?;
                }
                Ok(Work::Opened(None))
            });
        } else {
            ensure!(
                entry.size <= MAX_BYTES,
                "Direct opening is limited to 8 MiB. Download this file instead."
            );
            let id = Uuid::new_v4();
            worker.request_sftp_write(
                id,
                SftpWriteOperation::ReadEditFile {
                    path: path.clone(),
                    max_bytes: MAX_BYTES,
                },
            )?;
            self.pending = Some((id, path));
        }
        Ok(())
    }

    pub(super) fn start_source(
        &mut self,
        directory: &Directory,
        path: String,
        position: SourcePosition,
    ) -> Result<()> {
        self.ensure_idle()?;
        let size = ready_file(directory, &path)?.size;
        self.tasks.spawn_blocking(move || {
            SourceDownload::prepare(path, size, position).map(Work::Prepared)
        });
        Ok(())
    }

    pub(super) fn event(
        &mut self,
        event: SftpWriteEvent,
        updates: &watch::Sender<Option<Frame>>,
    ) -> Result<()> {
        let Some((id, path)) = &self.pending else {
            return Ok(());
        };
        match event {
            SftpWriteEvent::EditFile {
                operation_id,
                path: actual,
                data,
                ..
            } if operation_id == *id => {
                let matches = actual == *path;
                self.pending = None;
                ensure!(matches, "Unexpected remote file path.");
                let updates = updates.clone();
                let stopped = self.stopped.clone();
                let expired = self.expire_copy();
                self.tasks.spawn_blocking(move || {
                    if let Some(old) = expired {
                        old.close();
                    }
                    let file = copy(&suffix(&actual)?, &data)?;
                    if updates.is_closed() || stopped.load(Ordering::Acquire) {
                        return Ok(Work::Opened(None));
                    }
                    crate::file_open::open_regular_file(&file)?;
                    Ok(Work::Opened(Some(Copy::Preview(file))))
                });
            }
            SftpWriteEvent::Failed {
                operation_id,
                message,
            } if operation_id == *id => {
                self.pending = None;
                anyhow::bail!("{message}");
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn transfer_event(
        &mut self,
        event: &SftpTransferEvent,
        updates: &watch::Sender<Option<Frame>>,
    ) -> bool {
        let Some(pending) = &self.source else {
            return false;
        };
        let outcome = match event {
            SftpTransferEvent::Completed {
                transfer_id,
                local_path,
                ..
            } if *transfer_id == pending.id => {
                if *local_path == pending.path {
                    Ok(())
                } else {
                    Err(anyhow::anyhow!("Unexpected source download destination."))
                }
            }
            SftpTransferEvent::Failed {
                transfer_id,
                message,
                ..
            } if *transfer_id == pending.id => Err(anyhow::anyhow!("{message}")),
            SftpTransferEvent::Cancelled { transfer_id }
            | SftpTransferEvent::Skipped { transfer_id }
                if *transfer_id == pending.id =>
            {
                Err(anyhow::anyhow!("Source download cancelled."))
            }
            _ => return false,
        };
        let Some(source) = self.source.take() else {
            return false;
        };
        let updates = updates.clone();
        let stopped = self.stopped.clone();
        let expired = outcome.is_ok().then(|| self.expire_copy()).flatten();
        self.tasks.spawn_blocking(move || {
            if let Some(old) = expired {
                old.close();
            }
            outcome?;
            if updates.is_closed() || stopped.load(Ordering::Acquire) {
                return Ok(Work::Opened(None));
            }
            let metadata = std::fs::symlink_metadata(&source.path)
                .context("Cannot inspect downloaded source file")?;
            ensure!(
                metadata.is_file() && metadata.len() == source.size,
                "Downloaded source file changed before opening."
            );
            crate::file_open::open_terminal_file(&source.path, Some(source.position))?;
            Ok(Work::Opened(Some(Copy::Source(source.directory))))
        });
        true
    }

    fn expire_copy(&mut self) -> Option<Copy> {
        if self.copies.len() >= MAX_COPIES {
            self.copies.pop_front()
        } else {
            None
        }
    }

    pub(super) fn finish(&mut self, worker: &SshSessionHandle, result: Result<Work>) -> String {
        match result {
            Ok(Work::Prepared(source)) => {
                match worker.request_open_sftp_file_at_local_path(
                    source.id,
                    source.remote.clone(),
                    source.path.clone(),
                    source.size,
                ) {
                    Ok(()) => {
                        self.source = Some(source);
                        "Downloading source file…".into()
                    }
                    Err(error) => format!("Cannot queue source download: {error:#}"),
                }
            }
            Ok(Work::Opened(Some(copy))) => {
                self.copies.push_back(copy);
                "Sent temporary copy to the local app. Changes are not uploaded.".into()
            }
            Ok(Work::Opened(None)) => "Sent local file to the default app.".into(),
            Err(error) => format!("Cannot open file: {error:#}"),
        }
    }

    pub(super) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    pub(super) async fn shutdown(mut self) {
        self.tasks.shutdown().await;
        if let Err(error) = tokio::task::spawn_blocking(move || {
            if let Some(source) = self.source {
                Copy::Source(source.directory).close();
            }
            self.copies.into_iter().for_each(Copy::close);
        })
        .await
        {
            tracing::warn!(%error, "SFTP temporary file cleanup failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_keep_only_a_safe_suffix_and_complete_bytes() {
        let file = copy(&suffix("../../private name.JPEG").unwrap(), b"sample").unwrap();
        assert_eq!(file.extension().unwrap(), "jpeg");
        assert!(!file.to_string_lossy().contains("private name"));
        assert_eq!(std::fs::read(&file).unwrap(), b"sample");
        let path = file.to_path_buf();
        drop(file);
        assert!(!path.exists());
        for name in [
            "file",
            "photo.png.exe",
            "go.desktop",
            "a.lnk",
            "a.command",
            "a.bat",
            "a.url",
        ] {
            assert!(suffix(name).is_err());
        }
        assert!(copy(".txt", &vec![0; MAX_BYTES as usize + 1]).is_err());
    }
    #[test]
    fn local_files_must_still_match_listing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let path = root.join("file.txt");
        std::fs::write(&path, b"abc").unwrap();
        let file = path.to_str().unwrap();
        let parent = root.to_str().unwrap();
        assert!(local_target(file, parent, 3).is_ok());
        assert!(local_target(file, parent, 4).is_err());
        assert!(local_target(file, "elsewhere", 3).is_err());
    }
    #[tokio::test]
    async fn disconnected_tab_discards_completed_copy() {
        let (updates, _rx) = watch::channel(None);
        let id = Uuid::new_v4();
        let mut opener = Opener {
            pending: Some((id, "/a.png".into())),
            ..Default::default()
        };
        opener.stop();
        opener
            .event(
                SftpWriteEvent::EditFile {
                    operation_id: id,
                    path: "/a.png".into(),
                    data: vec![1],
                    expected_size: 1,
                    expected_modified: None,
                },
                &updates,
            )
            .unwrap();
        assert!(matches!(
            opener.tasks.join_next().await.unwrap().unwrap().unwrap(),
            Work::Opened(None)
        ));
        opener.shutdown().await;
    }

    #[tokio::test]
    async fn large_source_download_uses_the_system_temp_directory_and_cleans_up_on_cancel() {
        let (updates, _rx) = watch::channel(None);
        let remote = "/remote/large.rs".to_owned();
        let position = SourcePosition {
            line: 42,
            column: Some(7),
        };
        let mut listing = Directory::default();
        listing.complete(super::super::directory::Listing {
            path: "/remote".into(),
            entries: Arc::new(vec![Entry {
                name: "large.rs".into(),
                path: remote.clone(),
                directory: false,
                symlink: false,
                regular_file: true,
                size: MAX_BYTES + 1,
                modified: String::new(),
            }]),
            ..Default::default()
        });
        let mut opener = Opener::default();
        opener.start_source(&listing, remote, position).unwrap();
        let Work::Prepared(source) = opener.tasks.join_next().await.unwrap().unwrap().unwrap()
        else {
            panic!("source download should be prepared");
        };
        assert_eq!(source.position, position);
        assert_eq!(source.size, MAX_BYTES + 1);
        assert_eq!(source.path.file_name().unwrap(), "source.rs");
        assert_eq!(
            source.path.parent().and_then(Path::parent).unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        let directory = source.directory.path().to_owned();
        let transfer_id = source.id;
        let stale = SftpTransferEvent::Completed {
            transfer_id: Uuid::new_v4(),
            local_path: source.path.clone(),
            total_bytes: source.size,
        };
        opener.source = Some(source);
        assert!(!opener.transfer_event(&stale, &updates));
        assert!(opener.tasks.is_empty());

        assert!(opener.transfer_event(&SftpTransferEvent::Cancelled { transfer_id }, &updates));
        assert!(opener.tasks.join_next().await.unwrap().unwrap().is_err());
        assert!(!directory.exists());
    }

    #[tokio::test]
    async fn late_source_completion_does_not_open_after_tab_shutdown() {
        let (updates, _rx) = watch::channel(None);
        let position = SourcePosition {
            line: 1,
            column: None,
        };
        let source = SourceDownload::prepare("/remote/file.rs".into(), 3, position).unwrap();
        let directory = source.directory.path().to_owned();
        let completed = SftpTransferEvent::Completed {
            transfer_id: source.id,
            local_path: source.path.clone(),
            total_bytes: source.size,
        };
        // Leave the destination absent so any attempt to open it fails in the task.
        let mut opener = Opener {
            source: Some(source),
            ..Default::default()
        };
        opener.stop();
        assert!(opener.transfer_event(&completed, &updates));
        assert!(matches!(
            opener.tasks.join_next().await.unwrap().unwrap().unwrap(),
            Work::Opened(None)
        ));
        assert!(!directory.exists());
        opener.shutdown().await;
    }

    #[test]
    fn stale_read_cannot_trigger_an_open() {
        let (updates, _rx) = watch::channel(None);
        let id = Uuid::new_v4();
        let mut opener = Opener {
            pending: Some((id, "/a.png".into())),
            ..Default::default()
        };
        let event = |operation_id| SftpWriteEvent::EditFile {
            operation_id,
            path: "/b.png".into(),
            data: vec![],
            expected_size: 0,
            expected_modified: None,
        };
        opener.event(event(Uuid::new_v4()), &updates).unwrap();
        assert!(opener.pending.is_some());
        assert!(opener.event(event(id), &updates).is_err());
        assert!(opener.tasks.is_empty());
    }
}
