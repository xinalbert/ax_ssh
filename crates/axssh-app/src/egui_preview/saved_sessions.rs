//! Sidebar commands for saved profiles and groups.

use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use axssh_config::config::{ConfigStore, SessionProfile, SessionStore};
use axssh_config::credentials::CredentialStore;
use eframe::egui;
use tokio::runtime::Handle;
use tokio::sync::{Semaphore, oneshot};
use uuid::Uuid;

use super::controls::{self, DialogAction};
use super::sidebar::{Management, Sidebar};
use crate::credential_tasks::remove_password;
use crate::session_transfer::{
    duplicate_group, duplicate_profile, export_session_group, export_session_profile,
};

mod editor;

use editor::ProfileEditor;

pub(super) struct SavedSessions {
    config: ConfigStore,
    dialog: Option<Dialog>,
    error: Option<String>,
    pending: Option<oneshot::Receiver<Result<Outcome>>>,
    focus_name: bool,
}

enum Dialog {
    Group {
        previous: Option<String>,
        name: String,
    },
    DeleteGroup(String),
    Server(Box<ProfileEditor>),
    DeleteServer(Box<SessionProfile>),
}

enum Operation {
    SaveGroup {
        previous: Option<String>,
        name: String,
    },
    RemoveGroup(String),
    DuplicateGroup(String),
    DuplicateServer(Uuid),
    SaveServer {
        expected: Option<Box<SessionProfile>>,
        profile: Box<SessionProfile>,
    },
    RemoveServer(Box<SessionProfile>),
    CopyGroup(String),
    CopyServer(Uuid),
}

enum Outcome {
    Updated(Box<Sidebar>),
    Clipboard(String),
}

impl SavedSessions {
    pub(super) fn new(config: ConfigStore) -> Self {
        Self {
            config,
            dialog: None,
            error: None,
            pending: None,
            focus_name: false,
        }
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.dialog.is_some() || self.pending.is_some() || self.error.is_some()
    }

    pub(super) fn activate(
        &mut self,
        action: Management,
        sidebar: &Sidebar,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
    ) {
        if self.pending.is_some() {
            return;
        }
        self.error = None;
        self.dialog = Some(match action {
            Management::NewGroup => Dialog::Group {
                previous: None,
                name: String::new(),
            },
            Management::RenameGroup(name) => Dialog::Group {
                previous: Some(name.clone()),
                name,
            },
            Management::DeleteGroup(name) => Dialog::DeleteGroup(name),
            Management::NewServer(group) => Dialog::Server(Box::new(ProfileEditor::new(group))),
            Management::EditServer(id) | Management::DeleteServer(id) => {
                let Some(profile) = sidebar.profile(id) else {
                    return;
                };
                if matches!(action, Management::EditServer(_)) {
                    Dialog::Server(Box::new(ProfileEditor::edit(profile)))
                } else {
                    Dialog::DeleteServer(Box::new(profile.clone()))
                }
            }
            Management::CopyGroup(name) => {
                return self.submit(Operation::CopyGroup(name), ctx, runtime, credential_access);
            }
            Management::CopyServer(id) => {
                return self.submit(Operation::CopyServer(id), ctx, runtime, credential_access);
            }
            Management::DuplicateGroup(name) => {
                return self.submit(
                    Operation::DuplicateGroup(name),
                    ctx,
                    runtime,
                    credential_access,
                );
            }
            Management::DuplicateServer(id) => {
                return self.submit(
                    Operation::DuplicateServer(id),
                    ctx,
                    runtime,
                    credential_access,
                );
            }
        });
        self.focus_name = true;
    }

    fn submit(
        &mut self,
        operation: Operation,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
    ) {
        let config = self.config.clone();
        let ctx = ctx.clone();
        let access = operation
            .credential_to_remove()
            .map(|_| credential_access.clone());
        let (send, receive) = oneshot::channel();
        self.pending = Some(receive);
        self.error = None;
        runtime.spawn(async move {
            let result = async {
                let guard = match access {
                    Some(access) => Some(
                        access
                            .acquire_owned()
                            .await
                            .context("credential access ended")?,
                    ),
                    None => None,
                };
                tokio::task::spawn_blocking(move || {
                    let _guard = guard;
                    operation.execute(&config)
                })
                .await
                .context("saved-session worker stopped")?
            }
            .await;
            match send.send(result) {
                Ok(()) => ctx.request_repaint(),
                Err(Err(error)) => {
                    tracing::warn!(%error, "saved-session operation failed after the window closed")
                }
                Err(Ok(_)) => {}
            }
        });
    }

    pub(super) fn poll(&mut self, sidebar: &mut Sidebar, ctx: &egui::Context) {
        let Some(pending) = &mut self.pending else {
            return;
        };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(oneshot::error::TryRecvError::Empty) => return,
            Err(error) => Err(error).context("saved-session operation ended early"),
        };
        self.pending = None;
        match result {
            Ok(outcome) => {
                self.dialog = None;
                match outcome {
                    Outcome::Clipboard(text) => ctx.copy_text(text),
                    Outcome::Updated(updated) => sidebar.replace_profiles(*updated, ctx),
                }
            }
            Err(error) => self.error = Some(format!("{error:#}")),
        }
    }

    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
        sidebar: &Sidebar,
    ) {
        let locale = super::i18n::Localizer::current(ctx);
        let backdrop = egui::Color32::from_black_alpha(100);
        let id = egui::Id::new("saved-session-dialog");
        if self.pending.is_some() {
            if ctx.input(|input| input.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            controls::dialog(ctx, id, locale.text("saved-sessions"), backdrop, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(locale.text("saved-applying"));
                });
            });
            return;
        }
        if self.dialog.is_none() {
            if let Some(error) = &self.error {
                let response =
                    controls::dialog(ctx, id, locale.text("saved-sessions"), backdrop, |ui| {
                        ui.label(error);
                        ui.button(locale.text("action-close")).clicked()
                    });
                if response.inner || response.should_close() {
                    self.error = None;
                }
            }
            return;
        }
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let focus_name = std::mem::take(&mut self.focus_name);
        let response = controls::dialog(
            ctx,
            id,
            locale.text(dialog.title_message()),
            backdrop,
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 136.0).max(72.0))
                    .show(ui, |ui| {
                        dialog.fields(ui, sidebar, focus_name);
                        if let Some(error) = &self.error {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                    });
                controls::dialog_actions(ui, &locale.text(dialog.confirm_message()), true)
            },
        );
        match response.inner {
            Some(DialogAction::Confirm) => match dialog.operation() {
                Ok(operation) => self.submit(operation, ctx, runtime, credential_access),
                Err(error) => self.error = Some(error.to_string()),
            },
            Some(DialogAction::Cancel) => self.cancel(),
            None if response.should_close() => self.cancel(),
            None => {}
        }
    }

    fn cancel(&mut self) {
        self.dialog = None;
        self.error = None;
    }
}

impl Dialog {
    fn title_message(&self) -> &'static str {
        match self {
            Self::Group { previous: None, .. } => "shortcut-new-group",
            Self::Group { .. } => "sidebar-rename-group",
            Self::DeleteGroup(_) => "sidebar-delete-group",
            Self::Server(editor) if editor.expected.is_none() => "shortcut-new-server",
            Self::Server(_) => "sidebar-edit-server",
            Self::DeleteServer(_) => "sidebar-delete-server",
        }
    }

    fn confirm_message(&self) -> &'static str {
        match self {
            Self::DeleteGroup(_) | Self::DeleteServer(_) => "saved-delete",
            _ => "settings-save",
        }
    }

    fn fields(&mut self, ui: &mut egui::Ui, sidebar: &Sidebar, focus_name: bool) {
        let locale = super::i18n::Localizer::current(ui.ctx());
        match self {
            Self::Group { name, .. } => {
                let name = editor::field(ui, &locale.text("saved-group-name"), name, 64);
                if focus_name {
                    name.request_focus();
                }
            }
            Self::Server(editor) => editor.fields(ui, sidebar, focus_name),
            Self::DeleteGroup(name) => {
                ui.label(locale.with(
                    "saved-delete-group-confirm",
                    [("name", name.as_str().into())],
                ));
            }
            Self::DeleteServer(profile) => {
                ui.label(locale.with(
                    "saved-delete-server-confirm",
                    [("name", profile.name.as_str().into())],
                ));
                if profile
                    .ssh()
                    .is_some_and(|ssh| ssh.credential_storage.is_some())
                {
                    ui.label(locale.text("saved-delete-password-notice"));
                }
            }
        }
    }

    fn operation(&self) -> Result<Operation> {
        Ok(match self {
            Self::Group { previous, name } => Operation::SaveGroup {
                previous: previous.clone(),
                name: name.clone(),
            },
            Self::DeleteGroup(name) => Operation::RemoveGroup(name.clone()),
            Self::Server(editor) => Operation::SaveServer {
                expected: editor.expected.clone(),
                profile: Box::new(editor.profile()?),
            },
            Self::DeleteServer(profile) => Operation::RemoveServer(profile.clone()),
        })
    }
}

impl Operation {
    fn credential_to_remove(&self) -> Option<&SessionProfile> {
        let profile = match self {
            Self::RemoveServer(profile) => profile,
            Self::SaveServer {
                expected: Some(previous),
                profile,
            } if profile
                .ssh()
                .is_some_and(|ssh| ssh.credential_storage.is_none()) =>
            {
                previous
            }
            _ => return None,
        };
        profile.ssh()?.credential_storage?;
        Some(profile)
    }

    fn execute(self, config: &ConfigStore) -> Result<Outcome> {
        let mut store = config.load().context("could not read saved sessions")?;
        let remove_credential = self.credential_to_remove().and_then(|profile| {
            let ssh = profile.ssh()?;
            Some((
                profile.id,
                ssh.credential_storage?,
                ssh.credential_vault_key_saved,
            ))
        });
        match &self {
            Self::CopyGroup(name) => {
                return Ok(Outcome::Clipboard(export_session_group(&store, name)?));
            }
            Self::CopyServer(id) => {
                return Ok(Outcome::Clipboard(export_session_profile(&store, *id)?));
            }
            _ => {}
        }
        self.modify(&mut store)?;
        let rollback = remove_credential
            .map(|(id, storage, generated_key)| {
                remove_password(CredentialStore::platform()?, id, storage, generated_key)
            })
            .transpose()?;
        let save = (|| {
            if rollback.is_some() {
                // Native credential approval can block while another frontend saves.
                store = config.load().context("could not reload saved sessions")?;
                self.modify(&mut store)?;
            }
            config.save(&store).context("could not save sessions")
        })();
        if let Err(save_error) = save {
            if let Some(rollback) = rollback
                && let Err(restore_error) = rollback.restore_blocking()
            {
                return Err(save_error).context(format!(
                    "could not save sessions or restore the saved password: {restore_error}"
                ));
            }
            return Err(save_error);
        }
        let mut sidebar = Sidebar::new(&store);
        sidebar.load_icons();
        Ok(Outcome::Updated(Box::new(sidebar)))
    }

    fn modify(&self, store: &mut SessionStore) -> Result<()> {
        match self {
            Self::SaveGroup {
                previous: Some(previous),
                name,
            } => {
                ensure!(store.rename_group(previous, name)?, "group was not changed");
            }
            Self::SaveGroup {
                previous: None,
                name,
            } => {
                ensure!(store.add_group(name)?, "group already exists");
            }
            Self::RemoveGroup(name) => {
                ensure!(store.remove_group(name), "group no longer exists");
            }
            Self::DuplicateGroup(name) => {
                duplicate_group(store, name)?;
            }
            Self::DuplicateServer(id) => {
                let source = find_profile(store, *id)
                    .context("server no longer exists")?
                    .clone();
                duplicate_profile(store, &source, &source.group_name)?;
            }
            Self::SaveServer { expected, profile } => {
                ensure!(
                    find_profile(store, profile.id) == expected.as_deref(),
                    "saved server changed since this editor was opened"
                );
                ensure!(
                    profile.group_name.is_empty() || store.groups.contains(&profile.group_name),
                    "the selected group no longer exists"
                );
                store.upsert(profile.as_ref().clone());
            }
            Self::RemoveServer(expected) => {
                ensure!(
                    find_profile(store, expected.id) == Some(expected),
                    "saved server changed before deletion"
                );
                store.remove(expected.id);
            }
            Self::CopyGroup(_) | Self::CopyServer(_) => {
                anyhow::bail!("copying a saved session does not modify the store");
            }
        }
        Ok(())
    }
}

fn find_profile(store: &SessionStore, id: Uuid) -> Option<&SessionProfile> {
    store.sessions.iter().find(|profile| profile.id == id)
}

#[cfg(test)]
mod tests;
