use axssh_core::{TerminalOutputChunk, terminal_dimensions::TerminalSize};
use axssh_transport::{
    local_shell::{LocalShellEvent, LocalShellHandle},
    ssh::{SshSessionEvent, SshSessionHandle},
};
use tokio::sync::mpsc;

use crate::connection_latency::Observation;

pub(super) enum Backend {
    Local(LocalShellHandle, mpsc::Receiver<LocalShellEvent>),
    Ssh(SshSessionHandle, mpsc::Receiver<SshSessionEvent>),
}

pub(super) enum Event {
    Output(TerminalOutputChunk),
    Finished(String),
    Latency(Observation),
}

impl Backend {
    pub(super) fn local(shell: String, size: TerminalSize) -> Self {
        let (worker, events) = LocalShellHandle::spawn_with_program(
            shell,
            size.columns(),
            size.rows(),
            axssh_transport::TerminalProgram::AxSsh,
        );
        Self::Local(worker, events)
    }

    pub(super) async fn next(&mut self) -> Option<Event> {
        loop {
            match self {
                Self::Local(_, events) => match events.recv().await? {
                    LocalShellEvent::Output(chunk) => return Some(Event::Output(chunk)),
                    LocalShellEvent::Exited { status } => {
                        return Some(Event::Finished(format!("Shell exited ({status}).")));
                    }
                    LocalShellEvent::Failed(reason) => return Some(Event::Finished(reason)),
                    LocalShellEvent::Started { .. } | LocalShellEvent::Resized { .. } => {}
                },
                Self::Ssh(_, events) => match events.recv().await? {
                    SshSessionEvent::Output(chunk) => return Some(Event::Output(chunk)),
                    SshSessionEvent::ShellExited => {
                        return Some(Event::Finished("Remote shell exited.".into()));
                    }
                    SshSessionEvent::Disconnected => return None,
                    SshSessionEvent::Failed(reason) => return Some(Event::Finished(reason)),
                    event => {
                        if let Some(sample) = Observation::from_event(&event) {
                            return Some(Event::Latency(sample));
                        }
                    }
                },
            }
        }
    }

    pub(super) fn set_latency_foreground(&self, foreground: bool) {
        if let Self::Ssh(worker, _) = self {
            worker.set_latency_foreground(foreground);
        }
    }

    pub(super) fn send(&self, bytes: Vec<u8>) -> anyhow::Result<()> {
        match self {
            Self::Local(worker, _) => worker.request_send(bytes),
            Self::Ssh(worker, _) => worker.request_send(bytes),
        }
    }

    pub(super) fn paste(&self, bytes: Vec<u8>) -> anyhow::Result<()> {
        match self {
            Self::Local(worker, _) => worker.request_send_paste(bytes),
            Self::Ssh(worker, _) => worker.request_send_paste(bytes),
        }
    }

    pub(super) fn resize(&self, size: TerminalSize) -> anyhow::Result<()> {
        let (columns, rows) = (size.columns(), size.rows());
        let (width, height) = (size.pixel_width(), size.pixel_height());
        match self {
            Self::Local(worker, _) => {
                worker.request_resize_with_pixels(columns, rows, width, height)
            }
            Self::Ssh(worker, _) => worker.request_resize_with_pixels(columns, rows, width, height),
        }
    }

    pub(super) async fn shutdown(self) {
        let result = match self {
            Self::Local(worker, events) => {
                drop(events);
                worker.shutdown().await
            }
            Self::Ssh(worker, events) => {
                drop(events);
                worker.shutdown().await
            }
        };
        if let Err(error) = result {
            tracing::warn!(%error, "egui preview could not finish terminal shutdown");
        }
    }
}
