use crate::egui_preview::{controls, i18n::Localizer};
use axssh_config::config::ThemePalette;
use eframe::egui::{self, Color32, Rect, Stroke, pos2, vec2};

use super::super::{
    color,
    directory::{Directory, MAX_PATH, Navigate, Side, parent},
    transfers::{Destination, Request},
    widgets::{band, button, cell, font, left_part, right_part},
    worker::{Frame, Intent},
};
use super::{INSET, Pane, TOOLBAR, display_path, interact};

impl Pane {
    pub(super) fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        side: Side,
        directory: &Directory,
        destination: Option<&Destination>,
        palette: &ThemePalette,
    ) -> Option<Intent> {
        let locale = Localizer::current(ui.ctx());
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0, color(&palette.panel_alt));
        let narrow = rect.width() < 190.0;
        let controls = band(rect, rect.bottom() - TOOLBAR, TOOLBAR).shrink2(vec2(INSET, 3.0));
        let wide = rect.width() >= 365.0;
        let compact = rect.width() < 260.0;
        let (title, transfer_label, short_label) = match side {
            Side::Local => ("sftp-local-files", "sftp-upload", "←"),
            Side::Remote => ("sftp-remote-files", "sftp-download", "→"),
        };
        let transfer = right_part(controls, if compact { 30.0 } else { 104.0 });
        let refresh = right_part(
            Rect::from_min_max(controls.min, transfer.left_bottom()),
            34.0,
        );
        let copy = refresh.translate(vec2(-34.0, 0.0));
        let hidden = Rect::from_min_size(
            pos2(
                if wide {
                    copy.left() - 84.0
                } else {
                    refresh.left() - 27.0
                },
                controls.top(),
            ),
            vec2(if wide { 84.0 } else { 27.0 }, controls.height()),
        );
        let heading = if narrow {
            band(rect, rect.top(), 25.0).shrink2(vec2(INSET, 0.0))
        } else {
            Rect::from_min_max(controls.min, pos2(hidden.left() - 4.0, controls.bottom()))
        };
        cell(
            ui,
            heading,
            &locale.text(title),
            14.0,
            color(&palette.text),
            false,
            true,
        );

        let ready = directory.available && directory.pending.is_none();
        let widget = egui::Checkbox::new(
            &mut self.show_hidden,
            if wide {
                locale.text("sftp-hidden")
            } else {
                "".into()
            },
        );
        if ui
            .place(hidden, widget)
            .on_hover_text(locale.text("sftp-show-hidden"))
            .changed()
        {
            if !self.show_hidden {
                for entry in directory
                    .listing
                    .entries
                    .iter()
                    .filter(|entry| entry.name.starts_with('.'))
                {
                    self.selected.remove(&entry.path);
                }
            }
            self.anchor = None;
        }
        if wide
            && icon_button(
                ui,
                copy,
                Icon::Copy,
                &locale.text("sftp-copy-current-path"),
                !self.current_path.is_empty(),
            )
            .clicked()
        {
            ui.ctx().copy_text(display_path(side, &self.current_path));
        }
        let reload = icon_button(
            ui,
            refresh,
            Icon::Refresh,
            &locale.text("sftp-refresh"),
            ready && !self.current_path.is_empty(),
        )
        .clicked();
        let transfer_label = format!("{short_label} {}", locale.text(transfer_label));
        let transfer = button(
            ui,
            transfer,
            if compact {
                short_label
            } else {
                &transfer_label
            },
            destination.is_some() && !self.selected.is_empty(),
            false,
        );
        let pressed = transfer
            .on_hover_text(&transfer_label)
            .on_disabled_hover_text(transfer_label)
            .clicked();
        if pressed && let Some(destination) = destination {
            return Some(Intent::Transfer(Request::Selection {
                from: side,
                source_revision: directory.revision,
                sources: self.selected.iter().cloned().collect(),
                destination: destination.clone(),
            }));
        }
        reload.then_some(Intent::Navigate(side, Navigate::Refresh))
    }

    pub(super) fn path_bar(
        &mut self,
        ui: &mut egui::Ui,
        side: Side,
        directory: &Directory,
        frame: &Frame,
        palette: &ThemePalette,
    ) -> Option<Intent> {
        let locale = Localizer::current(ui.ctx());
        let rect = ui.max_rect().shrink2(vec2(INSET, 6.0));
        let ready = directory.available && directory.pending.is_none();
        let icon_width = if rect.width() >= 280.0 {
            36.0
        } else {
            (rect.width() / 5.5).min(24.0)
        };
        let options = right_part(rect, icon_width);
        let navigation = [
            (
                Icon::Back,
                "sftp-back",
                directory.can_go_back(),
                Navigate::Back,
            ),
            (
                Icon::Forward,
                "sftp-forward",
                directory.can_go_forward(),
                Navigate::Forward,
            ),
            (
                Icon::Up,
                "sftp-parent",
                parent(side, &self.current_path).is_some(),
                Navigate::Up,
            ),
        ];
        let mut intent = None;
        for (index, (icon, title, enabled, action)) in navigation.into_iter().enumerate() {
            let slot = left_part(rect, icon_width).translate(vec2(index as f32 * icon_width, 0.0));
            if icon_button(ui, slot, icon, &locale.text(title), ready && enabled).clicked() {
                intent = Some(Intent::Navigate(side, action));
            }
        }
        let path_rect = Rect::from_min_max(
            pos2(rect.left() + 3.0 * icon_width, rect.top()),
            pos2(options.left() - 4.0, rect.bottom()),
        );
        let path_padding = 6;
        let path_font_size = 13.0;
        if self.editing {
            let address = ui.place(
                path_rect,
                controls::text_input(&mut self.input)
                    .hint_text(locale.text("sftp-directory-path"))
                    .font(font(path_font_size, false))
                    .margin(egui::Margin::symmetric(path_padding, 2))
                    .char_limit(MAX_PATH)
                    .desired_width(path_rect.width())
                    .min_size(path_rect.size()),
            );
            if std::mem::take(&mut self.focus_path) {
                address.request_focus();
            }
            let (enter, escape) = ui.input(|input| {
                (
                    input.key_pressed(egui::Key::Enter),
                    input.key_pressed(egui::Key::Escape),
                )
            });
            if (address.has_focus() || address.lost_focus()) && (enter || escape) {
                if escape {
                    self.editing = false;
                } else if ready && !self.input.is_empty() {
                    self.editing = false;
                    intent = Some(Intent::Navigate(
                        side,
                        Navigate::Open(self.directory_input(side, &frame.remote_home)),
                    ));
                } else {
                    address.request_focus();
                }
            }
        } else {
            let address = ui.interact(
                path_rect,
                ui.id().with("edit"),
                if ready {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            address.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    ready,
                    locale.text("sftp-edit-directory-path"),
                )
            });
            ui.painter().rect(
                path_rect,
                4,
                color(&palette.background),
                Stroke::new(
                    1.0,
                    color(if address.hovered() || address.has_focus() {
                        &palette.accent
                    } else {
                        &palette.border
                    }),
                ),
                egui::StrokeKind::Inside,
            );
            let text_rect = path_rect.shrink2(vec2(f32::from(path_padding), 0.0));
            let ink = color(&palette.text);
            let path = display_path(side, &self.current_path);
            let caption = middle_ellipsize(ui, &path, text_rect.width(), ink);
            cell(ui, text_rect, &caption, path_font_size, ink, false, false);
            if address.on_hover_text(path).clicked() {
                self.start_editing(side);
            }
        }
        let menu = icon_button(
            ui,
            options,
            Icon::Settings,
            &locale.text("sftp-path-actions"),
            true,
        );
        egui::Popup::menu(&menu).show(|ui| {
            if side == Side::Remote
                && ui
                    .add_enabled(
                        !frame.creating_folder && directory.transfer_ready(),
                        egui::Button::new(locale.text("sftp-new-folder-menu")),
                    )
                    .clicked()
            {
                intent = Some(Intent::NewFolder);
                ui.close();
            }
            let action = if self.editing {
                "action-open"
            } else {
                "sftp-edit-path"
            };
            let enabled = ready && (!self.editing || !self.input.is_empty());
            if ui
                .add_enabled(enabled, egui::Button::new(locale.text(action)))
                .clicked()
            {
                if self.editing {
                    self.editing = false;
                    intent = Some(Intent::Navigate(
                        side,
                        Navigate::Open(self.directory_input(side, &frame.remote_home)),
                    ));
                } else {
                    self.start_editing(side);
                }
                ui.close();
            }
            if ui
                .add_enabled(
                    !self.current_path.is_empty(),
                    egui::Button::new(locale.text("sftp-copy-current-path")),
                )
                .clicked()
            {
                ui.ctx().copy_text(display_path(side, &self.current_path));
                ui.close();
            }
            if ui
                .add_enabled(
                    ready && !self.current_path.is_empty(),
                    egui::Button::new(locale.text("sftp-refresh")),
                )
                .clicked()
            {
                intent = Some(Intent::Navigate(side, Navigate::Refresh));
                ui.close();
            }
        });
        intent
    }

    fn directory_input(&self, side: Side, remote_home: &str) -> String {
        match side {
            Side::Local => self.input.clone(),
            Side::Remote => crate::sftp_paths::remote_directory_input(
                &self.input,
                &self.current_path,
                remote_home,
            ),
        }
    }

    pub(super) fn start_editing(&mut self, side: Side) {
        self.input = display_path(side, &self.current_path);
        self.editing = true;
        self.focus_path = true;
    }
}

fn middle_ellipsize(ui: &egui::Ui, path: &str, width: f32, ink: Color32) -> String {
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font(13.0, false), ink)
            .size()
            .x
    };
    if path.is_empty() || measure(path) <= width {
        return path.to_owned();
    }
    let indices: Vec<_> = path
        .char_indices()
        .map(|(index, _)| index)
        .chain([path.len()])
        .collect();
    let len = indices.len() - 1;
    let candidate = |count: usize| {
        let head = count / 3;
        let tail = count - head;
        format!(
            "{}…{}",
            &path[..indices[head]],
            &path[indices[len - tail]..]
        )
    };
    let (mut low, mut high) = (0, len);
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if measure(&candidate(mid)) <= width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    candidate(low)
}

#[derive(Clone, Copy)]
enum Icon {
    Back,
    Forward,
    Up,
    Refresh,
    Copy,
    Settings,
}

fn icon_button(
    ui: &mut egui::Ui,
    rect: Rect,
    icon: Icon,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let response = interact(ui, rect, label, egui::Sense::click(), enabled);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let visual = ui.style().interact(&response);
    if enabled
        && (response.hovered() || response.has_focus() || response.is_pointer_button_down_on())
    {
        ui.painter()
            .rect_filled(rect.shrink(1.0), 4, visual.weak_bg_fill);
    }
    let stroke = Stroke::new(
        1.5,
        if enabled {
            visual.fg_stroke.color
        } else {
            ui.visuals().weak_text_color().gamma_multiply(0.65)
        },
    );
    let center = rect.center();
    let painter = ui.painter();
    let line = |points: &[(f32, f32)]| {
        painter.add(egui::Shape::line(
            points.iter().map(|&(x, y)| center + vec2(x, y)).collect(),
            stroke,
        ));
    };
    match icon {
        Icon::Back => {
            line(&[(5.0, 0.0), (-5.0, 0.0)]);
            line(&[(0.0, -5.0), (-5.0, 0.0), (0.0, 5.0)]);
        }
        Icon::Forward => {
            line(&[(-5.0, 0.0), (5.0, 0.0)]);
            line(&[(0.0, -5.0), (5.0, 0.0), (0.0, 5.0)]);
        }
        Icon::Up => {
            line(&[(0.0, 5.0), (0.0, -5.0)]);
            line(&[(-5.0, 0.0), (0.0, -5.0), (5.0, 0.0)]);
        }
        Icon::Refresh => {
            let arc: Vec<_> = (0..=18)
                .map(|i| {
                    let angle = (10.0 + f32::from(i as u8) * 16.0).to_radians();
                    center + vec2(angle.cos(), angle.sin()) * 5.0
                })
                .collect();
            painter.add(egui::Shape::line(arc, stroke));
            line(&[(5.0, -7.0), (5.0, -2.5), (0.5, -2.5)]);
        }
        Icon::Copy => {
            line(&[(-5.0, 2.0), (-5.0, -5.0), (2.0, -5.0)]);
            painter.rect_stroke(
                Rect::from_min_size(center + vec2(-2.0, -2.0), vec2(8.0, 8.0)),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Settings => {
            let teeth: Vec<_> = (0..24)
                .map(|i| {
                    let angle = f32::from(i as u8) * std::f32::consts::TAU / 24.0;
                    center + vec2(angle.cos(), angle.sin()) * if i % 4 < 2 { 6.5 } else { 5.0 }
                })
                .collect();
            painter.add(egui::Shape::closed_line(teeth, stroke));
            painter.circle_stroke(center, 2.2, stroke);
        }
    }
    response.on_hover_text(label).on_disabled_hover_text(label)
}
