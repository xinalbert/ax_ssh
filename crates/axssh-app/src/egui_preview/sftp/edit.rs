use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result, ensure};
use axssh_transport::sftp::{SftpWriteEvent, SftpWriteOperation};
use axssh_transport::ssh::SshSessionHandle;
use sha1::{Digest, Sha1};
use tokio::sync::watch;
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::remote_edit_files::{create_copy, read_copy, remove_unused_copy};

use super::directory::Directory;
use super::worker::Frame;

#[derive(Clone)]
pub(super) struct View {
    pub(super) name: String,
    pub(super) local: PathBuf,
    pub(super) busy: bool,
}

pub(super) struct Copy {
    path: String,
    local: PathBuf,
    size: u64,
    modified: Option<u32>,
    stamp: [u8; 20],
}

enum Pending {
    Read { id: Uuid, path: String },
    Write { id: Uuid, stamp: [u8; 20] },
}

pub(super) enum Work {
    Opened(Copy),
    Read(Vec<u8>),
    Cancelled,
}

#[derive(Default)]
pub(super) struct Editor {
    copy: Option<Copy>,
    pending: Option<Pending>,
    pub(super) tasks: JoinSet<Result<Work>>,
    stopped: Arc<AtomicBool>,
}

impl Editor {
    pub(super) fn view(&self) -> Option<View> {
        let copy = self.copy.as_ref()?;
        Some(View {
            name: copy.path.clone(),
            local: copy.local.clone(),
            busy: self.pending.is_some() || !self.tasks.is_empty(),
        })
    }

    pub(super) fn open(
        &mut self,
        worker: &SshSessionHandle,
        directory: &Directory,
        path: String,
        max_bytes: u64,
    ) -> Result<()> {
        ensure!(
            self.copy.is_none() && self.pending.is_none() && self.tasks.is_empty(),
            "Close the active edit first."
        );
        ensure!(
            directory.transfer_ready(),
            "Refresh the remote directory first."
        );
        let entry = directory
            .listing
            .entries
            .iter()
            .find(|entry| entry.path == path && entry.regular_file)
            .context("Remote file is no longer listed.")?;
        super::preview::suffix(&path)?;
        ensure!(
            entry.size <= max_bytes,
            "Remote file exceeds the configured edit limit."
        );
        let id = Uuid::new_v4();
        worker.request_sftp_write(
            id,
            SftpWriteOperation::ReadEditFile {
                path: path.clone(),
                max_bytes,
            },
        )?;
        self.pending = Some(Pending::Read { id, path });
        Ok(())
    }

    pub(super) fn event(
        &mut self,
        event: &SftpWriteEvent,
        updates: &watch::Sender<Option<Frame>>,
        max_bytes: u64,
    ) -> Option<Result<String>> {
        match (self.pending.as_ref()?, event) {
            (
                Pending::Read { id, path },
                SftpWriteEvent::EditFile {
                    operation_id,
                    path: actual,
                    data,
                    expected_size,
                    expected_modified,
                },
            ) if id == operation_id => {
                let matches = actual == path;
                self.pending = None;
                if !matches {
                    return Some(Err(anyhow::anyhow!("Remote edit path changed.")));
                }
                let (path, data, size, modified) = (
                    actual.clone(),
                    data.clone(),
                    *expected_size,
                    *expected_modified,
                );
                let updates = updates.clone();
                let stopped = self.stopped.clone();
                self.tasks.spawn_blocking(move || {
                    if updates.is_closed() || stopped.load(Ordering::Acquire) {
                        return Ok(Work::Cancelled);
                    }
                    let local = create_copy(&path, &data, max_bytes)?;
                    if updates.is_closed() || stopped.load(Ordering::Acquire) {
                        remove_unused_copy(&local);
                        return Ok(Work::Cancelled);
                    }
                    if let Err(error) = crate::file_open::open_regular_file(&local) {
                        remove_unused_copy(&local);
                        return Err(error);
                    }
                    Ok(Work::Opened(Copy {
                        path,
                        local,
                        size,
                        modified,
                        stamp: Sha1::digest(&data).into(),
                    }))
                });
                Some(Ok("Opening the remote edit copy…".into()))
            }
            (
                Pending::Write { id, stamp },
                SftpWriteEvent::Updated {
                    operation_id,
                    path,
                    size,
                    modified,
                },
            ) if id == operation_id => {
                let saved = *stamp;
                self.pending = None;
                Some((|| {
                    let copy = self
                        .copy
                        .as_mut()
                        .filter(|copy| copy.path == *path)
                        .context("Remote edit result did not match the open file.")?;
                    copy.size = *size;
                    copy.modified = *modified;
                    copy.stamp = saved;
                    Ok("Saved changes to the remote file.".into())
                })())
            }
            (
                Pending::Read { id, .. } | Pending::Write { id, .. },
                SftpWriteEvent::Failed {
                    operation_id,
                    message,
                },
            ) if id == operation_id => {
                self.pending = None;
                Some(Err(anyhow::anyhow!("{message}")))
            }
            _ => None,
        }
    }

    pub(super) fn upload(&mut self, max_bytes: u64) -> Result<()> {
        ensure!(
            self.pending.is_none() && self.tasks.is_empty(),
            "Wait for the active edit operation."
        );
        let local = self
            .copy
            .as_ref()
            .context("No remote edit copy is open.")?
            .local
            .clone();
        self.tasks
            .spawn_blocking(move || read_copy(&local, max_bytes).map(Work::Read));
        Ok(())
    }

    pub(super) fn finish(
        &mut self,
        worker: &SshSessionHandle,
        work: Work,
        max_bytes: u64,
    ) -> Result<String> {
        match work {
            Work::Opened(copy) => {
                self.copy = Some(copy);
                Ok("Edit in the default app, then upload the saved changes.".into())
            }
            Work::Read(data) => {
                let copy = self.copy.as_ref().context("No remote edit copy is open.")?;
                let stamp = Sha1::digest(&data).into();
                if copy.stamp == stamp {
                    return Ok("The local copy has no saved changes.".into());
                }
                let id = Uuid::new_v4();
                worker.request_sftp_write(
                    id,
                    SftpWriteOperation::WriteEditFile {
                        path: copy.path.clone(),
                        max_bytes,
                        data,
                        expected_size: copy.size,
                        expected_modified: copy.modified,
                    },
                )?;
                self.pending = Some(Pending::Write { id, stamp });
                Ok("Uploading the saved edit…".into())
            }
            Work::Cancelled => Ok(String::new()),
        }
    }

    pub(super) fn close(&mut self) -> Result<String> {
        ensure!(
            self.pending.is_none() && self.tasks.is_empty(),
            "Wait for the active edit operation."
        );
        let copy = self.copy.take().context("No remote edit copy is open.")?;
        Ok(format!("Local edit copy kept at {}", copy.local.display()))
    }

    pub(super) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }
}
