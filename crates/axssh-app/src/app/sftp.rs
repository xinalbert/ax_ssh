use axssh_config::config::ThemePalette;
use eframe::egui;
use uuid::Uuid;

use crate::connection_latency::ConnectionLatencySnapshot;

use super::session::reconnect::{Action, Offer};
use super::{color, sidebar::State, ssh_prompt::ConnectionPrompt};
use browser::Pane;
use directory::Side;
use drag::{DropChoice, DropNotice, DroppedUpload};
use widgets::region;
use worker::Intent;

mod browser;
mod conflict;
mod directory;
mod drag;
mod edit;
mod icons;
mod location;
mod new_folder;
mod preview;
mod split;
mod transfer_panel;
mod transfers;
mod widgets;
mod worker;

pub(super) use worker::{Options, Session};

pub(super) fn valid_link_path(path: &str) -> bool {
    path.starts_with('/') && directory::validate_path(path).is_ok()
}

#[derive(Clone, Default)]
pub(super) struct WorkspacePaths {
    pub(super) local: String,
    pub(super) remote: String,
}

pub(super) struct SftpView {
    id: u64,
    checkpoint_id: Uuid,
    title: String,
    prompt: ConnectionPrompt,
    pub(super) endpoint: super::session::ssh::Endpoint,
    session: Option<Session>,
    initial_paths: WorkspacePaths,
    local: Pane,
    remote: Pane,
    icons: icons::Icons,
    repaint: super::detached::Repaint,
    queue_busy: bool,
    transfer_batch: Option<Uuid>,
    conflict: conflict::Prompt,
    new_folder: Option<new_folder::Prompt>,
    transfer_filter: transfer_panel::Filter,
    split: split::Split,
    dropped_upload: Option<DroppedUpload>,
    drop_notice: Option<DropNotice>,
}

impl SftpView {
    pub(super) fn new(
        id: u64,
        title: String,
        prompt: ConnectionPrompt,
        endpoint: super::session::ssh::Endpoint,
        session: Session,
        initial_paths: WorkspacePaths,
        repaint: super::detached::Repaint,
    ) -> Self {
        Self {
            id,
            checkpoint_id: session.checkpoint_id,
            title,
            prompt,
            endpoint,
            session: Some(session),
            initial_paths,
            local: Pane::default(),
            remote: Pane::default(),
            icons: icons::Icons::default(),
            repaint,
            queue_busy: false,
            transfer_batch: None,
            conflict: conflict::Prompt::default(),
            new_folder: None,
            transfer_filter: transfer_panel::Filter::default(),
            split: split::Split::default(),
            dropped_upload: None,
            drop_notice: None,
        }
    }

    pub(super) fn checkpoint_id(&self) -> Uuid {
        self.checkpoint_id
    }

    pub(super) fn preserve_transfers(&self) {
        if let Some(session) = &self.session {
            session.preserve_transfers();
        }
    }

    pub(super) fn title(&self) -> &str {
        &self.title
    }

    pub(super) fn locate(&mut self, path: crate::terminal_targets::FileTarget) {
        if let Some(session) = &self.session {
            self.queue_busy = session.intents.try_send(Intent::Locate(path)).is_err();
        }
    }

    pub(super) fn workspace_paths(&self) -> WorkspacePaths {
        let Some(session) = &self.session else {
            return self.initial_paths.clone();
        };
        let frame = session.frames.borrow();
        let Some(frame) = frame.as_ref() else {
            return self.initial_paths.clone();
        };
        let path = |current: &String, initial: &String| {
            if current.is_empty() {
                initial.clone()
            } else {
                current.clone()
            }
        };
        WorkspacePaths {
            local: path(&frame.local.listing.path, &self.initial_paths.local),
            remote: path(&frame.remote.listing.path, &self.initial_paths.remote),
        }
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.prompt.is_waiting_for_decision()
            || self.dropped_upload.is_some()
            || self.new_folder.is_some()
            || self.session.as_ref().is_some_and(|session| {
                session
                    .frames
                    .borrow()
                    .as_ref()
                    .is_some_and(|frame| self.conflict.pending(frame).is_some())
            })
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

    pub(super) fn latency(&self) -> Option<ConnectionLatencySnapshot> {
        self.session.as_ref()?.latency.snapshot()
    }

    pub(super) fn blur(&mut self) {
        if let Some(session) = &self.session {
            session.latency.set_foreground(false);
        }
        self.prompt.reset();
        self.dropped_upload = None;
        self.drop_notice = None;
        self.queue_busy = false;
    }

    pub(super) fn disconnect(&mut self) {
        self.session = None;
        self.new_folder = None;
        self.icons = icons::Icons::default();
        self.blur();
    }

    pub(super) fn receive_native_drop(&mut self, files: &[egui::DroppedFileHandle]) {
        if self.new_folder.is_some() {
            return;
        }
        if self.dropped_upload.is_some() {
            self.drop_notice = Some(DropNotice::PendingUpload);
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
            Some(Err(notice)) => self.drop_notice = Some(notice),
            None => self.drop_notice = Some(DropNotice::NoDirectory),
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, palette: &ThemePalette) {
        let locale = super::i18n::Localizer::current(ui.ctx());
        let busy = locale.text("sftp-busy");
        let Some(session) = self.session.as_mut() else {
            return;
        };
        session
            .latency
            .set_foreground(ui.input(|input| input.focused));
        let frame = session.frames.borrow_and_update().clone();
        let Some(frame) = frame else {
            self.new_folder = None;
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
        let bounds = ui.available_rect_before_wrap();
        let batch_id = frame.batch.as_ref().map(|batch| batch.id);
        if self.transfer_batch != batch_id {
            self.transfer_batch = batch_id;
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
            self.drop_notice = Some(DropNotice::DestinationChanged);
        }
        if self
            .new_folder
            .as_ref()
            .is_some_and(|prompt| !prompt.matches(&frame))
        {
            self.new_folder = None;
            self.queue_busy = false;
        }
        let confirming_drop = self.dropped_upload.is_some();
        let conflict = self.conflict.pending(&frame);
        let drop_notice = self.drop_notice.map(|notice| notice.text(&locale));
        let transfer_idle = frame.batch.is_none() && !confirming_drop;

        let intent = ui
            .push_id(self.id, |ui| {
                if frame.error.is_some() || conflict.is_some() || self.new_folder.is_some() {
                    ui.disable();
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                for message in [
                    frame.open_message.as_deref(),
                    frame
                        .location_missing
                        .then(|| locale.text("sftp-link-entry-unavailable"))
                        .as_deref(),
                    (self.queue_busy && !confirming_drop && conflict.is_none())
                        .then_some(busy.as_ref()),
                    drop_notice.as_deref().filter(|_| !confirming_drop),
                ]
                .into_iter()
                .flatten()
                {
                    ui.add(egui::Label::new(message).truncate())
                        .on_hover_text(message);
                }
                let recover = (!frame.recoveries.is_empty() && frame.error.is_none())
                    .then(|| {
                        ui.add_enabled_ui(transfer_idle, |ui| {
                            ui.menu_button(locale.text("sftp-recover-transfer"), |ui| {
                                ui.set_max_width(420.0);
                                egui::ScrollArea::vertical()
                                    .max_height(260.0)
                                    .show(ui, |ui| {
                                        for record in frame.recoveries.iter() {
                                            let name = if record.upload {
                                                record.remote_path.as_str().into()
                                            } else {
                                                record.local_path.display().to_string()
                                            };
                                            let label = format!(
                                                "{name} ({} / {})",
                                                widgets::bytes(record.offset),
                                                widgets::bytes(record.total_bytes)
                                            );
                                            let button = ui.add_enabled(
                                                !record.publication_uncertain,
                                                egui::Button::new(label).truncate(),
                                            );
                                            if record.publication_uncertain {
                                                button.on_disabled_hover_text(
                                                    locale.text("sftp-recover-uncertain"),
                                                );
                                            } else if button.clicked() {
                                                ui.close();
                                                return Some(Intent::Recover(record.transfer_id));
                                            }
                                        }
                                        None
                                    })
                                    .inner
                            })
                            .inner
                            .flatten()
                        })
                        .inner
                    })
                    .flatten();
                let edit_intent = frame.edit.as_ref().and_then(|edit| {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !edit.busy,
                                egui::Button::new(locale.text("sftp-upload-edit")),
                            )
                            .clicked()
                        {
                            return Some(Intent::UploadEdit);
                        }
                        if ui
                            .add_enabled(
                                !edit.busy,
                                egui::Button::new(locale.text("sftp-close-edit")),
                            )
                            .clicked()
                        {
                            return Some(Intent::CloseEdit);
                        }
                        ui.add(egui::Label::new(&edit.name).truncate())
                            .on_hover_text(edit.local.display().to_string());
                        None
                    })
                    .inner
                });
                let (bounds, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
                let panes = self.split.layout(ui, bounds, palette);
                let mut remote_ui = region(ui, panes.remote, "remote-files");
                let remote = self.remote.show(
                    &mut remote_ui,
                    (self.id, Side::Remote),
                    &frame,
                    transfer_idle,
                    palette,
                    &mut self.icons,
                );
                let mut local_ui = region(ui, panes.local, "local-files");
                let local = self.local.show(
                    &mut local_ui,
                    (self.id, Side::Local),
                    &frame,
                    transfer_idle,
                    palette,
                    &mut self.icons,
                );
                let mut transfer_ui = region(ui, panes.transfers, "transfers");
                let transfer = transfer_panel::show(
                    &mut transfer_ui,
                    &frame,
                    &mut self.transfer_filter,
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
                recover
                    .or(edit_intent)
                    .or(transfer)
                    .or(dropped)
                    .or(remote.intent)
                    .or(local.intent)
            })
            .inner;
        let intent = if let Some(reason) = &frame.error {
            let offer = if session.intents.is_closed() {
                Offer::Unavailable
            } else {
                Offer::Retry
            };
            (super::recovery_prompt::show(ui, self.id, bounds, reason, offer, palette)
                == Some(Action::Retry))
            .then_some(Intent::Reconnect)
        } else {
            intent
        };
        self.icons.prewarm_visible(
            &session.runtime,
            &self.repaint,
            [frame.local.revision, frame.remote.revision],
        );

        if let Some((batch, row)) = conflict {
            if let Some(intent) = self.conflict.show(
                ui.ctx(),
                self.id,
                (batch, row),
                if self.queue_busy {
                    Some(busy.as_ref())
                } else {
                    frame.transfer_message.as_deref()
                },
                color(&palette.overlay),
            ) {
                self.queue_busy = session.intents.try_send(intent).is_err();
            }
        } else if let Some(upload) = self.dropped_upload.as_ref() {
            match upload.show(
                ui.ctx(),
                self.id,
                self.prompt.endpoint(),
                self.queue_busy,
                drop_notice.as_deref(),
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
        } else if let Some(prompt) = &mut self.new_folder {
            match prompt.show(ui.ctx(), self.id, self.queue_busy, color(&palette.overlay)) {
                Some(super::controls::DialogAction::Confirm) => {
                    if let Ok(permit) = session.intents.try_reserve() {
                        if let Some(prompt) = self.new_folder.take() {
                            permit.send(prompt.into_intent());
                        }
                        self.queue_busy = false;
                    } else {
                        self.queue_busy = true;
                    }
                }
                Some(super::controls::DialogAction::Cancel) => {
                    self.new_folder = None;
                    self.queue_busy = false;
                }
                None => {}
            }
        } else if matches!(intent, Some(Intent::NewFolder)) {
            self.new_folder = new_folder::Prompt::capture(&frame);
            self.queue_busy = false;
            ui.ctx().request_repaint();
        } else if let Some(intent) = intent {
            self.queue_busy = session.intents.try_send(intent).is_err();
            self.drop_notice = None;
        }
    }
}
