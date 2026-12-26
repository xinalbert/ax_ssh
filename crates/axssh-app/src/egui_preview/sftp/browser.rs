use crate::egui_preview::i18n::Localizer;
use std::collections::HashSet;

use axssh_config::config::ThemePalette;
use eframe::egui::{self, Color32, Rect, Stroke, pos2, vec2};

use super::{
    color,
    directory::{Directory, Entry, Navigate, Side},
    drag::PaneDrag,
    icons::Icons,
    transfers::{Destination, Request},
    widgets::{band, bottom_rule, button, bytes, cell, empty, left_part, region, right_part},
    worker::{Frame, Intent},
};

fn display_path(side: Side, path: &str) -> String {
    match side {
        Side::Local => path.to_owned(),
        Side::Remote => crate::sftp_paths::remote_display_path(path),
    }
}

const ROW: f32 = 30.0;
const TOOLBAR: f32 = 36.0;
const PATH_BAR: f32 = 44.0;

mod toolbar;
const FOOTER: f32 = 40.0;
const INSET: f32 = 8.0;

#[derive(Default)]
pub(super) struct Pane {
    current_path: String,
    revision: u64,
    input: String,
    selected: HashSet<String>,
    anchor: Option<String>,
    show_hidden: bool,
    editing: bool,
    focus_path: bool,
    revealed_file: Option<u64>,
}

pub(super) struct PaneOutput {
    pub(super) intent: Option<Intent>,
    pub(super) drop_rect: Rect,
}

impl Pane {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        (tab, side): (u64, Side),
        frame: &Frame,
        transfer_idle: bool,
        palette: &ThemePalette,
        icons: &mut Icons,
    ) -> PaneOutput {
        let locale = Localizer::current(ui.ctx());
        let (directory, target) = match side {
            Side::Local => (&frame.local, &frame.remote),
            Side::Remote => (&frame.remote, &frame.local),
        };
        self.sync(directory);
        let reveal = if side == Side::Remote
            && let Some((id, path)) = &frame.located_file
            && self.revealed_file != Some(*id)
            && let Some(entry) = directory
                .listing
                .entries
                .iter()
                .find(|entry| &entry.path == path)
        {
            self.revealed_file = Some(*id);
            self.show_hidden |= entry.name.starts_with('.');
            self.selected.clear();
            self.selected.insert(path.clone());
            self.anchor = Some(path.clone());
            Some(path)
        } else {
            None
        };
        let ready = directory.available && directory.pending.is_none();
        let destination = (transfer_idle && directory.transfer_ready())
            .then(|| Destination::capture(target))
            .flatten();

        let bounds = ui.available_rect_before_wrap();
        let (rect, _) = ui.allocate_exact_size(bounds.size(), egui::Sense::hover());
        ui.painter().rect_filled(rect, 0, color(&palette.panel));
        let toolbar = band(rect, rect.top(), toolbar_height(rect.width()));
        let path_bar = band(rect, toolbar.bottom(), PATH_BAR);
        let header = band(rect, path_bar.bottom(), ROW);
        let footer = band(rect, (rect.bottom() - FOOTER).max(header.bottom()), FOOTER);
        let list = Rect::from_min_max(header.left_bottom(), footer.right_top());
        let mut toolbar_ui = region(ui, toolbar, "sftp-toolbar");
        let mut path_ui = region(ui, path_bar, "sftp-address");
        let mut intent = self.toolbar(
            &mut toolbar_ui,
            side,
            directory,
            destination.as_ref(),
            palette,
        );
        let navigation = self.path_bar(&mut path_ui, side, directory, frame, palette);
        intent = intent.or(navigation);

        let entries: Vec<_> = directory
            .listing
            .entries
            .iter()
            .filter(|entry| self.show_hidden || !entry.name.starts_with('.'))
            .collect();
        let mut header_ui = region(ui, header, "sftp-file-columns");
        let columns = Columns::new(rect.width());
        let all_selected = entries
            .iter()
            .filter(|entry| entry.transferable())
            .all(|entry| self.selected.contains(&entry.path));
        let selectable = ready && entries.iter().any(|entry| entry.transferable());
        header_ui
            .painter()
            .rect_filled(header, 0, color(&palette.background));
        if checkbox(
            &mut header_ui,
            header,
            all_selected && selectable,
            selectable,
            !all_selected && !self.selected.is_empty(),
            &locale.text("sftp-select-all"),
            palette,
        ) {
            self.selected.clear();
            if !all_selected {
                self.selected.extend(
                    entries
                        .iter()
                        .filter(|entry| entry.transferable())
                        .map(|entry| entry.path.clone()),
                );
            }
            self.anchor = None;
        }
        columns.paint(
            &header_ui,
            header,
            ["file-name", "file-size", "file-modified"]
                .map(|key| locale.text(key))
                .each_ref()
                .map(|label| label.as_ref()),
            palette,
            true,
        );
        bottom_rule(&header_ui, header, color(&palette.border));

        let mut list_ui = region(ui, list, "sftp-file-list");
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(&directory.listing.path)
            .auto_shrink([false; 2]);
        if let Some(path) = reveal
            && let Some(index) = entries.iter().position(|entry| &entry.path == path)
        {
            let stride = ROW + list_ui.spacing().item_spacing.y;
            scroll = scroll
                .vertical_scroll_offset((index as f32 * stride - list.height() * 0.5).max(0.0));
        }
        let rows = scroll.show_rows(&mut list_ui, ROW, entries.len(), |ui, rows| {
            for index in rows {
                let entry = entries[index];
                let (_, row) =
                    ui.allocate_exact_size(vec2(rect.width(), ROW), egui::Sense::hover());
                let mut row_ui = region(ui, row.rect, &entry.path);
                {
                    let ui = &mut row_ui;
                    let selected = self.selected.contains(&entry.path);
                    let sense = if destination.is_some() && entry.transferable() {
                        egui::Sense::click_and_drag()
                    } else {
                        egui::Sense::click()
                    };
                    let select_area = left_part(row.rect, 30.0);
                    let hit = Rect::from_min_max(select_area.right_top(), row.rect.right_bottom());
                    let response = interact(ui, hit, "open", sense, ready);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            ready,
                            selected,
                            &entry.name,
                        )
                    });
                    let hovered =
                        row.contains_pointer() || response.hovered() || response.has_focus();
                    let panel = color(&palette.panel);
                    let accent = color(&palette.accent);
                    if selected || hovered {
                        ui.painter().rect_filled(
                            row.rect,
                            0,
                            panel.lerp_to_gamma(accent, if selected { 0.22 } else { 0.10 }),
                        );
                    }
                    let size = if entry.directory {
                        "–".into()
                    } else {
                        bytes(entry.size)
                    };
                    let date = if entry.modified.is_empty() {
                        "–"
                    } else {
                        &entry.modified
                    };
                    columns.paint(
                        ui,
                        row.rect,
                        [&entry.name, &size, date],
                        palette,
                        entry.directory,
                    );
                    icons.paint(ui, pos2(row.rect.left() + 39.0, row.rect.center().y), entry);
                    bottom_rule(
                        ui,
                        row.rect,
                        panel.lerp_to_gamma(color(&palette.border), 0.30),
                    );

                    if checkbox(
                        ui,
                        row.rect,
                        selected,
                        ready && entry.transferable(),
                        false,
                        &locale.with("sftp-select-file", [("name", entry.name.as_str().into())]),
                        palette,
                    ) {
                        self.pick(
                            &entries,
                            index,
                            true,
                            ui.input(|input| input.modifiers.shift),
                        );
                    }
                    if response.clicked() && entry.transferable() {
                        let modifiers = ui.input(|input| input.modifiers);
                        self.pick(&entries, index, modifiers.command, modifiers.shift);
                    }
                    if let Some(destination) = destination.as_ref()
                        && entry.transferable()
                        && response.drag_started_by(egui::PointerButton::Primary)
                    {
                        egui::DragAndDrop::set_payload(
                            ui.ctx(),
                            PaneDrag {
                                tab,
                                from: side,
                                source_revision: directory.revision,
                                paths: self.transfer_paths_for_row(entry),
                                destination: destination.clone(),
                            },
                        );
                    }
                    if ready
                        && (response.double_clicked()
                            || (response.has_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter))))
                    {
                        intent = open_entry(side, entry).or(intent.take());
                    }
                    let response = response.on_hover_text(if entry.modified.is_empty() {
                        entry.name.clone()
                    } else {
                        format!("{}\n{size} · {date} UTC", entry.name)
                    });
                    response.context_menu(|ui| {
                        let label = if entry.directory {
                            locale.text("sftp-open-folder")
                        } else {
                            locale.text("sftp-open-file")
                        };
                        if ui
                            .add_enabled(ready && entry.transferable(), egui::Button::new(label))
                            .clicked()
                        {
                            intent = open_entry(side, entry);
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                destination.is_some() && entry.transferable(),
                                egui::Button::new(locale.text(transfer_label(side))),
                            )
                            .clicked()
                            && let Some(destination) = destination.as_ref()
                        {
                            intent = Some(transfer_selection(
                                side,
                                directory,
                                destination,
                                self.transfer_paths_for_row(entry),
                            ));
                            ui.close();
                        }
                        if side == Side::Remote
                            && entry.regular_file
                            && ui
                                .add_enabled(
                                    ready && frame.edit.is_none(),
                                    egui::Button::new(locale.text("sftp-edit-remote-file")),
                                )
                                .clicked()
                        {
                            intent = Some(Intent::Edit(entry.path.clone()));
                            ui.close();
                        }
                        if ui.button(locale.text("sftp-copy-path")).clicked() {
                            ui.ctx().copy_text(display_path(side, &entry.path));
                            ui.close();
                        }
                    });
                }
            }
        });

        if entries.is_empty() && ready && !directory.listing.path.is_empty() {
            empty(
                ui,
                list,
                &locale.text("sftp-no-items"),
                color(&palette.muted),
            );
        }
        let mut footer_ui = region(ui, footer, "sftp-file-footnote");
        self.footer(
            &mut footer_ui,
            &entries,
            side,
            directory,
            palette,
            &mut intent,
        );
        PaneOutput {
            intent,
            drop_rect: rows.inner_rect.intersect(ui.clip_rect()),
        }
    }

    fn sync(&mut self, directory: &Directory) {
        let listing = &directory.listing;
        if self.current_path != listing.path {
            self.current_path.clone_from(&listing.path);
            self.input.clone_from(&listing.path);
            self.editing = false;
            self.selected.clear();
            self.anchor = None;
        }
        if directory.revision != self.revision {
            self.revision = directory.revision;
            if !self.selected.is_empty() {
                let present: HashSet<_> = listing
                    .entries
                    .iter()
                    .filter(|entry| entry.transferable())
                    .map(|entry| entry.path.as_str())
                    .collect();
                self.selected.retain(|path| present.contains(path.as_str()));
            }
        }
    }

    fn footer(
        &self,
        ui: &mut egui::Ui,
        entries: &[&Entry],
        side: Side,
        directory: &Directory,
        palette: &ThemePalette,
        intent: &mut Option<Intent>,
    ) {
        let locale = Localizer::current(ui.ctx());
        let rect = ui.max_rect();
        ui.painter()
            .rect_filled(rect, 0, color(&palette.background));
        let controls = rect.shrink2(vec2(INSET, 5.0));
        let mut details = controls;
        if directory.listing.has_more {
            let more = right_part(controls, 82.0);
            details.max.x = more.left() - 4.0;
            if button(
                ui,
                more,
                &locale.text("sftp-load-more"),
                directory.pending.is_none(),
                false,
            )
            .clicked()
            {
                *intent = Some(Intent::Navigate(side, Navigate::More));
            }
        }
        let caption = if let Some(error) = &directory.error {
            error.as_str().into()
        } else if directory.pending.is_some() {
            locale.text("sftp-loading")
        } else if self.selected.is_empty() {
            locale.with("sftp-items", [("count", entries.len().into())])
        } else {
            locale.with(
                "sftp-items-selected",
                [
                    ("count", entries.len().into()),
                    ("selected", self.selected.len().into()),
                ],
            )
        };
        let caption = if directory.listing.truncated {
            format!("{caption} · {}", locale.text("sftp-list-limit")).into()
        } else {
            caption
        };
        cell(
            ui,
            details,
            &caption,
            12.0,
            color(&palette.muted),
            false,
            false,
        );
        ui.interact(details, ui.id().with("status"), egui::Sense::hover())
            .on_hover_text(caption);
    }

    fn transfer_paths_for_row(&self, entry: &Entry) -> Vec<String> {
        if self.selected.contains(&entry.path) {
            self.selected.iter().cloned().collect()
        } else {
            vec![entry.path.clone()]
        }
    }

    fn pick(&mut self, entries: &[&Entry], index: usize, toggle: bool, range: bool) {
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
            if !toggle {
                self.selected.clear();
            }
            if !toggle || !self.selected.remove(path) {
                self.selected.insert(path.clone());
            }
            self.anchor = Some(path.clone());
        }
    }
}

fn transfer_label(side: Side) -> &'static str {
    match side {
        Side::Local => "sftp-upload",
        Side::Remote => "sftp-download",
    }
}

fn transfer_selection(
    side: Side,
    directory: &Directory,
    destination: &Destination,
    sources: Vec<String>,
) -> Intent {
    Intent::Transfer(Request::Selection {
        from: side,
        source_revision: directory.revision,
        sources,
        destination: destination.clone(),
    })
}

fn open_entry(side: Side, entry: &Entry) -> Option<Intent> {
    if entry.directory {
        Some(Intent::Navigate(side, Navigate::Open(entry.path.clone())))
    } else {
        entry
            .regular_file
            .then(|| Intent::Open(side, entry.path.clone()))
    }
}

struct Columns {
    size: f32,
    modified: f32,
}

impl Columns {
    fn new(width: f32) -> Self {
        Self {
            size: if width >= 330.0 { 82.0 } else { 0.0 },
            modified: if width >= 470.0 { 134.0 } else { 0.0 },
        }
    }

    fn paint(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        values: [&str; 3],
        palette: &ThemePalette,
        bold: bool,
    ) {
        let modified = right_part(rect.shrink2(vec2(INSET, 0.0)), self.modified);
        let size = right_part(
            Rect::from_min_max(rect.min, modified.left_bottom()),
            self.size,
        );
        let name = Rect::from_min_max(
            pos2(rect.left() + 54.0, rect.top()),
            pos2(size.left() - 6.0, rect.bottom()),
        );
        for (index, (slot, text)) in [name, size, modified].into_iter().zip(values).enumerate() {
            let title = index == 0;
            cell(
                ui,
                slot,
                text,
                if title { 13.0 } else { 12.0 },
                color(if title { &palette.text } else { &palette.muted }),
                !title,
                bold,
            );
        }
    }
}

fn toolbar_height(width: f32) -> f32 {
    if width < 190.0 {
        TOOLBAR + 25.0
    } else {
        TOOLBAR
    }
}

fn checkbox(
    ui: &mut egui::Ui,
    row: Rect,
    checked: bool,
    enabled: bool,
    mixed: bool,
    label: &str,
    palette: &ThemePalette,
) -> bool {
    let slot = left_part(row, 30.0);
    let response = interact(ui, slot, "select", egui::Sense::click(), enabled);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, checked, label)
    });
    let mark = Rect::from_center_size(pos2(row.left() + 16.0, row.center().y), vec2(16.0, 16.0));
    let accent = color(&palette.accent);
    let outline = if response.hovered() || response.has_focus() {
        accent
    } else {
        color(&palette.border)
    };
    let painter = ui.painter();
    painter.rect(
        mark,
        4,
        if checked {
            accent
        } else {
            Color32::TRANSPARENT
        },
        Stroke::new(1.0, outline),
        egui::StrokeKind::Inside,
    );
    if checked {
        let ink = Stroke::new(1.6, color(&palette.background));
        painter.add(egui::Shape::line(
            [vec2(-4.0, 0.0), vec2(-1.0, 3.0), vec2(4.0, -3.0)]
                .map(|offset| mark.center() + offset)
                .to_vec(),
            ink,
        ));
    } else if mixed {
        painter.hline(
            mark.center().x - 4.0..=mark.center().x + 4.0,
            mark.center().y,
            Stroke::new(1.6, accent),
        );
    }
    response.on_hover_text(label).clicked()
}

fn interact(
    ui: &mut egui::Ui,
    rect: Rect,
    id: &str,
    sense: egui::Sense,
    enabled: bool,
) -> egui::Response {
    let id = ui.id().with(id);
    if enabled {
        ui.interact(rect, id, sense)
    } else {
        ui.new_child(egui::UiBuilder::new().max_rect(rect).disabled())
            .interact(rect, id, sense)
    }
}

#[cfg(test)]
mod tests;
