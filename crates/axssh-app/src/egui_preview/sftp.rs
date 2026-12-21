use axssh_config::config::ThemePalette;
use eframe::egui;
use uuid::Uuid;

use super::{color, sidebar::State, ssh_prompt::ConnectionPrompt};
use browser::Pane;
use directory::Side;
use drag::{DropChoice, DroppedUpload};
use widgets::region;
use worker::Intent;

mod browser;
mod directory;
mod drag;
mod preview;
mod split;
mod transfer_panel;
mod transfers;
mod widgets;
mod worker;

pub(super) use worker::{Options, Session};

pub(super) struct SftpView {
    id: u64,
    title: String,
    prompt: ConnectionPrompt,
    session: Option<Session>,
    local: Pane,
    remote: Pane,
    queue_busy: bool,
    conflict_batch: Option<Uuid>,
    apply_to_batch: bool,
    transfer_filter: transfer_panel::Filter,
    split: split::Split,
    dropped_upload: Option<DroppedUpload>,
    drop_notice: Option<String>,
}

impl SftpView {
    pub(super) fn new(id: u64, title: String, prompt: ConnectionPrompt, session: Session) -> Self {
        Self {
            id,
            title,
            prompt,
            session: Some(session),
            local: Pane::default(),
            remote: Pane::default(),
            queue_busy: false,
            conflict_batch: None,
            apply_to_batch: false,
            transfer_filter: transfer_panel::Filter::default(),
            split: split::Split::default(),
            dropped_upload: None,
            drop_notice: None,
        }
    }

    pub(super) fn title(&self) -> &str {
        &self.title
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.prompt.is_waiting_for_decision() || self.dropped_upload.is_some()
    }

    pub(super) fn connection_state(&self) -> State {
        let Some(session) = self.session.as_ref() else {
            return State::Ended;
        };
        match session.frames.borrow().as_ref() {
            None => State::Connecting,
            Some(frame) if frame.error.is_some() => State::Ended,
            Some(_) => State::Connected,
        }
    }

    pub(super) fn blur(&mut self) {
        self.prompt.reset();
        self.dropped_upload = None;
        self.drop_notice = None;
        self.queue_busy = false;
    }

    pub(super) fn disconnect(&mut self) {
        self.session = None;
        self.blur();
    }

    pub(super) fn receive_native_drop(&mut self, files: &[egui::DroppedFileHandle]) {
        if self.dropped_upload.is_some() {
            self.drop_notice =
                Some("Confirm or cancel the pending upload before dropping more items.".into());
            return;
        }
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let frame = session.frames.borrow();
        match frame
            .as_ref()
            .map(|frame| DroppedUpload::capture(files, frame))
        {
            Some(Ok(upload)) => {
                self.dropped_upload = Some(upload);
                self.drop_notice = None;
                self.queue_busy = false;
            }
            Some(Err(error)) => self.drop_notice = Some(error.to_string()),
            None => {
                self.drop_notice = Some("Open a remote directory before dropping files.".into())
            }
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, palette: &ThemePalette) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let frame = session.frames.borrow_and_update().clone();
        let Some(frame) = frame else {
            self.prompt.show(
                ui.painter(),
                ui.available_rect_before_wrap(),
                self.id,
                color(&palette.text),
                color(&palette.overlay),
            );
            return;
        };
        self.prompt.reset();
        let batch_id = frame.batch.as_ref().map(|batch| batch.id);
        if self.conflict_batch != batch_id {
            self.conflict_batch = batch_id;
            self.apply_to_batch = false;
            if batch_id.is_some() {
                self.transfer_filter = transfer_panel::Filter::Active;
            }
        }
        if self
            .dropped_upload
            .as_ref()
            .is_some_and(|upload| !upload.matches(&frame))
        {
            self.dropped_upload = None;
            self.drop_notice = Some("The upload destination changed. Drop the files again.".into());
        }
        let confirming_drop = self.dropped_upload.is_some();
        let transfer_idle = frame.batch.is_none() && !confirming_drop;

        let intent = ui
            .push_id(self.id, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for message in [
                    frame.error.as_deref(),
                    frame.open_message.as_deref(),
                    (self.queue_busy && !confirming_drop)
                        .then_some("SFTP is busy. Try the action again."),
                    self.drop_notice.as_deref().filter(|_| !confirming_drop),
                ]
                .into_iter()
                .flatten()
                {
                    ui.add(egui::Label::new(message).truncate())
                        .on_hover_text(message);
                }
                let (bounds, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
                let panes = self.split.layout(ui, bounds, palette);
                let mut remote_ui = region(ui, panes.remote, "remote-files");
                let remote = self.remote.show(
                    &mut remote_ui,
                    self.id,
                    Side::Remote,
                    &frame,
                    transfer_idle,
                    palette,
                );
                let mut local_ui = region(ui, panes.local, "local-files");
                let local = self.local.show(
                    &mut local_ui,
                    self.id,
                    Side::Local,
                    &frame,
                    transfer_idle,
                    palette,
                );
                let mut transfer_ui = region(ui, panes.transfers, "transfers");
                let transfer = transfer_panel::show(
                    &mut transfer_ui,
                    &frame,
                    &mut self.transfer_filter,
                    &mut self.apply_to_batch,
                    palette,
                );
                let dropped = if transfer_idle {
                    drag::pane_drop(
                        ui,
                        self.id,
                        &frame,
                        remote.drop_rect,
                        local.drop_rect,
                        color(&palette.accent),
                    )
                    .map(Intent::Transfer)
                } else {
                    None
                };
                transfer.or(dropped).or(remote.intent).or(local.intent)
            })
            .inner;

        if let Some(upload) = self.dropped_upload.as_ref() {
            match upload.show(
                ui.ctx(),
                self.id,
                self.prompt.endpoint(),
                self.queue_busy,
                self.drop_notice.as_deref(),
                color(&palette.overlay),
            ) {
                Some(DropChoice::Upload) => {
                    if let Ok(permit) = session.intents.try_reserve() {
                        if let Some(upload) = self.dropped_upload.take() {
                            permit.send(Intent::Transfer(upload.into_request()));
                        }
                        self.queue_busy = false;
                        self.drop_notice = None;
                    } else {
                        self.queue_busy = true;
                    }
                }
                Some(DropChoice::Cancel) => {
                    self.dropped_upload = None;
                    self.queue_busy = false;
                    self.drop_notice = None;
                }
                None => {}
            }
        } else if let Some(intent) = intent {
            self.queue_busy = session.intents.try_send(intent).is_err();
            self.drop_notice = None;
        }
    }
}
