use std::borrow::Cow;

use axssh_config::config::SftpTransferPolicy;
use axssh_transport::serial::SerialPortDescriptor;
use eframe::egui;
use tokio::runtime::Handle;
use uuid::Uuid;

use super::super::{TabView, Workspace, i18n::Localizer};
use super::editor::ProfileEditor;
use super::{EditorAction, Management, Operation, Progress, Sidebar, controls};

#[derive(PartialEq, Eq)]
enum Target {
    New(String),
    Edit(Uuid),
}

pub(in crate::egui_preview) struct ProfileTab {
    target: Target,
    editor: ProfileEditor,
    focus_name: bool,
    error: Option<String>,
}

pub(in crate::egui_preview) struct EditorAvailability {
    pub(in crate::egui_preview) pending: bool,
    pub(in crate::egui_preview) can_save: bool,
    pub(in crate::egui_preview) can_connect: bool,
}

impl ProfileTab {
    fn new(target: Target, editor: ProfileEditor) -> Self {
        Self {
            target,
            editor,
            focus_name: true,
            error: None,
        }
    }

    pub(in crate::egui_preview) fn title<'a>(&self, locale: &'a Localizer) -> Cow<'a, str> {
        match self.editor.expected.as_deref() {
            Some(profile) => {
                format!("{} · {}", locale.text("sidebar-edit-server"), profile.name).into()
            }
            None => locale.text("sidebar-new-server"),
        }
    }

    pub(in crate::egui_preview) fn request_focus(&mut self) {
        self.focus_name = true;
    }

    pub(super) fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }

    pub(super) fn set_serial_ports(
        &mut self,
        ctx: &egui::Context,
        ports: Vec<SerialPortDescriptor>,
    ) {
        if ports.is_empty() {
            self.set_error(
                Localizer::current(ctx)
                    .text("saved-serial-no-ports")
                    .into_owned(),
            );
        }
        self.editor.set_serial_ports(ports);
    }

    pub(in crate::egui_preview) fn show(
        &mut self,
        ui: &mut egui::Ui,
        sidebar: &Sidebar,
        runtime: &Handle,
        availability: EditorAvailability,
        default_sftp_limits: SftpTransferPolicy,
    ) -> Option<EditorAction> {
        controls::tab_page(ui, "profile-editor", 680.0, |ui| {
            self.form(ui, sidebar, runtime, availability, default_sftp_limits)
        })
    }

    fn form(
        &mut self,
        ui: &mut egui::Ui,
        sidebar: &Sidebar,
        runtime: &Handle,
        availability: EditorAvailability,
        default_sftp_limits: SftpTransferPolicy,
    ) -> Option<EditorAction> {
        let EditorAvailability {
            pending,
            can_save,
            can_connect,
        } = availability;
        let locale = Localizer::current(ui.ctx());
        ui.spacing_mut().item_spacing.y = 12.0;
        ui.label(egui::RichText::new(self.title(&locale)).size(22.0).strong());
        let discover = ui
            .add_enabled_ui(!pending, |ui| {
                let focus_name = !pending && std::mem::take(&mut self.focus_name);
                self.editor
                    .fields(ui, sidebar, focus_name, default_sftp_limits, runtime)
            })
            .inner;
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if pending {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(locale.text("saved-applying"));
            });
            return None;
        }
        self.actions(ui, can_save, can_connect)
            .or((can_save && discover).then_some(EditorAction::DiscoverSerial))
    }

    fn actions(
        &self,
        ui: &mut egui::Ui,
        can_save: bool,
        can_connect: bool,
    ) -> Option<EditorAction> {
        let locale = Localizer::current(ui.ctx());
        let layout = egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true);
        ui.with_layout(layout, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            ui.spacing_mut().interact_size.y = 30.0;
            ui.spacing_mut().button_padding.x = 12.0;
            let save = controls::primary_button(ui, can_save, &locale.text("settings-save"));
            let connect = self.editor.expected.is_none()
                && ui
                    .add_enabled(
                        can_save && can_connect,
                        egui::Button::new(locale.text("saved-save-and-connect")),
                    )
                    .on_disabled_hover_text(locale.text("sidebar-tab-limit"))
                    .clicked();
            let cancel = ui.button(locale.text("settings-cancel"));
            if save.clicked() {
                Some(EditorAction::Confirm { connect: false })
            } else if connect {
                Some(EditorAction::Confirm { connect: true })
            } else if cancel.clicked() {
                Some(EditorAction::Cancel)
            } else {
                None
            }
        })
        .inner
    }
}

impl Workspace {
    pub(in crate::egui_preview) fn poll_saved_sessions(&mut self, ctx: &egui::Context) {
        let Some(completion) = self
            .saved_sessions
            .poll(&mut self.sidebar, &mut self.views, ctx)
        else {
            return;
        };
        if let Some(id) = completion.editor {
            self.close(id);
        }
        if let Some(profile) = completion.connect {
            if self.can_open_tab() {
                self.open_profile(ctx, profile);
            } else {
                self.saved_sessions.show_connection_limit(ctx);
            }
        }
    }

    pub(in crate::egui_preview) fn manage_saved_session(
        &mut self,
        ctx: &egui::Context,
        action: Management,
    ) {
        let target = match action {
            Management::NewServer(group) => Target::New(group),
            Management::EditServer(id) => Target::Edit(id),
            action => {
                self.saved_sessions.activate(
                    action,
                    &self.sidebar,
                    ctx,
                    &self.runtime,
                    &self.credential_access,
                );
                return;
            }
        };
        if self.workspace_files.active() || self.settings_dialog_open() {
            return;
        }
        if let Some(tab) = self
            .views
            .iter()
            .find(|tab| matches!(&tab.view, TabView::ProfileEditor(view) if view.target == target))
        {
            self.select(tab.id);
        } else {
            let editor = match &target {
                Target::New(group) => ProfileEditor::new(group.clone()),
                Target::Edit(id) => {
                    let Some(profile) = self.sidebar.profile(*id) else {
                        return;
                    };
                    ProfileEditor::edit(profile)
                }
            };
            self.add_tab(
                TabView::ProfileEditor(Box::new(ProfileTab::new(target, editor))),
                None,
                None,
            );
        }
        ctx.request_repaint();
    }

    pub(in crate::egui_preview) fn profile_editor_action(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        action: EditorAction,
    ) {
        if matches!(action, EditorAction::Cancel) {
            self.close(id);
            return;
        }
        if self.saved_sessions.dialog_open()
            || self.settings_save_in_progress()
            || self.workspace_files.active()
        {
            return;
        }
        let Some(TabView::ProfileEditor(view)) = self
            .views
            .iter_mut()
            .find(|tab| tab.id == id)
            .map(|tab| &mut tab.view)
        else {
            return;
        };
        let operation = match action {
            EditorAction::Confirm { connect } => match view.editor.profile() {
                Ok(profile) => Operation::SaveServer {
                    expected: view.editor.expected.clone(),
                    profile: Box::new(profile),
                    password: view.editor.take_password(),
                    connect,
                },
                Err(error) => {
                    view.set_error(format!("{error:#}"));
                    return;
                }
            },
            EditorAction::DiscoverSerial => Operation::DiscoverSerial,
            EditorAction::Cancel => return,
        };
        view.error = None;
        self.saved_sessions.submit_with_progress(
            operation,
            Progress::Editor(id),
            ctx,
            &self.runtime,
            &self.credential_access,
        );
    }
}

#[cfg(test)]
mod tests;
