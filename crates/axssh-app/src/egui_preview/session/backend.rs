use axssh_config::config::{SerialConfig, TelnetConfig};
use axssh_core::{TerminalOutputChunk, terminal_dimensions::TerminalSize};
use axssh_transport::{
    local_shell::{LocalShellEvent, LocalShellHandle},
    serial::{SerialSessionEvent, SerialSessionHandle, discover_serial_ports, resolve_serial_port},
    ssh::{SshSessionEvent, SshSessionHandle, SshTool, SshToolResult},
    telnet::{TelnetSessionEvent, TelnetSessionHandle},
};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::connection_latency::Observation;

use super::super::remote_command::{Failure, Outcome, Request};
use super::X11Status;
use crate::egui_preview::forwarding;

pub(super) enum Backend {
    Local(LocalShellHandle, mpsc::Receiver<LocalShellEvent>),
    Ssh(SshSessionHandle, mpsc::Receiver<SshSessionEvent>),
    Telnet(TelnetSessionHandle, mpsc::Receiver<TelnetSessionEvent>),
    Serial(SerialSessionHandle, mpsc::Receiver<SerialSessionEvent>),
}

pub(super) enum Event {
    Output(TerminalOutputChunk),
    Finished(String),
    Lost(String),
    Latency(Observation),
    X11(X11Status),
    AgentUnavailable,
    SystemRelease(Option<String>),
}

pub(super) struct RemoteCommand {
    worker_reply: oneshot::Receiver<anyhow::Result<SshToolResult>>,
    reply: oneshot::Sender<Outcome>,
}

impl RemoteCommand {
    pub(super) async fn outcome(&mut self) -> Outcome {
        match (&mut self.worker_reply).await {
            Ok(Ok(SshToolResult::Command {
                stdout,
                stderr,
                exit_status,
                exit_signal,
                truncated,
            })) => Outcome::Finished {
                stdout: String::from_utf8_lossy(&stdout).into_owned(),
                stderr: String::from_utf8_lossy(&stderr).into_owned(),
                exit_status,
                exit_signal,
                truncated,
            },
            Ok(Ok(SshToolResult::CommandCancelled)) => Outcome::Cancelled,
            Ok(Err(error)) if error.is::<tokio::time::error::Elapsed>() => Outcome::TimedOut,
            Err(_) => Outcome::Failed(Failure::Disconnected),
            _ => Outcome::Failed(Failure::Execution),
        }
    }

    pub(super) fn finish(self, outcome: Outcome) {
        let _dialog_closed = self.reply.send(outcome);
    }
}

pub(super) type Forwarding = JoinSet<(Option<forwarding::Reply>, forwarding::Result)>;

impl Backend {
    pub(super) fn forward(
        &self,
        request: forwarding::Request,
        reply: Option<forwarding::Reply>,
        pending: &mut Forwarding,
    ) {
        use forwarding::{Failure, Request, Status};

        let Self::Ssh(worker, _) = self else {
            if let Some(reply) = reply {
                let _view_closed = reply.send(Err(Failure::Disconnected));
            }
            return;
        };
        // Leave space for a stop and a status request while saved rules start.
        if pending.len() >= axssh_config::config::MAX_FORWARDING_HISTORY + 4 {
            if let Some(reply) = reply {
                let _view_closed = reply.send(Err(Failure::Busy));
            }
            return;
        }
        let stopping = matches!(&request, Request::Stop(_));
        let request = match request {
            Request::Start(rule) => SshTool::EnsureForward(rule),
            Request::Stop(rule) => SshTool::StopForwardRule(rule),
            Request::List => SshTool::ForwardStatus,
            Request::Status(rule) => SshTool::ForwardRuleStatus(rule),
        };
        let response = worker.request_tool(request);
        pending.spawn(async move {
            let outcome = match response {
                Ok(response) => match response.await {
                    Ok(Ok(_)) if stopping => Ok(Status::Stopped),
                    Ok(Ok(SshToolResult::Forward(rule))) => Ok(Status::Active(vec![rule])),
                    Ok(Ok(SshToolResult::Forwarding(rules))) => Ok(Status::Active(rules)),
                    Ok(Ok(SshToolResult::ForwardStarting)) => Ok(Status::Starting),
                    Ok(Ok(SshToolResult::ForwardStopped)) => Ok(Status::Stopped),
                    Ok(Err(error))
                        if error
                            .downcast_ref::<std::io::Error>()
                            .is_some_and(|source| {
                                source.kind() == std::io::ErrorKind::AddrInUse
                            }) =>
                    {
                        Err(Failure::AddressInUse)
                    }
                    Err(_) => Err(Failure::Disconnected),
                    _ => Err(Failure::Rejected),
                },
                Err(_) => Err(Failure::Busy),
            };
            (reply, outcome)
        });
    }

    pub(super) fn remote_command(&self, request: Request, pending: &mut Option<RemoteCommand>) {
        let worker = match self {
            Self::Ssh(worker, _) => Ok(worker),
            _ => Err(Failure::Disconnected),
        };
        match request {
            Request::Run { command, reply } => {
                let submitted = worker.and_then(|worker| {
                    if pending.is_some() {
                        return Err(Failure::Busy);
                    }
                    worker
                        .request_tool(SshTool::Execute { command })
                        .map_err(|_| Failure::Busy)
                });
                match submitted {
                    Ok(worker_reply) => {
                        *pending = Some(RemoteCommand {
                            worker_reply,
                            reply,
                        })
                    }
                    Err(error) => {
                        let _dialog_closed = reply.send(Outcome::Failed(error));
                    }
                }
            }
            Request::Cancel { reply } => {
                let result = worker.and_then(|worker| {
                    if pending.is_some() {
                        worker
                            .request_tool(SshTool::CancelCommand)
                            .map_err(|_| Failure::Busy)?;
                    }
                    Ok(())
                });
                let _dialog_closed = reply.send(result);
            }
        }
    }

    pub(super) fn local(shell: String, size: TerminalSize) -> Self {
        let (worker, events) = LocalShellHandle::spawn_with_program(
            shell,
            size.columns(),
            size.rows(),
            axssh_transport::TerminalProgram::AxSsh,
        );
        Self::Local(worker, events)
    }

    pub(super) async fn telnet<T>(
        config: TelnetConfig,
        size: TerminalSize,
        lifetime: &watch::Sender<T>,
    ) -> Result<Self, String> {
        let (worker, mut events) = TelnetSessionHandle::spawn(
            &tokio::runtime::Handle::current(),
            Uuid::new_v4(),
            config,
            size.columns(),
            size.rows(),
        );
        let event = tokio::select! {
            _ = lifetime.closed() => None,
            event = events.recv() => event,
        };
        let backend = Self::Telnet(worker, events);
        let notice = match event {
            Some(TelnetSessionEvent::Connected) => return Ok(backend),
            Some(TelnetSessionEvent::Failed(error)) => error,
            _ => "Telnet disconnected before connecting.".into(),
        };
        backend.shutdown().await;
        Err(notice)
    }

    pub(super) async fn serial<T>(
        mut config: SerialConfig,
        lifetime: &watch::Sender<T>,
    ) -> Result<Self, String> {
        // Discovery only enumerates devices. Closing the pane before it returns
        // drops the result without opening any device.
        config = tokio::select! {
            biased;
            _ = lifetime.closed() => return Err("Serial connection cancelled.".into()),
            result = tokio::task::spawn_blocking(move || {
                let ports = discover_serial_ports()?;
                let port = resolve_serial_port(&config, &ports)?;
                port.apply_identity_to(&mut config);
                Ok::<_, anyhow::Error>(config)
            }) => result
                .map_err(|error| format!("Serial discovery ended: {error}"))?
                .map_err(|error| format!("Cannot find the saved serial device: {error:#}"))?,
        };
        if lifetime.is_closed() {
            return Err("Serial connection cancelled.".into());
        }
        let (worker, mut events) =
            SerialSessionHandle::spawn(&tokio::runtime::Handle::current(), Uuid::new_v4(), config);
        let event = tokio::select! {
            _ = lifetime.closed() => None,
            event = events.recv() => event,
        };
        let backend = Self::Serial(worker, events);
        let notice = match event {
            Some(SerialSessionEvent::Connected { .. }) => return Ok(backend),
            Some(SerialSessionEvent::Failed(error)) => error,
            _ => "Serial device disconnected before opening.".into(),
        };
        backend.shutdown().await;
        Err(notice)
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
                    SshSessionEvent::SystemRelease(release) => {
                        return Some(Event::SystemRelease(release));
                    }
                    SshSessionEvent::ShellExited => {
                        return Some(Event::Finished("Remote shell exited.".into()));
                    }
                    SshSessionEvent::Disconnected => return None,
                    SshSessionEvent::Failed(reason) => return Some(Event::Lost(reason)),
                    SshSessionEvent::X11ForwardingEnabled => {
                        return Some(Event::X11(X11Status::Enabled));
                    }
                    SshSessionEvent::X11ForwardingUnavailable(reason) => {
                        return Some(Event::X11(X11Status::Unavailable(reason.into())));
                    }
                    SshSessionEvent::AgentForwardingUnavailable => {
                        return Some(Event::AgentUnavailable);
                    }
                    event => {
                        if let Some(sample) = Observation::from_event(&event) {
                            return Some(Event::Latency(sample));
                        }
                    }
                },
                Self::Telnet(_, events) => match events.recv().await? {
                    TelnetSessionEvent::Output(chunk) => return Some(Event::Output(chunk)),
                    TelnetSessionEvent::Failed(error) => return Some(Event::Lost(error)),
                    TelnetSessionEvent::Disconnected => return None,
                    TelnetSessionEvent::Connected => {}
                },
                Self::Serial(_, events) => match events.recv().await? {
                    SerialSessionEvent::Output(chunk) => return Some(Event::Output(chunk)),
                    SerialSessionEvent::Failed(error) => return Some(Event::Lost(error)),
                    SerialSessionEvent::Disconnected => return None,
                    SerialSessionEvent::Connected { .. } => {}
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
            Self::Telnet(worker, _) => worker.request_send(bytes),
            Self::Serial(worker, _) => worker.request_send(bytes),
        }
    }

    pub(super) fn paste(&self, bytes: Vec<u8>) -> anyhow::Result<()> {
        match self {
            Self::Local(worker, _) => worker.request_send_paste(bytes),
            Self::Ssh(worker, _) => worker.request_send_paste(bytes),
            Self::Telnet(worker, _) => worker.request_send_paste(bytes),
            Self::Serial(worker, _) => worker.request_send_paste(bytes),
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
            Self::Telnet(worker, _) => worker.request_resize(columns, rows),
            Self::Serial(..) => Ok(()),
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
            Self::Telnet(worker, events) => {
                drop(events);
                worker.shutdown().await
            }
            Self::Serial(worker, events) => {
                drop(events);
                worker.shutdown().await
            }
        };
        if let Err(error) = result {
            tracing::warn!(%error, "egui preview could not finish terminal shutdown");
        }
    }
}
