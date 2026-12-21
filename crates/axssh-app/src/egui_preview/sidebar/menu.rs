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
        item(ui, "New Group", action, || Management::NewGroup);
        item(ui, "New Server", action, || {
            Management::NewServer(String::new())
        });
    });
}

pub(super) fn group(response: &Response, group: &str, action: &mut Option<Action>) {
    row_menu(response).show(|ui| {
        item(ui, "Add Server", action, || {
            Management::NewServer(group.into())
        });
        if !group.is_empty() {
            ui.separator();
            item(ui, "Copy Group", action, || {
                Management::CopyGroup(group.into())
            });
            item(ui, "Duplicate Group", action, || {
                Management::DuplicateGroup(group.into())
            });
            item(ui, "Rename Group", action, || {
                Management::RenameGroup(group.into())
            });
            item(ui, "Delete Group", action, || {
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
        for (label, kind) in [("Connect", Kind::Ssh), ("Open SFTP", Kind::Sftp)] {
            if ui
                .add_enabled(can_connect, egui::Button::new(label))
                .clicked()
            {
                *action = Some(Action::Connect(id, kind));
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Copy Address").clicked() {
            ui.ctx().copy_text(profile_endpoint(profile));
            copied_address = true;
            ui.close();
        }
        item(ui, "Copy Server", action, || Management::CopyServer(id));
        item(ui, "Duplicate", action, || Management::DuplicateServer(id));
        item(ui, "Edit Server", action, || Management::EditServer(id));
        item(ui, "Delete Server", action, || Management::DeleteServer(id));
    });
    copied_address
}

fn item(
    ui: &mut egui::Ui,
    label: &str,
    action: &mut Option<Action>,
    intent: impl FnOnce() -> Management,
) {
    if ui.button(label).clicked() {
        *action = Some(Action::Manage(intent()));
        ui.close();
    }
}
