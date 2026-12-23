use axssh_config::config::{ForwardingPreset, SessionProfile, ThemePalette};
use eframe::egui;
use uuid::Uuid;

use super::{Connection, Fields, Live, Localizer, Request, Status, describe};
use crate::egui_preview::{Sidebar, Tab, TabView, Workspace, color, controls};
use crate::forwarding_rules::parse_forwarding_preset;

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
        let profiles = || sidebar.profiles().filter(|profile| profile.ssh().is_some());
        let selected = |profile: &&SessionProfile| Some(profile.id) == self.profile;
        if profiles().find(selected).is_none() {
            self.profile = profiles().next().map(|profile| profile.id);
        }
        ui.heading(locale.text("forward-manager"));
        ui.label(locale.text("forward-saved-help"));
        let Some(profile) = self.profile else {
            ui.weak(locale.text("forward-no-servers"));
            return None;
        };
        let pending = self.live.pending.is_some();
        ui.add_enabled_ui(!pending, |ui| {
            egui::ComboBox::from_id_salt("forward-server")
                .selected_text(sidebar.profile(profile).map_or("", |profile| &profile.name))
                .show_ui(ui, |ui| {
                    for profile in profiles() {
                        ui.selectable_value(&mut self.profile, Some(profile.id), &profile.name);
                    }
                });
        });
        let profile = sidebar.profile(self.profile?)?;
        let config = profile.ssh()?;
        let matching = || targets.iter().filter(|target| target.profile == profile.id);
        if self.live.poll().is_some() {
            ui.ctx().request_repaint();
        }
        if self.live.pending.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        let pending = self.live.pending.is_some();
        if !pending && !matching().any(|target| Some(target.pane) == self.pane) {
            self.pane = matching().next().map(|target| target.pane);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(locale.text("forward-session"));
            ui.add_enabled_ui(!pending, |ui| {
                egui::ComboBox::from_id_salt("forward-pane")
                    .selected_text(
                        matching()
                            .find(|target| Some(target.pane) == self.pane)
                            .map(|target| target.title.as_str().into())
                            .unwrap_or_else(|| locale.text("forward-offline")),
                    )
                    .show_ui(ui, |ui| {
                        for target in matching() {
                            ui.selectable_value(&mut self.pane, Some(target.pane), &target.title);
                        }
                    });
            });
        });
        let target = matching().find(|target| Some(target.pane) == self.pane);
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
        let pending = self.live.pending.is_some();
        let can_edit = can_save && !pending;
        if controls::primary_button(
            ui,
            can_edit
                && config.forwarding_history.len() < axssh_config::config::MAX_FORWARDING_HISTORY,
            &locale.text("forward-new"),
        )
        .clicked()
        {
            self.editor = Some(Editor::Rule {
                profile: profile.id,
                original: None,
                fields: Fields::default(),
                enabled: true,
                invalid: false,
            });
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for preset in &config.forwarding_history {
                let rule = parse_forwarding_preset(preset).ok();
                ui.push_id(
                    (&preset.listen, &preset.target, preset.mode.as_setting()),
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(preset.label());
                            ui.weak(locale.text(if preset.enabled {
                                "forward-auto-start"
                            } else {
                                "forward-disabled"
                            }));
                        });
                        ui.horizontal_wrapped(|ui| {
                            let scope = target.is_some_and(|target| {
                                self.live_scope.as_ref().is_some_and(|(pane, entry)| {
                                    *pane == target.pane && entry == preset
                                })
                            });
                            if let (Some(target), Some(rule)) = (target, rule) {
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
                                            !pending || cancel_start,
                                            egui::Button::new(locale.text(label)),
                                        )
                                        .clicked()
                                    {
                                        self.live.send(&target.connection, request);
                                        self.live_scope = Some((target.pane, preset.clone()));
                                    }
                                }
                            }
                            if ui
                                .add_enabled(
                                    can_edit,
                                    egui::Button::new(locale.text("forward-edit")),
                                )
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
                                .add_enabled(
                                    can_edit,
                                    egui::Button::new(locale.text("saved-delete")),
                                )
                                .clicked()
                            {
                                self.editor = Some(Editor::Delete(profile.id, preset.clone()));
                            }
                            if scope {
                                self.live.show(ui, &locale);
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
                        ui.separator();
                    },
                );
            }
        });
        let editor = self.editor.as_mut()?;
        let modal = controls::dialog(
            ui.ctx(),
            egui::Id::new("forwarding-rule"),
            locale.text("forward-manager"),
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
                        ui.label(locale.text("forward-invalid"));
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
