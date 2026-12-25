use crate::egui_preview::i18n::Localizer;
use axssh_config::config::SessionProfile;
use eframe::egui::{self, Response};
use uuid::Uuid;

use super::{Action, Kind, row_menu};
use crate::session_groups::profile_endpoint;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::egui_preview) enum Management {
    NewGroup,
    NewServer(String),
    CopyGroup(String),
    DuplicateGroup(String),
    RenameGroup(String),
    DeleteGroup(String),
    CopyServer(Uuid),
    DuplicateServer(Uuid),
    EditServer(Uuid),
    DeleteServer(Uuid),
}

pub(super) fn background(response: &Response, action: &mut Option<Action>) {
    super::context_menu(response, response.rect.left_top()).show(|ui| {
        item(ui, "shortcut-new-group", action, || Management::NewGroup);
        item(ui, "sidebar-new-server", action, || {
            Management::NewServer(String::new())
        });
    });
}

pub(super) fn group(response: &Response, group: &str, action: &mut Option<Action>) {
    row_menu(response).show(|ui| {
        item(ui, "sidebar-add-server", action, || {
            Management::NewServer(group.into())
        });
        if !group.is_empty() {
            ui.separator();
            item(ui, "sidebar-copy-group", action, || {
                Management::CopyGroup(group.into())
            });
            item(ui, "sidebar-duplicate-group", action, || {
                Management::DuplicateGroup(group.into())
            });
            item(ui, "sidebar-rename-group", action, || {
                Management::RenameGroup(group.into())
            });
            item(ui, "sidebar-delete-group", action, || {
                Management::DeleteGroup(group.into())
            });
        }
    });
}

pub(super) fn server(
    response: &Response,
    profile: &SessionProfile,
    can_connect: bool,
    action: &mut Option<Action>,
) -> bool {
    let mut copied_address = false;
    let id = profile.id;
    row_menu(response).show(|ui| {
        for (label, kind) in [
            ("action-connect", Kind::Terminal),
            ("sidebar-open-sftp", Kind::Sftp),
        ] {
            if matches!(kind, Kind::Sftp) && profile.ssh().is_none() {
                continue;
            }
            if ui
                .add_enabled(
                    can_connect,
                    egui::Button::new(Localizer::current(ui.ctx()).text(label)),
                )
                .clicked()
            {
                *action = Some(Action::Connect(id, kind));
                ui.close();
            }
        }
        ui.separator();
        if ui
            .button(Localizer::current(ui.ctx()).text("sidebar-copy-address"))
            .clicked()
        {
            ui.ctx().copy_text(profile_endpoint(profile));
            copied_address = true;
            ui.close();
        }
        item(ui, "sidebar-copy-server", action, || {
            Management::CopyServer(id)
        });
        item(ui, "sidebar-duplicate", action, || {
            Management::DuplicateServer(id)
        });
        item(ui, "sidebar-edit-server", action, || {
            Management::EditServer(id)
        });
        item(ui, "sidebar-delete-server", action, || {
            Management::DeleteServer(id)
        });
    });
    copied_address
}

fn item(
    ui: &mut egui::Ui,
    label: &str,
    action: &mut Option<Action>,
    intent: impl FnOnce() -> Management,
) {
    if ui
        .button(Localizer::current(ui.ctx()).text(label))
        .clicked()
    {
        *action = Some(Action::Manage(intent()));
        ui.close();
    }
}
