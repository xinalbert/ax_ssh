//! File drag sources, pane hit testing, and confirmation of native drops.

use std::collections::HashSet;
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use eframe::egui::{self, Color32, PointerButton, Rect};

use super::directory::{MAX_ENTRIES, Side};
use super::transfers::{Destination, Request};
use super::worker::Frame;
use crate::egui_preview::controls::{DialogAction, dialog, dialog_actions};

pub(super) struct PaneDrag {
    pub(super) tab: u64,
    pub(super) from: Side,
    pub(super) source_revision: u64,
    pub(super) paths: Vec<String>,
    pub(super) destination: Destination,
}

impl PaneDrag {
    fn destination_side(&self) -> Side {
        match self.from {
            Side::Local => Side::Remote,
            Side::Remote => Side::Local,
        }
    }

    fn matches(&self, tab: u64, frame: &Frame) -> bool {
        let (source, destination) = match self.from {
            Side::Local => (&frame.local, &frame.remote),
            Side::Remote => (&frame.remote, &frame.local),
        };
        self.tab == tab
            && frame.batch.is_none()
            && frame.error.is_none()
            && source.transfer_ready()
            && self.source_revision == source.revision
            && self.destination.matches(destination)
    }

    fn request(&self) -> Request {
        Request::Selection {
            from: self.from,
            source_revision: self.source_revision,
            sources: self.paths.clone(),
            destination: self.destination.clone(),
        }
    }
}

pub(super) fn pane_drop(
    ui: &egui::Ui,
    tab: u64,
    frame: &Frame,
    remote_rect: Rect,
    local_rect: Rect,
    color: Color32,
) -> Option<Request> {
    let drag = egui::DragAndDrop::payload::<PaneDrag>(ui.ctx())?;
    if !drag.matches(tab, frame) {
        return None;
    }
    let rect = match drag.destination_side() {
        Side::Local => local_rect,
        Side::Remote => remote_rect,
    };
    let rect = ui.clip_rect().intersect(rect);
    if !rect.is_positive() {
        return None;
    }
    if ui.rect_contains_pointer(rect) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Copy);
        ui.painter().rect_stroke(
            rect,
            3,
            egui::Stroke::new(2.0, color),
            egui::StrokeKind::Inside,
        );
    }

    // A later pointer move in the same input frame must not retarget a release.
    let release = ui.input(|input| {
        input.events.iter().rev().find_map(|event| match event {
            egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                ..
            } => Some(*pos),
            _ => None,
        })
    })?;
    if !rect.contains(release) || ui.ctx().layer_id_at(release) != Some(ui.layer_id()) {
        return None;
    }
    egui::DragAndDrop::take_payload::<PaneDrag>(ui.ctx()).map(|drag| drag.request())
}

pub(super) struct DroppedUpload {
    paths: Vec<PathBuf>,
    destination: Destination,
}

impl DroppedUpload {
    pub(super) fn capture(files: &[egui::DroppedFileHandle], frame: &Frame) -> Result<Self> {
        ensure!(
            frame.batch.is_none() && frame.error.is_none(),
            "Wait for an idle SFTP connection before dropping files."
        );
        let destination = Destination::capture(&frame.remote)
            .context("Open a remote directory before dropping files.")?;
        ensure!(
            files.len() <= MAX_ENTRIES,
            "Drop up to {MAX_ENTRIES} files and folders at a time."
        );
        let mut seen = HashSet::with_capacity(files.len());
        let mut paths = Vec::with_capacity(files.len());
        for file in files {
            let path = file.path();
            ensure!(
                path.is_absolute(),
                "A dropped item does not have an absolute local path."
            );
            if seen.insert(path) {
                paths.push(path.to_owned());
            }
        }
        ensure!(
            !paths.is_empty(),
            "Drop one or more local files or folders."
        );
        Ok(Self { paths, destination })
    }

    pub(super) fn matches(&self, frame: &Frame) -> bool {
        frame.batch.is_none() && frame.error.is_none() && self.destination.matches(&frame.remote)
    }

    pub(super) fn show(
        &self,
        ctx: &egui::Context,
        tab: u64,
        server: &str,
        queue_busy: bool,
        notice: Option<&str>,
        backdrop: Color32,
    ) -> Option<DropChoice> {
        let count = self.paths.len();
        let item = if count == 1 { "item" } else { "items" };
        let response = dialog(
            ctx,
            egui::Id::new(("sftp-dropped-upload", tab)),
            format!("Upload {count} dropped {item}"),
            backdrop,
            |ui| {
                ui.weak(server);
                ui.add(egui::Label::new(&self.destination.path).truncate())
                    .on_hover_text(&self.destination.path);
                ui.separator();
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let row_height = ui.text_style_height(&egui::TextStyle::Body);
                    let list_height = 7.0 * (row_height + ui.spacing().item_spacing.y);
                    egui::ScrollArea::vertical()
                        .max_height(list_height)
                        .show_rows(ui, row_height, self.paths.len(), |ui, rows| {
                            for path in &self.paths[rows] {
                                let name = path
                                    .file_name()
                                    .unwrap_or(path.as_os_str())
                                    .to_string_lossy();
                                ui.add(egui::Label::new(name).truncate())
                                    .on_hover_text(path.display().to_string());
                            }
                        });
                });
                if queue_busy {
                    ui.label("SFTP is busy. Try again.");
                }
                if let Some(notice) = notice {
                    ui.label(notice);
                }
                dialog_actions(ui, "Upload", true).map(|action| match action {
                    DialogAction::Confirm => DropChoice::Upload,
                    DialogAction::Cancel => DropChoice::Cancel,
                })
            },
        );
        response
            .inner
            .or_else(|| response.should_close().then_some(DropChoice::Cancel))
    }

    pub(super) fn into_request(self) -> Request {
        Request::DroppedUpload {
            paths: self.paths,
            destination: self.destination,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum DropChoice {
    Upload,
    Cancel,
}

#[cfg(test)]
mod tests;
