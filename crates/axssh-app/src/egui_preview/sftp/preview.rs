//! Explicit SFTP file activation. Remote copies are never written back.
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result, ensure};
use axssh_transport::sftp::{SftpWriteEvent, SftpWriteOperation};
use axssh_transport::ssh::SshSessionHandle;
use tempfile::TempPath;
use tokio::sync::watch;
use tokio::task::JoinSet;
use uuid::Uuid;

use super::directory::{Directory, Side};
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

fn copy(path: &str, data: &[u8]) -> Result<TempPath> {
    ensure!(
        data.len() as u64 <= MAX_BYTES,
        "File exceeds the 8 MiB limit."
    );
    let mut file = tempfile::Builder::new()
        .prefix("axssh-view-")
        .suffix(&suffix(path)?)
        .tempfile()
        .context("Cannot create private copy")?;
    file.write_all(data).context("Cannot write private copy")?;
    file.flush().context("Cannot finish private copy")?;
    Ok(file.into_temp_path())
}

#[derive(Default)]
pub(super) struct Opener {
    pending: Option<(Uuid, String)>,
    pub(super) tasks: JoinSet<Result<Option<TempPath>>>,
    copies: VecDeque<TempPath>,
    stopped: Arc<AtomicBool>,
}

impl Opener {
    pub(super) fn start(
        &mut self,
        worker: &SshSessionHandle,
        directory: &Directory,
        side: Side,
        path: String,
        updates: &watch::Sender<Option<Frame>>,
    ) -> Result<()> {
        ensure!(
            self.pending.is_none() && self.tasks.is_empty(),
            "A file is already opening."
        );
        ensure!(directory.transfer_ready(), "Refresh the directory first.");
        let entry = directory
            .listing
            .entries
            .iter()
            .find(|entry| entry.path == path && entry.regular_file)
            .context("File is no longer listed.")?;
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
                Ok(None)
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
                let expired = if self.copies.len() >= MAX_COPIES {
                    self.copies.pop_front()
                } else {
                    None
                };
                self.tasks.spawn_blocking(move || {
                    if let Some(old) = expired {
                        remove(old);
                    }
                    let file = copy(&actual, &data)?;
                    if updates.is_closed() || stopped.load(Ordering::Acquire) {
                        return Ok(None);
                    }
                    crate::file_open::open_regular_file(&file)?;
                    Ok(Some(file))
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

    pub(super) fn finish(&mut self, result: Result<Option<TempPath>>) -> String {
        match result {
            Ok(Some(file)) => {
                self.copies.push_back(file);
                "Sent temporary copy to the default app. Changes are not uploaded.".into()
            }
            Ok(None) => "Sent local file to the default app.".into(),
            Err(error) => format!("Cannot open file: {error:#}"),
        }
    }

    pub(super) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    pub(super) async fn shutdown(mut self) {
        self.tasks.shutdown().await;
        if let Err(error) =
            tokio::task::spawn_blocking(move || self.copies.into_iter().for_each(remove)).await
        {
            tracing::warn!(%error,"SFTP temporary file cleanup failed");
        }
    }
}

fn remove(file: TempPath) {
    if let Err(error) = file.close() {
        tracing::warn!(%error,"Cannot remove SFTP temporary copy");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_keep_only_a_safe_suffix_and_complete_bytes() {
        let file = copy("../../private name.JPEG", b"sample").unwrap();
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
        assert!(copy("big.txt", &vec![0; MAX_BYTES as usize + 1]).is_err());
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
        assert!(
            opener
                .tasks
                .join_next()
                .await
                .unwrap()
                .unwrap()
                .unwrap()
                .is_none()
        );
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
