//! User-requested commands and port forwarding owned by a terminal worker.

use anyhow::{Context, Result, anyhow};
use russh::ChannelMsg;
use tokio::sync::{oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Duration, timeout};

use super::SshConnection;
use crate::ssh::forwarding::{self, ForwardListener, ForwardRule, ForwardState, RemoteDispatcher};

const MAX_FORWARD_RULES: usize = 16;
const MAX_COMMAND_BYTES: usize = 8 * 1024;
const MAX_OUTPUT_BYTES: usize = 64 * 1024;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);

pub enum SshTool {
    Execute { command: String },
    CancelCommand,
    StartForward(ForwardRule),
    EnsureForward(ForwardRule),
    StopForward,
    StopForwardRule(ForwardRule),
    ForwardStatus,
    ForwardRuleStatus(ForwardRule),
}

pub enum SshToolResult {
    Command {
        stdout: Vec<u8>,
        stderr: Vec<u8>,
        exit_status: Option<u32>,
        exit_signal: bool,
        truncated: bool,
    },
    CommandCancelled,
    Forward(ForwardRule),
    Forwarding(Vec<ForwardRule>),
    ForwardStarting,
    ForwardStopped,
}

type Reply = oneshot::Sender<Result<SshToolResult>>;

pub(super) struct ToolTasks {
    remote_dispatcher: RemoteDispatcher,
    command: Option<RunningCommand>,
    forwards: Vec<RunningForward>,
    stop_replies: JoinSet<()>,
}

struct RunningCommand {
    cancel: watch::Sender<bool>,
    task: JoinHandle<()>,
}

struct RunningForward {
    requested: ForwardRule,
    state: watch::Receiver<ForwardState>,
    stop: Option<oneshot::Sender<()>>,
    finished: Option<oneshot::Receiver<Result<()>>>,
    task: JoinHandle<()>,
}

impl RunningForward {
    fn is_running(&self) -> bool {
        self.stop.is_some()
            && !self.task.is_finished()
            && !matches!(*self.state.borrow(), ForwardState::Stopped)
    }

    fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _already_closed = stop.send(());
        }
    }

    fn status(&self) -> SshToolResult {
        if !self.is_running() {
            return SshToolResult::ForwardStopped;
        }
        match &*self.state.borrow() {
            ForwardState::Starting => SshToolResult::ForwardStarting,
            ForwardState::Active(rule) => SshToolResult::Forward(rule.clone()),
            ForwardState::Stopped => SshToolResult::ForwardStopped,
        }
    }
}

impl ToolTasks {
    pub(super) fn new(remote_dispatcher: RemoteDispatcher) -> Self {
        Self {
            remote_dispatcher,
            command: None,
            forwards: Vec::new(),
            stop_replies: JoinSet::new(),
        }
    }

    pub(super) async fn submit(&mut self, connection: &SshConnection, tool: SshTool, reply: Reply) {
        self.forwards.retain(|forward| !forward.task.is_finished());
        while self.stop_replies.try_join_next().is_some() {}

        let ensure_forward = matches!(&tool, SshTool::EnsureForward(_));
        let result = match tool {
            SshTool::Execute { command } => {
                if self
                    .command
                    .as_ref()
                    .is_some_and(|job| !job.task.is_finished())
                {
                    Err(anyhow!("a remote command is already running"))
                } else if command.trim().is_empty()
                    || command.len() > MAX_COMMAND_BYTES
                    || command.contains('\0')
                {
                    Err(anyhow!(
                        "enter a remote command of at most {MAX_COMMAND_BYTES} bytes"
                    ))
                } else {
                    let (cancel, cancelled) = watch::channel(false);
                    let connection = connection.clone();
                    let task = tokio::spawn(async move {
                        respond(reply, execute(&connection, &command, cancelled).await);
                    });
                    self.command = Some(RunningCommand { cancel, task });
                    return;
                }
            }
            SshTool::CancelCommand => {
                self.cancel_command().await;
                Ok(SshToolResult::CommandCancelled)
            }
            SshTool::StartForward(rule) | SshTool::EnsureForward(rule) => {
                if let Err(error) = rule.validate() {
                    Err(error)
                } else if ensure_forward
                    && let Some(forward) = self
                        .forwards
                        .iter()
                        .find(|forward| forward.requested == rule && forward.is_running())
                {
                    Ok(forward.status())
                } else if self.forwards.iter().any(|forward| {
                    (forward.stop.is_none() && forward.requested == rule)
                        || forward_rule_conflicts(&rule, forward)
                }) {
                    Err(anyhow!("stop the existing forward before starting another"))
                } else if self.forwards.len() >= MAX_FORWARD_RULES {
                    Err(anyhow!(
                        "this connection already has {MAX_FORWARD_RULES} forwarding rules"
                    ))
                } else {
                    let (stop, stopped) = oneshot::channel();
                    let (state, status) = watch::channel(ForwardState::Starting);
                    let (finished, finish) = oneshot::channel();
                    let connection = connection.clone();
                    let dispatcher = self.remote_dispatcher.clone();
                    let requested = rule.clone();
                    let task = tokio::spawn(async move {
                        let result = forwarding::run(
                            connection,
                            dispatcher,
                            rule,
                            state,
                            stopped,
                            move |outcome| respond(reply, outcome.map(SshToolResult::Forward)),
                        )
                        .await;
                        if let Err(Err(error)) = finished.send(result) {
                            tracing::warn!(%error, "SSH forwarding task ended with an error");
                        }
                    });
                    self.forwards.push(RunningForward {
                        requested,
                        state: status,
                        stop: Some(stop),
                        finished: Some(finish),
                        task,
                    });
                    return;
                }
            }
            SshTool::StopForward => self
                .stop_forward()
                .await
                .map(|()| SshToolResult::ForwardStopped),
            SshTool::StopForwardRule(rule) => match self.stop_forward_rule(&rule) {
                Ok(finished) => {
                    let status = self.status(None);
                    self.stop_replies.spawn(async move {
                        let result = finished
                            .await
                            .context("SSH forwarding task ended before reporting its result")
                            .and_then(|result| result)
                            .map(|()| status);
                        respond(reply, result);
                    });
                    return;
                }
                Err(error) => Err(error),
            },
            SshTool::ForwardStatus => Ok(self.status(None)),
            SshTool::ForwardRuleStatus(rule) => Ok(self.status(Some(&rule))),
        };
        respond(reply, result);
    }

    async fn stop_forward(&mut self) -> Result<()> {
        for forward in &mut self.forwards {
            forward.stop();
        }
        let mut failure = None;
        while let Some(forward) = self.forwards.pop() {
            let result = match forward.finished {
                Some(result) => result
                    .await
                    .context("SSH forwarding task ended early")
                    .and_then(|result| result),
                None => Ok(()),
            };
            if let Err(error) = result {
                failure = Some(error);
            }
            if let Err(error) = forward.task.await {
                failure = Some(error.into());
            }
        }
        while self.stop_replies.join_next().await.is_some() {}
        failure.map_or(Ok(()), Err)
    }

    fn stop_forward_rule(
        &mut self,
        requested: &ForwardRule,
    ) -> Result<oneshot::Receiver<Result<()>>> {
        let index = self.forwards.iter().position(|forward| {
            forward.is_running() && &forward.requested == requested
        }).or_else(|| {
            self.forwards.iter().position(|forward| {
                forward.is_running() && matches!(forward.status(), SshToolResult::Forward(rule) if &rule == requested)
            })
        }).context("forwarding rule is not active")?;
        let forward = &mut self.forwards[index];
        let finished = forward
            .finished
            .take()
            .context("forwarding is already stopping")?;
        forward.stop();
        Ok(finished)
    }

    fn status(&self, requested: Option<&ForwardRule>) -> SshToolResult {
        let mut matching = self
            .forwards
            .iter()
            .filter(|forward| requested.is_none_or(|rule| &forward.requested == rule));
        let active = matching
            .clone()
            .filter_map(|forward| match forward.status() {
                SshToolResult::Forward(rule) => Some(rule),
                SshToolResult::ForwardStarting
                | SshToolResult::ForwardStopped
                | SshToolResult::Forwarding(_)
                | SshToolResult::Command { .. }
                | SshToolResult::CommandCancelled => None,
            })
            .collect::<Vec<_>>();
        match active.len() {
            0 if matching
                .any(|forward| matches!(forward.status(), SshToolResult::ForwardStarting)) =>
            {
                SshToolResult::ForwardStarting
            }
            0 => SshToolResult::ForwardStopped,
            1 => active
                .into_iter()
                .next()
                .map_or(SshToolResult::ForwardStopped, SshToolResult::Forward),
            _ => SshToolResult::Forwarding(active),
        }
    }

    pub(super) async fn shutdown(&mut self) {
        if let Err(error) = self.stop_forward().await {
            tracing::warn!(target: "ax_ssh::ssh::worker::tools", %error, "cannot stop SSH forwarding");
        }
        self.cancel_command().await;
    }

    async fn cancel_command(&mut self) {
        if let Some(job) = self.command.take() {
            job.cancel.send_replace(true);
            if let Err(error) = job.task.await {
                tracing::warn!(target: "ax_ssh::ssh::worker::tools", %error, "SSH command task did not exit cleanly");
            }
        }
    }
}

impl Drop for ToolTasks {
    fn drop(&mut self) {
        for forward in &self.forwards {
            forward.task.abort();
        }
        if let Some(job) = &self.command {
            job.task.abort();
        }
    }
}

fn forward_rule_conflicts(requested: &ForwardRule, active: &RunningForward) -> bool {
    let state = active.state.borrow();
    let ForwardState::Active(active) = &*state else {
        return false;
    };
    match (requested, active) {
        (ForwardRule::Dynamic { port: requested }, ForwardRule::Dynamic { port: active }) => {
            *requested != 0 && requested == active
        }
        (
            ForwardRule::Local {
                listen: ForwardListener::Tcp(requested),
                target: requested_target,
            },
            ForwardRule::Local {
                listen: ForwardListener::Tcp(active),
                target: active_target,
            },
        )
        | (
            ForwardRule::Remote {
                listen: ForwardListener::Tcp(requested),
                target: requested_target,
            },
            ForwardRule::Remote {
                listen: ForwardListener::Tcp(active),
                target: active_target,
            },
        ) => *requested != 0 && requested == active && requested_target == active_target,
        (
            ForwardRule::Local { listen, target },
            ForwardRule::Local {
                listen: active_listen,
                target: active_target,
            },
        )
        | (
            ForwardRule::Remote { listen, target },
            ForwardRule::Remote {
                listen: active_listen,
                target: active_target,
            },
        ) => listen == active_listen && target == active_target,
        _ => false,
    }
}

fn respond(reply: Reply, result: Result<SshToolResult>) {
    if reply.send(result).is_err() {
        tracing::debug!(target: "ax_ssh::ssh::worker::tools", "SSH tool requester closed");
    }
}

async fn execute(
    connection: &SshConnection,
    command: &str,
    mut cancel: watch::Receiver<bool>,
) -> Result<SshToolResult> {
    let mut channel = tokio::select! {
        channel = connection.open_auxiliary_channel() => channel?,
        _ = cancel.wait_for(|cancel| *cancel) => return Ok(SshToolResult::CommandCancelled),
    };
    let result = tokio::select! {
        result = timeout(COMMAND_TIMEOUT, async {
            channel.exec(true, command.as_bytes()).await?;
            match channel.wait().await {
                Some(ChannelMsg::Success) => channel.eof().await?,
                Some(ChannelMsg::Failure) => anyhow::bail!("the server rejected the command"),
                _ => anyhow::bail!("the server closed the channel before confirming the command"),
            }
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let mut exit_status = None;
            let mut exit_signal = false;
            let mut truncated = false;
            while let Some(message) = channel.wait().await {
                let remaining = MAX_OUTPUT_BYTES - stdout.len() - stderr.len();
                let (destination, data) = match message {
                    ChannelMsg::Data { data } => (&mut stdout, data),
                    ChannelMsg::ExtendedData { ext: 1, data } => (&mut stderr, data),
                    ChannelMsg::ExitStatus { exit_status: status } => {
                        exit_status = Some(status);
                        continue;
                    }
                    ChannelMsg::ExitSignal { .. } => {
                        exit_signal = true;
                        continue;
                    }
                    ChannelMsg::Close => break,
                    _ => continue,
                };
                truncated |= data.len() > remaining;
                destination.extend_from_slice(&data[..data.len().min(remaining)]);
            }
            Ok(SshToolResult::Command { stdout, stderr, exit_status, exit_signal, truncated })
        }) => result.context("remote command timed out").and_then(|result| result),
        _ = cancel.wait_for(|cancel| *cancel) => Ok(SshToolResult::CommandCancelled),
    };
    if !matches!(
        timeout(Duration::from_secs(2), channel.close()).await,
        Ok(Ok(()))
    ) {
        tracing::debug!(target: "ax_ssh::ssh::worker::tools", "remote command channel could not be closed");
    }
    result
}
