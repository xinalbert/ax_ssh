use axssh_config::config::{ForwardingPreset, ForwardingPresetMode, SessionProfile, ThemePalette};
use eframe::egui;
use uuid::Uuid;

use super::{Connection, Fields, Live, Localizer, Request, Status, describe};
use crate::egui_preview::{
    Sidebar, Tab, TabView, Workspace, color, controls, sidebar::CONNECTION_ICON_SIZE,
};
use crate::forwarding_rules::parse_forwarding_preset;

#[cfg(test)]
mod tests;

pub(in crate::egui_preview) struct Change {
    pub(in crate::egui_preview) profile: Uuid,
    pub(in crate::egui_preview) original: Option<ForwardingPreset>,
    pub(in crate::egui_preview) replacement: Option<ForwardingPreset>,
}

pub(in crate::egui_preview) struct Target {
    pane: u64,
    profile: Uuid,
    title: String,
    connection: Connection,
}

#[derive(Default)]
pub(in crate::egui_preview) struct Manager {
    profile: Option<Uuid>,
    pane: Option<u64>,
    editor: Option<Editor>,
    live: Live,
    live_scope: Option<(u64, ForwardingPreset)>,
    next_status: f64,
}

enum Editor {
    Rule {
        profile: Uuid,
        original: Option<ForwardingPreset>,
        fields: Fields,
        enabled: bool,
        invalid: bool,
    },
    Delete(Uuid, ForwardingPreset),
}

impl Manager {
    pub(in crate::egui_preview) fn dialog_open(&self) -> bool {
        self.editor.is_some()
    }

    pub(in crate::egui_preview) fn show(
        &mut self,
        ui: &mut egui::Ui,
        sidebar: &Sidebar,
        targets: &[Target],
        palette: &ThemePalette,
        can_save: bool,
    ) -> Option<Change> {
        let locale = Localizer::current(ui.ctx());
        controls::tab_page(ui, "forwarding-manager", 800.0, |ui| {
            self.page(ui, sidebar, targets, &locale, can_save);
        });
        let can_edit = can_save && self.live.pending.is_none() && self.profile.is_some();
        let editor = self.editor.as_mut()?;
        let modal = controls::dialog(
            ui.ctx(),
            egui::Id::unique("forwarding-rule"),
            locale.text(match editor {
                Editor::Rule { original: None, .. } => "forward-new",
                Editor::Rule { .. } => "forward-edit-rule",
                Editor::Delete(..) => "forward-delete-rule",
            }),
            color(&palette.overlay),
            |ui| match editor {
                Editor::Rule {
                    fields,
                    enabled,
                    invalid,
                    ..
                } => {
                    fields.show(ui, &locale, false);
                    ui.checkbox(enabled, locale.text("forward-auto-start"));
                    if *invalid {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            locale.text("forward-invalid"),
                        );
                    }
                    controls::dialog_actions(ui, &locale.text("settings-save"), can_edit)
                }
                Editor::Delete(_, preset) => {
                    ui.label(locale.text("forward-delete-confirm"));
                    ui.weak(preset.label());
                    controls::dialog_actions(ui, &locale.text("saved-delete"), can_edit)
                }
            },
        );
        let change = match modal.inner {
            Some(controls::DialogAction::Confirm) => match editor {
                Editor::Rule {
                    profile,
                    original,
                    fields,
                    enabled,
                    invalid,
                } => {
                    let Ok(mut replacement) = fields.preset().and_then(|preset| {
                        parse_forwarding_preset(&preset)?;
                        Ok(preset)
                    }) else {
                        *invalid = true;
                        return None;
                    };
                    replacement.enabled = *enabled;
                    Some(Change {
                        profile: *profile,
                        original: original.clone(),
                        replacement: Some(replacement),
                    })
                }
                Editor::Delete(profile, original) => Some(Change {
                    profile: *profile,
                    original: Some(original.clone()),
                    replacement: None,
                }),
            },
            _ => None,
        };
        if change.is_some()
            || modal.inner == Some(controls::DialogAction::Cancel)
            || modal.should_close()
        {
            self.editor = None;
        }
        change
    }

    fn page(
        &mut self,
        ui: &mut egui::Ui,
        sidebar: &Sidebar,
        targets: &[Target],
        locale: &Localizer,
        can_save: bool,
    ) {
        let profiles = || sidebar.profiles().filter(|profile| profile.ssh().is_some());
        if !profiles().any(|profile| Some(profile.id) == self.profile) {
            self.profile = profiles().next().map(|profile| profile.id);
        }
        if self.live.poll().is_some() {
            ui.ctx().request_repaint();
        }
        let pending = self.live.pending.is_some();
        if pending {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }

        ui.spacing_mut().item_spacing.y = 12.0;
        ui.label(
            egui::RichText::new(locale.text("forward-manager"))
                .size(22.0)
                .strong(),
        );
        let Some(profile) = self.profile.and_then(|id| sidebar.profile(id)) else {
            controls::section_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.weak(locale.text("forward-no-servers"));
            });
            return;
        };

        let profile = self.connection_fields(ui, sidebar, profile, targets, locale);
        let Some(config) = profile.ssh() else {
            return;
        };
        let target = targets
            .iter()
            .find(|target| target.profile == profile.id && Some(target.pane) == self.pane);
        if !pending
            && let Some(target) = target
            && let Some((pane, preset)) = &self.live_scope
            && target.pane == *pane
            && matches!(self.live.completed, Some(Ok(Status::Starting)))
            && self.live.error.is_none()
            && config.forwarding_history.contains(preset)
            && let Ok(rule) = parse_forwarding_preset(preset)
        {
            let time = ui.input(|input| input.time);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
            if time >= self.next_status {
                self.next_status = time + 0.25;
                self.live.send(&target.connection, Request::Status(rule));
            }
        }

        let can_create = can_save
            && self.live.pending.is_none()
            && config.forwarding_history.len() < axssh_config::config::MAX_FORWARDING_HISTORY;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.spacing_mut().interact_size.y = 28.0;
            ui.label(
                egui::RichText::new(locale.text("forward-saved-rules"))
                    .size(17.0)
                    .strong(),
            );
            if controls::primary_button(ui, can_create, &locale.text("forward-new")).clicked() {
                self.editor = Some(Editor::Rule {
                    profile: profile.id,
                    original: None,
                    fields: Fields::default(),
                    enabled: true,
                    invalid: false,
                });
            }
        });
        if config.forwarding_history.is_empty() {
            controls::section_frame(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.weak(locale.text("forward-no-rules"));
            });
        } else {
            ui.weak(locale.text("forward-saved-help"));
            for preset in &config.forwarding_history {
                self.rule(ui, locale, profile, preset, target, can_save);
            }
        }
    }

    fn connection_fields<'a>(
        &mut self,
        ui: &mut egui::Ui,
        sidebar: &'a Sidebar,
        profile: &'a SessionProfile,
        targets: &[Target],
        locale: &Localizer,
    ) -> &'a SessionProfile {
        let pending = self.live.pending.is_some();
        let mut selected_profile = profile;
        controls::section_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(16.0, 8.0);
            ui.spacing_mut().interact_size.y = 28.0;
            let width = ui.available_width();
            let (layout, column_width) = if width >= 440.0 {
                (
                    egui::Layout::left_to_right(egui::Align::Min),
                    (width - ui.spacing().item_spacing.x) / 2.0,
                )
            } else {
                (egui::Layout::top_down(egui::Align::Min), width)
            };
            ui.with_layout(layout, |ui| {
                let column = egui::Layout::top_down(egui::Align::Min);
                let size = egui::vec2(column_width, 0.0);
                ui.allocate_ui_with_layout(size, column, |ui| {
                    let label = ui.label(locale.text("forward-server"));
                    ui.add_enabled_ui(!pending, |ui| {
                        let picker = server_picker(ui, sidebar, profile, column_width);
                        if let Some(candidate) = picker.inner {
                            self.profile = Some(candidate.id);
                            selected_profile = candidate;
                        }
                        picker
                            .response
                            .labelled_by(label.id)
                            .on_hover_text(&profile.name);
                    });
                });
                ui.allocate_ui_with_layout(size, column, |ui| {
                    let label = ui.label(locale.text("forward-session"));
                    let matching = || {
                        targets
                            .iter()
                            .filter(|target| Some(target.profile) == self.profile)
                    };
                    if !pending && !matching().any(|target| Some(target.pane) == self.pane) {
                        self.pane = matching().next().map(|target| target.pane);
                    }
                    let target = matching().find(|target| Some(target.pane) == self.pane);
                    let title = target.map_or_else(
                        || locale.text("forward-offline"),
                        |target| target.title.as_str().into(),
                    );
                    ui.add_enabled_ui(!pending && target.is_some(), |ui| {
                        egui::ComboBox::from_id_salt("forward-pane")
                            .width(column_width)
                            .truncate()
                            .selected_text(title.as_ref())
                            .show_ui(ui, |ui| {
                                for target in matching() {
                                    ui.selectable_value(
                                        &mut self.pane,
                                        Some(target.pane),
                                        &target.title,
                                    );
                                }
                            })
                            .response
                            .labelled_by(label.id)
                            .on_hover_text(title);
                    });
                });
            });
        });
        selected_profile
    }

    fn rule(
        &mut self,
        ui: &mut egui::Ui,
        locale: &Localizer,
        profile: &SessionProfile,
        preset: &ForwardingPreset,
        target: Option<&Target>,
        can_save: bool,
    ) {
        ui.push_id(
            (&preset.listen, &preset.target, preset.mode.as_setting()),
            |ui| {
                controls::section_frame(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                    ui.spacing_mut().interact_size.y = 26.0;
                    ui.horizontal_wrapped(|ui| {
                        let mode = match preset.mode {
                            ForwardingPresetMode::Local => "forward-local",
                            ForwardingPresetMode::Remote => "forward-remote",
                            ForwardingPresetMode::Dynamic => "forward-dynamic",
                        };
                        ui.strong(locale.text(mode));
                        ui.weak(locale.text(if preset.enabled {
                            "forward-auto-start"
                        } else {
                            "forward-manual-start"
                        }));
                    });
                    ui.label(preset.label());
                    let scope = target.is_some_and(|target| {
                        self.live_scope
                            .as_ref()
                            .is_some_and(|(pane, entry)| *pane == target.pane && entry == preset)
                    });
                    ui.horizontal_wrapped(|ui| {
                        if let (Some(target), Ok(rule)) = (target, parse_forwarding_preset(preset))
                        {
                            for (label, request) in [
                                ("sftp-refresh", Request::Status(rule.clone())),
                                ("forward-start", Request::Start(rule.clone())),
                                ("forward-stop", Request::Stop(rule)),
                            ] {
                                let cancel_start = scope
                                    && matches!(&request, Request::Stop(_))
                                    && matches!(
                                        &self.live.pending,
                                        Some((Request::Start(_) | Request::Status(_), _))
                                    );
                                if ui
                                    .add_enabled(
                                        self.live.pending.is_none() || cancel_start,
                                        egui::Button::new(locale.text(label)),
                                    )
                                    .clicked()
                                {
                                    self.live.send(&target.connection, request);
                                    self.live_scope = Some((target.pane, preset.clone()));
                                }
                            }
                            ui.separator();
                        }
                        let can_edit = can_save && self.live.pending.is_none();
                        if ui
                            .add_enabled(can_edit, egui::Button::new(locale.text("forward-edit")))
                            .clicked()
                        {
                            self.editor = Some(Editor::Rule {
                                profile: profile.id,
                                original: Some(preset.clone()),
                                fields: Fields {
                                    mode: preset.mode,
                                    listen: preset.listen.clone(),
                                    target: preset.target.clone(),
                                },
                                enabled: preset.enabled,
                                invalid: false,
                            });
                        }
                        if ui
                            .add_enabled(can_edit, egui::Button::new(locale.text("saved-delete")))
                            .clicked()
                        {
                            self.editor = Some(Editor::Delete(profile.id, preset.clone()));
                        }
                    });
                    if scope {
                        ui.horizontal_wrapped(|ui| self.live.show(ui, locale));
                        if self.live.pending.is_none()
                            && self.live.error.is_none()
                            && let Some(Ok(Status::Active(rules))) = &self.live.completed
                        {
                            for rule in rules {
                                ui.label(describe(rule));
                            }
                        }
                    }
                });
            },
        );
    }
}

fn server_picker<'a>(
    ui: &mut egui::Ui,
    sidebar: &'a Sidebar,
    profile: &SessionProfile,
    width: f32,
) -> egui::InnerResponse<Option<&'a SessionProfile>> {
    let padding = ui.spacing().button_padding;
    // Leave room for the leading icon while keeping the server name as the combo box's value.
    let mut text = egui::text::LayoutJob {
        first_row_min_height: ui.spacing().interact_size.y - 2.0 * padding.y,
        ..Default::default()
    };
    text.append(
        &profile.name,
        CONNECTION_ICON_SIZE + 6.0,
        egui::TextFormat {
            font_id: egui::TextStyle::Button.resolve(ui.style()),
            color: egui::Color32::PLACEHOLDER,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    let picker = egui::ComboBox::from_id_salt("forward-server")
        .width(width)
        .truncate()
        .selected_text(text)
        .show_ui(ui, |ui| {
            let mut selection = None;
            for (candidate, icon) in sidebar
                .profiles_with_icons()
                .filter(|(profile, _)| profile.ssh().is_some())
            {
                let icon_id = egui::IdSalt::new(candidate.id);
                let row = egui::Button::selectable(
                    candidate.id == profile.id,
                    (
                        egui::Atom::custom(icon_id, egui::Vec2::splat(CONNECTION_ICON_SIZE)),
                        candidate.name.as_str(),
                    ),
                )
                .truncate()
                .min_size(egui::vec2(ui.available_width(), 0.0))
                .atom_ui(ui);
                if let Some(slot) = row.rect(icon_id) {
                    sidebar.paint_connection_icon(
                        ui.painter(),
                        slot.center(),
                        icon,
                        ui.visuals().text_color(),
                    );
                }
                if row.response.clicked() {
                    selection = Some(candidate);
                    ui.close();
                }
            }
            selection
        });
    let rect = picker.response.rect;
    if ui.is_rect_visible(rect) {
        sidebar.paint_connection_icon(
            ui.painter(),
            egui::pos2(
                rect.left() + padding.x + CONNECTION_ICON_SIZE / 2.0,
                rect.center().y,
            ),
            sidebar.tab_icon(Some(profile.id)),
            ui.style().interact(&picker.response).text_color(),
        );
    }
    egui::InnerResponse::new(picker.inner.flatten(), picker.response)
}

impl Workspace {
    pub(in crate::egui_preview) fn open_forwarding_manager(&mut self, ctx: &egui::Context) {
        if let Some(tab) = self
            .views
            .iter()
            .find(|tab| matches!(tab.view, TabView::Forwarding(_)))
        {
            self.select(tab.id);
        } else {
            let manager = Manager {
                profile: self.active_tab().and_then(|tab| tab.profile_id),
                ..Manager::default()
            };
            self.add_tab(TabView::Forwarding(Box::new(manager)), None, None);
        }
        ctx.request_repaint();
    }

    pub(in crate::egui_preview) fn forwarding_targets(&self) -> Vec<Target> {
        fn append(tab: &Tab, targets: &mut Vec<Target>) {
            if let TabView::Terminal(panes) = &tab.view {
                for pane in panes.workspace_views() {
                    if let Some(profile) = pane.profile_id()
                        && let Some(connection) = pane.forwarding_connection()
                    {
                        targets.push(Target {
                            pane: pane.id(),
                            profile,
                            title: format!("#{} {}", pane.id(), pane.title()),
                            connection,
                        });
                    }
                }
            }
        }
        let mut targets = Vec::new();
        for tab in &self.views {
            append(tab, &mut targets);
        }
        for window in &self.detached {
            window.with_workspace_tab(|tab, _| append(tab, &mut targets));
        }
        targets
    }
}
