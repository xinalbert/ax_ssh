use axssh_config::config::{ForwardingPreset, ForwardingPresetMode, ThemePalette};
use axssh_transport::ssh::{ForwardListener, ForwardRule, ForwardTarget};
use eframe::egui;
use tokio::sync::{mpsc, oneshot};

use super::{color, controls, i18n::Localizer, session::Intent};

mod manager;
pub(super) use manager::{Change, Manager};

#[derive(Clone)]
pub(super) enum Request {
    Start(ForwardRule),
    Stop(ForwardRule),
    List,
    Status(ForwardRule),
}

pub(super) type Reply = oneshot::Sender<Result>;
pub(super) type Result = std::result::Result<Status, Failure>;

pub(super) enum Status {
    Starting,
    Active(Vec<ForwardRule>),
    Stopped,
}

#[derive(Clone, Copy)]
pub(super) enum Failure {
    Disconnected,
    Busy,
    AddressInUse,
    Rejected,
}

impl Failure {
    fn message(self) -> &'static str {
        match self {
            Self::Disconnected => "remote-command-disconnected",
            Self::Busy => "remote-command-busy",
            Self::AddressInUse => "forward-address-in-use",
            Self::Rejected => "forward-failed",
        }
    }
}

pub(super) type Connection = mpsc::Sender<Intent>;

#[derive(Default)]
struct Live {
    pending: Option<(Request, oneshot::Receiver<Result>)>,
    completed: Option<Result>,
    error: Option<Failure>,
}

impl Live {
    fn send(&mut self, connection: &Connection, request: Request) {
        let (reply, result) = oneshot::channel();
        match connection.try_send(Intent::Forwarding(request.clone(), reply)) {
            Ok(()) => {
                self.pending = Some((request, result));
                self.error = None;
            }
            Err(mpsc::error::TrySendError::Full(_)) => self.error = Some(Failure::Busy),
            Err(mpsc::error::TrySendError::Closed(_)) => self.error = Some(Failure::Disconnected),
        }
    }

    fn poll(&mut self) -> Option<Request> {
        let (request, receiver) = self.pending.as_mut()?;
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(oneshot::error::TryRecvError::Closed) => Err(Failure::Disconnected),
            Err(oneshot::error::TryRecvError::Empty) => return None,
        };
        let request = request.clone();
        self.pending = None;
        self.error = result.as_ref().err().copied();
        self.completed = Some(result);
        Some(request)
    }

    fn show(&self, ui: &mut egui::Ui, locale: &Localizer) {
        if self.pending.is_some() {
            ui.spinner();
        }
        if let Some(error) = self.error {
            ui.label(locale.text(error.message()));
        } else if self.pending.is_none() {
            match &self.completed {
                Some(Ok(Status::Starting)) => {
                    ui.weak(locale.text("forward-starting"));
                }
                Some(Ok(Status::Stopped)) => {
                    ui.weak(locale.text("forward-inactive"));
                }
                _ => {}
            }
        }
    }
}

#[derive(Default)]
struct Fields {
    mode: ForwardingPresetMode,
    listen: String,
    target: String,
}

impl Fields {
    fn preset(&self) -> anyhow::Result<ForwardingPreset> {
        let listen = self.listen.trim();
        let target = self.target.trim();
        let default_target;
        let target = if self.mode == ForwardingPresetMode::Local
            && target.is_empty()
            && let Ok(port @ 1..) = listen.parse::<u16>()
        {
            default_target = format!("127.0.0.1:{port}");
            default_target.as_str()
        } else {
            target
        };
        ForwardingPreset::new(self.mode, listen, target)
    }

    fn show(&mut self, ui: &mut egui::Ui, locale: &Localizer, focus_listen: bool) {
        let names = [
            (ForwardingPresetMode::Local, "-L"),
            (ForwardingPresetMode::Remote, "-R"),
            (ForwardingPresetMode::Dynamic, "-D SOCKS5"),
        ];
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in names {
                ui.selectable_value(&mut self.mode, mode, label)
                    .on_hover_text(locale.text(match mode {
                        ForwardingPresetMode::Local => "forward-local",
                        ForwardingPresetMode::Remote => "forward-remote",
                        ForwardingPresetMode::Dynamic => "forward-dynamic",
                    }));
            }
        });
        let listen_label = locale.text(match self.mode {
            ForwardingPresetMode::Remote => "forward-remote-listen",
            _ => "forward-local-listen",
        });
        let label = ui.label(listen_label);
        let listen = ui
            .add(
                controls::text_input(&mut self.listen)
                    .char_limit(4096)
                    .desired_width(ui.available_width()),
            )
            .labelled_by(label.id);
        if focus_listen {
            listen.request_focus();
        }
        if self.mode != ForwardingPresetMode::Dynamic {
            ui.label(locale.text(match self.mode {
                ForwardingPresetMode::Remote => "forward-local-target",
                _ => "forward-remote-target",
            }));
            let hint = if self.mode == ForwardingPresetMode::Local {
                self.listen
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port > 0)
                    .map_or_else(|| "host:port".into(), |port| format!("127.0.0.1:{port}"))
            } else {
                "host:port".into()
            };
            ui.add(
                controls::text_input(&mut self.target)
                    .char_limit(4096)
                    .hint_text(hint)
                    .desired_width(ui.available_width()),
            );
        }
    }
}

fn describe(rule: &ForwardRule) -> String {
    let (flag, listen, target) = match rule {
        ForwardRule::Local { listen, target } => ("-L", listen, target),
        ForwardRule::Remote { listen, target } => ("-R", listen, target),
        ForwardRule::Dynamic { port } => return format!("-D · 127.0.0.1:{port}"),
    };
    let listen = match listen {
        ForwardListener::Tcp(port) => format!("127.0.0.1:{port}"),
        ForwardListener::UnixSocket(path) => path.clone(),
    };
    let target = match target {
        ForwardTarget::Tcp { host, port } if host.contains(':') => format!("[{host}]:{port}"),
        ForwardTarget::Tcp { host, port } => format!("{host}:{port}"),
        ForwardTarget::UnixSocket(path) => path.clone(),
    };
    format!("{flag} · {listen} → {target}")
}

#[derive(Default)]
pub(super) struct Dialog {
    loaded: bool,
    form: Fields,
    live: Live,
    active: Vec<ForwardRule>,
    starting: Option<ForwardRule>,
    invalid: bool,
    next_status: f64,
}

impl Dialog {
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        pane: u64,
        endpoint: &str,
        connection: Option<&Connection>,
        palette: &ThemePalette,
    ) -> bool {
        let locale = Localizer::current(ctx);
        let first_frame = !self.loaded;
        if let Some(operation) = self.live.poll() {
            match (&operation, &self.live.completed) {
                (Request::Start(rule) | Request::Status(rule), Some(Ok(Status::Starting))) => {
                    self.starting = Some(rule.clone());
                }
                (Request::Stop(_), Some(Ok(Status::Stopped))) => {
                    self.starting = None;
                    if let Some(connection) = connection {
                        self.live.send(connection, Request::List);
                    }
                }
                (_, Some(Ok(Status::Active(rules)))) => {
                    self.starting = None;
                    if matches!(operation, Request::Start(_) | Request::Status(_)) {
                        for rule in rules {
                            if !self.active.contains(rule) {
                                self.active.push(rule.clone());
                            }
                        }
                    } else {
                        self.active.clone_from(rules);
                    }
                }
                (Request::List, Some(Ok(Status::Stopped | Status::Starting))) => {
                    self.active.clear();
                    self.starting = None;
                }
                _ => self.starting = None,
            }
        }
        if let Some(connection) = connection {
            if !std::mem::replace(&mut self.loaded, true) {
                self.live.send(connection, Request::List);
            } else if self.live.pending.is_none()
                && let Some(rule) = &self.starting
            {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                let time = ctx.input(|input| input.time);
                if time >= self.next_status {
                    self.next_status = time + 0.25;
                    self.live.send(connection, Request::Status(rule.clone()));
                }
            }
        } else {
            self.live.pending = None;
            self.active.clear();
            self.starting = None;
            self.live.error = Some(Failure::Disconnected);
        }
        let busy = self.live.pending.is_some();
        let starting = self.starting.as_ref().or(match &self.live.pending {
            Some((Request::Start(rule), _)) => Some(rule),
            _ => None,
        });
        let can_close = !busy && starting.is_none();
        let modal = controls::dialog(
            ctx,
            egui::Id::unique(("port-forwarding", pane)),
            locale.text("forward-title"),
            color(&palette.overlay),
            |ui| {
                ui.weak(endpoint);
                ui.add_enabled_ui(
                    connection.is_some() && starting.is_none() && (!busy || self.active.is_empty()),
                    |ui| {
                        self.form
                            .show(ui, &locale, first_frame && connection.is_some());
                    },
                );
                if self.invalid {
                    ui.label(locale.text("forward-invalid"));
                }
                self.live.show(ui, &locale);
                ui.separator();
                let mut request = None;
                egui::ScrollArea::vertical()
                    .max_height(120.0)
                    .show(ui, |ui| {
                        for rule in &self.active {
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(
                                        !busy && starting.is_none(),
                                        egui::Button::new(locale.text("forward-stop")),
                                    )
                                    .clicked()
                                {
                                    request = Some(Request::Stop(rule.clone()));
                                }
                                ui.label(describe(rule));
                            });
                        }
                    });
                if let Some(rule) = starting {
                    let stopping = matches!(&self.live.pending, Some((Request::Stop(_), _)));
                    if ui
                        .add_enabled(!stopping, egui::Button::new(locale.text("forward-stop")))
                        .clicked()
                    {
                        request = Some(Request::Stop(rule.clone()));
                    }
                } else if ui
                    .add_enabled(
                        connection.is_some() && !busy,
                        egui::Button::new(locale.text("sftp-refresh")),
                    )
                    .clicked()
                {
                    request = Some(Request::List);
                }
                let action = if busy || starting.is_some() {
                    None
                } else {
                    controls::dialog_actions_with_cancel(
                        ui,
                        &locale.text("forward-start"),
                        connection.is_some(),
                        &locale.text("action-close"),
                    )
                };
                (action, request)
            },
        );
        let closed = modal.inner.0 == Some(controls::DialogAction::Cancel) || modal.should_close();
        if let Some(connection) = connection {
            if let Some(request) = modal.inner.1 {
                self.live.send(connection, request);
            }
            if modal.inner.0 == Some(controls::DialogAction::Confirm) {
                match self
                    .form
                    .preset()
                    .and_then(|preset| crate::forwarding_rules::parse_forwarding_preset(&preset))
                {
                    Ok(rule) => {
                        self.invalid = false;
                        self.live.send(connection, Request::Start(rule));
                    }
                    Err(_) => self.invalid = true,
                }
            }
        }
        can_close && self.live.pending.is_none() && closed
    }
}
