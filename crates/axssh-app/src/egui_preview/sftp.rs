use std::collections::HashSet;

use axssh_config::config::ThemePalette;
use axssh_transport::sftp::{SftpConflictChoice, SftpTransferAction};
use eframe::egui;
use uuid::Uuid;

use super::{color, controls::primary_button, sidebar::State, ssh_prompt::ConnectionPrompt};
use directory::{Directory, Entry, MAX_PATH, Navigate, Side, parent};
use drag::{DropChoice, DroppedUpload, PaneDrag};
use transfers::{Destination, Request};
use worker::{Frame, Intent};

mod directory;
mod drag;
mod preview;
mod transfers;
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
                egui::Frame::new()
                    .inner_margin(8)
                    .show(ui, |ui| {
                        if let Some(error) = &frame.error {
                            ui.label(error);
                        }
                        if let Some(message) = &frame.open_message {
                            ui.add(egui::Label::new(message).truncate())
                                .on_hover_text(message);
                        }
                        if self.queue_busy && !confirming_drop {
                            ui.label("SFTP is busy. Try the action again.");
                        }
                        if !confirming_drop && let Some(notice) = &self.drop_notice {
                            ui.label(notice);
                        }
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                            let transfer = ui
                                .with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                    transfer_controls(ui, &frame, &mut self.apply_to_batch)
                                })
                                .inner;
                            let navigation = ui
                                .with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                    ui.columns(2, |columns| {
                                        let remote = self.remote.show(
                                            &mut columns[0],
                                            self.id,
                                            Side::Remote,
                                            &frame.remote,
                                            &frame.local,
                                            transfer_idle,
                                        );
                                        let local = self.local.show(
                                            &mut columns[1],
                                            self.id,
                                            Side::Local,
                                            &frame.local,
                                            &frame.remote,
                                            transfer_idle,
                                        );
                                        (remote, local)
                                    })
                                })
                                .inner;
                            let (remote, local) = navigation;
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
                        .inner
                    })
                    .inner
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

#[derive(Default)]
struct Pane {
    displayed_path: String,
    revision: u64,
    input: String,
    selected: HashSet<String>,
    anchor: Option<String>,
}

struct PaneOutput {
    intent: Option<Intent>,
    drop_rect: egui::Rect,
}

impl Pane {
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        tab: u64,
        side: Side,
        directory: &Directory,
        target: &Directory,
        transfer_idle: bool,
    ) -> PaneOutput {
        let listing = &directory.listing;
        if self.displayed_path != listing.path {
            self.displayed_path.clone_from(&listing.path);
            self.selected.clear();
            self.anchor = None;
        }
        if directory.revision != self.revision {
            self.input.clone_from(&listing.path);
            self.revision = directory.revision;
            if !self.selected.is_empty() {
                let displayed: HashSet<_> = listing
                    .entries
                    .iter()
                    .filter(|entry| entry.transferable())
                    .map(|entry| entry.path.as_str())
                    .collect();
                self.selected
                    .retain(|path| displayed.contains(path.as_str()));
            }
        }
        let ready = directory.available && directory.pending.is_none();
        let can_drag = transfer_idle && directory.transfer_ready() && target.transfer_ready();
        let mut intent = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong(match side {
                Side::Local => "Local files",
                Side::Remote => "Remote files",
            });
            let (label, tooltip) = match side {
                Side::Local => (
                    "← Upload",
                    "Upload selected files and folders to the displayed remote directory",
                ),
                Side::Remote => (
                    "Download →",
                    "Download selected files and folders to the displayed local directory",
                ),
            };
            let can_transfer = can_drag && !self.selected.is_empty();
            if primary_button(ui, can_transfer, label)
                .on_hover_text(tooltip)
                .clicked()
                && let Some(destination) = Destination::capture(target)
            {
                intent = Some(Intent::Transfer(Request::Selection {
                    from: side,
                    source_revision: directory.revision,
                    sources: self.selected.iter().cloned().collect(),
                    destination,
                }));
            }
            if !self.selected.is_empty() {
                ui.weak(format!("{} selected", self.selected.len()));
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (label, enabled, action) in [
                ("Back", directory.can_go_back(), Navigate::Back),
                ("Forward", directory.can_go_forward(), Navigate::Forward),
                ("Up", parent(side, &listing.path).is_some(), Navigate::Up),
                ("Refresh", !listing.path.is_empty(), Navigate::Refresh),
            ] {
                if ui
                    .add_enabled(ready && enabled, egui::Button::new(label))
                    .clicked()
                {
                    intent = Some(Intent::Navigate(side, action));
                }
            }
            if ui
                .add_enabled(
                    ready && !listing.entries.is_empty(),
                    egui::Button::new("Select all"),
                )
                .on_hover_text("Select files and folders in the loaded list")
                .clicked()
            {
                self.selected = listing
                    .entries
                    .iter()
                    .filter(|entry| entry.transferable())
                    .map(|entry| entry.path.clone())
                    .collect();
                self.anchor = None;
            }
            if ui
                .add_enabled(
                    !self.selected.is_empty(),
                    egui::Button::new("Clear selection"),
                )
                .clicked()
            {
                self.selected.clear();
                self.anchor = None;
            }
        });
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 40.0).max(30.0);
            let address = ui.add_enabled(
                ready,
                egui::TextEdit::singleline(&mut self.input)
                    .hint_text("Directory path")
                    .char_limit(MAX_PATH)
                    .desired_width(width),
            );
            let enter =
                address.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if (ui.add_enabled(ready, egui::Button::new("Go")).clicked() || (ready && enter))
                && !self.input.is_empty()
            {
                intent = Some(Intent::Navigate(side, Navigate::Open(self.input.clone())));
            }
        });
        if !listing.path.is_empty() && self.input != listing.path {
            ui.add(egui::Label::new(&listing.path).truncate())
                .on_hover_text("Displayed directory");
        }
        if directory.pending.is_some() {
            ui.spinner();
        }
        if let Some(error) = &directory.error {
            ui.label(error);
        }
        if listing.truncated {
            ui.weak("Directory listing limit reached.");
        }
        if listing.has_more
            && ui
                .add_enabled(ready, egui::Button::new("Load more"))
                .clicked()
        {
            intent = Some(Intent::Navigate(side, Navigate::More));
        }
        if listing.entries.is_empty() && !listing.path.is_empty() && ready {
            ui.weak("No entries");
        }

        ui.separator();
        let row_height = ui.spacing().interact_size.y;
        let scroll = egui::ScrollArea::vertical()
            .id_salt(match side {
                Side::Local => "local-list",
                Side::Remote => "remote-list",
            })
            .auto_shrink([false, false])
            .show_rows(ui, row_height, listing.entries.len(), |ui, rows| {
                for index in rows {
                    let entry = &listing.entries[index];
                    ui.push_id(&entry.path, |ui| {
                        ui.horizontal(|ui| {
                            let width = ui.available_width();
                            let show_size = width >= 170.0;
                            let show_date = width >= 350.0;
                            let name_width = width
                                - if show_size { 90.0 } else { 0.0 }
                                - if show_date { 147.0 } else { 0.0 };
                            let label = if entry.directory {
                                format!("{}/", entry.name)
                            } else {
                                entry.name.clone()
                            };
                            let sense = if can_drag && entry.transferable() {
                                egui::Sense::click_and_drag()
                            } else {
                                egui::Sense::click()
                            };
                            let response = ui
                                .add_enabled(
                                    ready,
                                    egui::Button::selectable(
                                        self.selected.contains(&entry.path),
                                        label,
                                    )
                                    .sense(sense)
                                    .truncate()
                                    .min_size(egui::vec2(name_width, row_height)),
                                )
                                .on_hover_text(&entry.name);
                            if can_drag
                                && entry.transferable()
                                && response.drag_started_by(egui::PointerButton::Primary)
                                && let Some(destination) = Destination::capture(target)
                            {
                                let paths = if self.selected.contains(&entry.path) {
                                    self.selected.iter().cloned().collect()
                                } else {
                                    vec![entry.path.clone()]
                                };
                                egui::DragAndDrop::set_payload(
                                    ui.ctx(),
                                    PaneDrag {
                                        tab,
                                        from: side,
                                        source_revision: directory.revision,
                                        paths,
                                        destination,
                                    },
                                );
                            }
                            if response.clicked() && entry.transferable() {
                                let modifiers = ui.input(|input| input.modifiers);
                                self.pick(
                                    &listing.entries,
                                    index,
                                    modifiers.command,
                                    modifiers.shift,
                                );
                            }
                            if ready
                                && (response.double_clicked()
                                    || (response.has_focus()
                                        && ui.input(|input| input.key_pressed(egui::Key::Enter))))
                            {
                                if entry.directory {
                                    intent = Some(Intent::Navigate(
                                        side,
                                        Navigate::Open(entry.path.clone()),
                                    ));
                                } else if entry.regular_file {
                                    intent = Some(Intent::Open(side, entry.path.clone()));
                                }
                            }
                            if show_size && !entry.directory {
                                ui.add_sized(
                                    [84.0, row_height],
                                    egui::Label::new(bytes(entry.size)).truncate(),
                                );
                            } else if show_date {
                                ui.add_space(84.0);
                            }
                            if show_date {
                                ui.add(egui::Label::new(&entry.modified).truncate())
                                    .on_hover_text("Modified (UTC)");
                            }
                        });
                    });
                }
            });
        PaneOutput {
            intent,
            drop_rect: scroll.inner_rect.intersect(ui.clip_rect()),
        }
    }

    fn pick(&mut self, entries: &[Entry], index: usize, toggle: bool, range: bool) {
        let path = &entries[index].path;
        if range
            && let Some(anchor) = self.anchor.as_ref()
            && let Some(start) = entries.iter().position(|entry| &entry.path == anchor)
        {
            if !toggle {
                self.selected.clear();
            }
            self.selected.extend(
                entries[start.min(index)..=start.max(index)]
                    .iter()
                    .filter(|entry| entry.transferable())
                    .map(|entry| entry.path.clone()),
            );
        } else {
            if toggle {
                if !self.selected.remove(path) {
                    self.selected.insert(path.clone());
                }
            } else {
                self.selected.clear();
                self.selected.insert(path.clone());
            }
            self.anchor = Some(path.clone());
        }
    }
}

fn transfer_controls(
    ui: &mut egui::Ui,
    frame: &Frame,
    apply_to_batch: &mut bool,
) -> Option<Intent> {
    if let Some(message) = &frame.transfer_message {
        ui.add(egui::Label::new(message).truncate())
            .on_hover_text(message);
    }
    let batch = frame.batch.as_ref()?;
    let mut intent = ui
        .horizontal_wrapped(|ui| {
            ui.strong(match batch.from {
                Side::Local => "Uploads",
                Side::Remote => "Downloads",
            });
            if batch.cancelling {
                ui.label("Cancelling…");
            } else if batch.paused {
                ui.label("Paused");
            } else if batch.discovering {
                ui.label("Scanning local files…");
            }
            ui.weak(format!(
                "{} completed · {} skipped · {} failed",
                batch.completed, batch.skipped, batch.failed
            ));
            if batch.waiting > 0 {
                ui.weak(format!("{} waiting", batch.waiting));
            }
            if !batch.cancelling {
                let (label, action) = if batch.paused {
                    ("Resume", SftpTransferAction::Resume)
                } else {
                    ("Pause", SftpTransferAction::Pause)
                };
                if ui.button(label).clicked() {
                    return Some(Intent::Control(batch.id, action));
                }
                if ui.button("Cancel batch").clicked() {
                    return Some(Intent::Control(batch.id, SftpTransferAction::Cancel));
                }
            }
            None
        })
        .inner;
    if !batch.cancelling
        && let Some(row) = batch.rows.iter().find(|row| row.conflict)
    {
        let decision = ui
            .push_id(row.id, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Existing destination");
                    ui.add(egui::Label::new(&row.target).truncate())
                        .on_hover_text(&row.target);
                });
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(apply_to_batch, "Apply to this batch");
                    for (label, choice) in [
                        ("Skip", SftpConflictChoice::Skip),
                        ("Keep both", SftpConflictChoice::KeepBoth),
                        ("Overwrite", SftpConflictChoice::Overwrite),
                    ] {
                        if ui.button(label).clicked() {
                            return Some(Intent::Resolve {
                                id: row.id,
                                choice,
                                apply_to_batch: *apply_to_batch,
                            });
                        }
                    }
                    None
                })
                .inner
            })
            .inner;
        intent = intent.or(decision);
    }
    if !batch.rows.is_empty() {
        let row_height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical()
            .id_salt(("sftp-transfers", batch.id))
            .max_height((ui.available_height() * 0.27).clamp(row_height, 126.0))
            .show_rows(ui, row_height, batch.rows.len(), |ui, rows| {
                for row in &batch.rows[rows] {
                    ui.horizontal(|ui| {
                        let status = if row.conflict {
                            "Name conflict".to_owned()
                        } else if row.directory {
                            "Downloading folder".into()
                        } else if !row.started {
                            "Queued".into()
                        } else {
                            format!("{} / {}", bytes(row.progress), bytes(row.total))
                        };
                        let width = (ui.available_width() - 160.0).max(50.0);
                        ui.add_sized([width, row_height], egui::Label::new(&row.name).truncate())
                            .on_hover_text(&row.name);
                        ui.add(egui::Label::new(status).truncate());
                    });
                }
            });
    }
    ui.separator();
    intent
}

fn bytes(value: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    match value {
        0..1024 => format!("{value} B"),
        1024..MIB => format!("{:.1} KiB", value as f64 / 1024.0),
        _ => format!("{:.1} MiB", value as f64 / MIB as f64),
    }
}
