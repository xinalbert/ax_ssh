use std::io::Write;

use anyhow::{Context, anyhow, ensure};
use axssh_core::terminal_input::TERMINAL_PASTE_MAX_BYTES;
use axssh_media::media::{MAX_ATTACHMENTS, PrivateMediaFile, encode_clipboard_png};
use axssh_terminal::terminal::TerminalModel;
use tokio::task::JoinSet;

use super::Backend;

#[derive(Clone, Copy)]
pub(in crate::egui_preview) enum Failure {
    Read,
    Image,
    Input,
    Busy,
}

impl Failure {
    pub(in crate::egui_preview) fn message(self) -> &'static str {
        match self {
            Self::Read => "terminal-paste-read-failed",
            Self::Image => "terminal-paste-image-failed",
            Self::Input => "terminal-input-busy",
            Self::Busy => "terminal-paste-busy",
        }
    }
}

pub(super) enum Paste {
    Empty,
    Text(String),
    RemoteImage(Vec<u8>),
    LocalImage(PrivateMediaFile),
    RemotePath(String),
}

#[derive(Default)]
pub(super) struct Clipboard {
    pub(super) pending: JoinSet<Result<Paste, Failure>>,
    files: Vec<PrivateMediaFile>,
}

impl Clipboard {
    pub(super) fn start(&mut self, shell: &Backend) -> Result<(), Failure> {
        if !self.pending.is_empty() {
            return Err(Failure::Busy);
        }
        let local = matches!(shell, Backend::Local(..));
        let local_capacity = self.files.len() < MAX_ATTACHMENTS;
        self.pending
            .spawn_blocking(move || read(local, local_capacity));
        Ok(())
    }

    pub(super) fn finish(
        &mut self,
        paste: Paste,
        shell: &Backend,
        terminal: &mut TerminalModel,
    ) -> Result<(), Failure> {
        let text = match paste {
            Paste::Empty => return Ok(()),
            Paste::Text(text) => text,
            Paste::RemotePath(path) => attachment_text(&path).ok_or(Failure::Image)?,
            Paste::LocalImage(file) => {
                let text = file.path().to_str().and_then(attachment_text);
                // Keep ownership until session shutdown, including if paste fails.
                self.files.push(file);
                text.ok_or(Failure::Image)?
            }
            Paste::RemoteImage(png) => {
                let Backend::Ssh(worker, _) = shell else {
                    return Err(Failure::Image);
                };
                let reply = worker
                    .request_clipboard_image(png)
                    .map_err(|_| Failure::Image)?;
                self.pending.spawn(async move {
                    match reply.await {
                        Ok(Ok(path)) => Ok(Paste::RemotePath(path)),
                        _ => Err(Failure::Image),
                    }
                });
                return Ok(());
            }
        };
        if let Some(bytes) = terminal.encode_paste(&text) {
            shell.paste(bytes).map_err(|_| Failure::Input)?;
            terminal.scroll_to_bottom();
        }
        Ok(())
    }

    pub(super) async fn shutdown(mut self) {
        // Blocking reads may already be running. Keep the permit until they
        // finish, then dispose of any file that never reached the terminal.
        self.pending.abort_all();
        while let Some(result) = self.pending.join_next().await {
            if let Ok(Ok(Paste::LocalImage(file))) = result {
                self.files.push(file);
            }
        }
        if !self.files.is_empty()
            && let Err(error) = tokio::task::spawn_blocking(move || drop(self.files)).await
        {
            tracing::warn!(%error, "clipboard file cleanup task failed");
        }
    }
}

fn read(local: bool, local_capacity: bool) -> Result<Paste, Failure> {
    let mut clipboard = arboard::Clipboard::new().map_err(|_| Failure::Read)?;
    match clipboard.get_image() {
        Ok(image) => {
            return prepare_image(image, local, local_capacity).map_err(|_| Failure::Image);
        }
        Err(arboard::Error::ContentNotAvailable) => {}
        Err(_) => return Err(Failure::Read),
    }
    match clipboard.get_text() {
        Ok(contents) => text(contents),
        Err(arboard::Error::ContentNotAvailable) => Ok(Paste::Empty),
        Err(_) => Err(Failure::Read),
    }
}

fn text(text: String) -> Result<Paste, Failure> {
    if text.len() <= TERMINAL_PASTE_MAX_BYTES {
        Ok(Paste::Text(text))
    } else {
        Err(Failure::Input)
    }
}

fn prepare_image(
    image: arboard::ImageData<'static>,
    local: bool,
    local_capacity: bool,
) -> anyhow::Result<Paste> {
    ensure!(!local || local_capacity, "session attachment limit reached");
    let png = encode_clipboard_png(image.width, image.height, &image.bytes)?;
    if !local {
        return Ok(Paste::RemoteImage(png));
    }
    let (owner, mut file) = PrivateMediaFile::create("png")?;
    let path = owner
        .path()
        .to_str()
        .ok_or_else(|| anyhow!("invalid attachment path"))?;
    ensure!(
        !path.chars().any(char::is_control),
        "invalid attachment path"
    );
    file.write_all(&png).context("cannot save clipboard PNG")?;
    file.flush().context("cannot flush clipboard PNG")?;
    Ok(Paste::LocalImage(owner))
}

fn attachment_text(path: &str) -> Option<String> {
    if path.is_empty() || path.chars().any(char::is_control) {
        return None;
    }
    if path
        .chars()
        .all(|ch| ch.is_alphanumeric() || "/._-".contains(ch))
    {
        Some(path.to_owned())
    } else {
        Some(format!("'{}'", path.replace('\'', "'\\''")))
    }
}

#[cfg(test)]
mod tests;
