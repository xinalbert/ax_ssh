//! Sidebar commands for saved profiles and groups.

use std::{path::PathBuf, sync::Arc};

use anyhow::{Context, Result, ensure};
use axssh_config::config::{
    ConfigStore, OpenSshImport, SessionProfile, SessionStore, read_openssh_import,
};
use axssh_config::credentials::CredentialStore;
use axssh_transport::serial::{SerialPortDescriptor, discover_serial_ports};
use eframe::egui;
use tokio::runtime::Handle;
use tokio::sync::{Semaphore, oneshot};
use uuid::Uuid;
use zeroize::Zeroizing;

use super::controls::{self, DialogAction};
use super::sidebar::{Management, Sidebar};
use super::system_detection::Detection;
use super::{Tab, TabView};
use crate::credential_tasks::{
    PasswordChange, remove_password, vault_password_for_save, write_password,
};
use crate::session_transfer::{
    MAX_SESSION_TRANSFER_BYTES, SessionImportMode, duplicate_group, duplicate_profile,
    export_session_group, export_session_profile, import_session_transfer_into_store,
    unique_imported_session_name,
};

mod editor;
mod openssh;
mod profile_tab;

pub(super) use profile_tab::{EditorAvailability, ProfileTab};

pub(super) struct SavedSessions {
    config: ConfigStore,
    dialog: Option<Dialog>,
    openssh: Option<openssh::Dialog>,
    error: Option<String>,
    pending: Option<Pending>,
    importing_clipboard: bool,
    focus_name: bool,
}

struct Pending {
    result: oneshot::Receiver<Result<Outcome>>,
    progress: Progress,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Progress {
    Dialog,
    Background,
    Editor(u64),
}

pub(super) struct SaveCompletion {
    pub(super) editor: Option<u64>,
    pub(super) connect: Option<SessionProfile>,
}

enum Dialog {
    Group {
        previous: Option<String>,
        name: String,
    },
    DeleteGroup(String),
    DeleteServer {
        profile: Box<SessionProfile>,
        credential_cleanup_failed: bool,
    },
}

pub(super) enum EditorAction {
    Confirm { connect: bool },
    Cancel,
    DiscoverSerial,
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
        password: Option<Zeroizing<String>>,
        connect: bool,
    },
    RemoveServer {
        expected: Box<SessionProfile>,
        preserve_credentials: bool,
    },
    CopyGroup(String),
    CopyServer(Uuid),
    ImportClipboard(String),
    PreviewOpenSsh(PathBuf),
    ImportOpenSsh(Arc<OpenSshImport>),
    SaveForwarding(super::forwarding::Change),
    SaveSystems(Vec<Detection>),
    DiscoverSerial,
}

enum Outcome {
    Updated {
        sidebar: Box<Sidebar>,
        connect: Option<Uuid>,
    },
    DeleteCredentialCleanupFailed,
    Clipboard(String),
    SystemsSaved(Option<Box<Sidebar>>),
    SerialPorts(Vec<SerialPortDescriptor>),
    InvalidImport,
    OpenSshPreview(OpenSshImport),
    OpenSshImported {
        sidebar: Box<Sidebar>,
        count: usize,
    },
}

impl SavedSessions {
    pub(super) fn new(config: ConfigStore) -> Self {
        Self {
            config,
            dialog: None,
            openssh: None,
            error: None,
            pending: None,
            importing_clipboard: false,
            focus_name: false,
        }
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.dialog.is_some()
            || self.openssh.is_some()
            || self.pending.is_some()
            || self.importing_clipboard
            || self.error.is_some()
    }

    pub(super) fn request_import(&mut self, ctx: &egui::Context) {
        if ctx.input(|input| input.viewport().visible() == Some(false)) {
            return;
        }
        self.importing_clipboard = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        ctx.request_repaint();
    }

    pub(super) fn open_openssh_import(&mut self, ctx: &egui::Context) {
        if !self.dialog_open() {
            self.openssh = Some(openssh::Dialog::new());
            ctx.request_repaint();
        }
    }

    pub(super) fn receive_openssh_drop(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let Some(dialog) = &mut self.openssh else {
            return;
        };
        if input.dropped_files.is_empty() {
            return;
        }
        let files = std::mem::take(&mut input.dropped_files);
        if self.pending.is_none()
            && let openssh::Dialog::Select(selection) = dialog
        {
            if let [file] = files.as_slice() {
                selection.select_file(file.path().to_owned());
                self.error = None;
            } else {
                self.error = Some(
                    super::i18n::Localizer::current(ctx)
                        .text("openssh-drop-one")
                        .into_owned(),
                );
            }
        }
    }

    pub(super) fn receive_import_paste(
        &mut self,
        input: &mut egui::RawInput,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
    ) {
        if !std::mem::take(&mut self.importing_clipboard) {
            return;
        }
        // eframe puts the requested paste in the next batch for this viewport.
        // Take it before terminal and text-field input routing.
        let paste = input
            .events
            .extract_if(.., |event| matches!(event, egui::Event::Paste(_)))
            .next();
        match paste {
            Some(egui::Event::Paste(text)) if text.len() <= MAX_SESSION_TRANSFER_BYTES => {
                self.submit(
                    Operation::ImportClipboard(text),
                    ctx,
                    runtime,
                    credential_access,
                );
            }
            paste => {
                let message = if paste.is_some() {
                    "saved-import-too-large"
                } else {
                    "saved-import-empty"
                };
                self.error = Some(
                    super::i18n::Localizer::current(ctx)
                        .text(message)
                        .into_owned(),
                );
            }
        }
    }

    pub(super) fn activate(
        &mut self,
        action: Management,
        sidebar: &Sidebar,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
    ) {
        if self.pending.is_some() || self.openssh.is_some() {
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
            Management::NewServer(_) | Management::EditServer(_) => return,
            Management::DeleteServer(id) => {
                let Some(profile) = sidebar.profile(id) else {
                    return;
                };
                Dialog::DeleteServer {
                    profile: Box::new(profile.clone()),
                    credential_cleanup_failed: false,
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

    pub(super) fn save_forwarding(
        &mut self,
        change: super::forwarding::Change,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
    ) {
        if !self.dialog_open() {
            self.submit(
                Operation::SaveForwarding(change),
                ctx,
                runtime,
                credential_access,
            );
        }
    }

    pub(super) fn save_systems(
        &mut self,
        detections: Vec<Detection>,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
    ) {
        self.submit(
            Operation::SaveSystems(detections),
            ctx,
            runtime,
            credential_access,
        );
    }

    fn submit(
        &mut self,
        operation: Operation,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
    ) {
        let progress = if matches!(operation, Operation::SaveSystems(_)) {
            Progress::Background
        } else {
            Progress::Dialog
        };
        self.submit_with_progress(operation, progress, ctx, runtime, credential_access);
    }

    fn submit_with_progress(
        &mut self,
        operation: Operation,
        progress: Progress,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
    ) {
        let config = self.config.clone();
        let ctx = ctx.clone();
        let access = operation
            .touches_credentials()
            .then(|| credential_access.clone());
        let (send, receive) = oneshot::channel();
        self.pending = Some(Pending {
            result: receive,
            progress,
        });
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

    pub(super) fn editor_busy(&self, id: u64) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.progress == Progress::Editor(id))
    }

    pub(super) fn poll(
        &mut self,
        sidebar: &mut Sidebar,
        tabs: &mut [Tab],
        ctx: &egui::Context,
    ) -> Option<SaveCompletion> {
        let pending = self.pending.as_mut()?;
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(oneshot::error::TryRecvError::Empty) => return None,
            Err(error) => Err(error).context("saved-session operation ended early"),
        };
        let editor = match pending.progress {
            Progress::Editor(id) => Some(id),
            _ => None,
        };
        let editor_view = editor.and_then(|id| {
            tabs.iter_mut().find_map(|tab| match &mut tab.view {
                TabView::ProfileEditor(view) if tab.id == id => Some(view.as_mut()),
                _ => None,
            })
        });
        self.pending = None;
        match result {
            Ok(Outcome::OpenSshPreview(preview)) => {
                if let Some(openssh::Dialog::Select(selection)) = &mut self.openssh {
                    selection.preview = Some(Arc::new(preview));
                }
            }
            Ok(Outcome::OpenSshImported {
                sidebar: updated,
                count,
            }) => {
                sidebar.replace_profiles(*updated, ctx);
                self.openssh = Some(openssh::Dialog::Imported(count));
            }
            Ok(Outcome::SystemsSaved(updated)) => {
                if let Some(updated) = updated {
                    sidebar.replace_profiles(*updated, ctx);
                    for viewport in
                        ctx.input(|input| input.raw.viewports.keys().copied().collect::<Vec<_>>())
                    {
                        ctx.request_repaint_of(viewport);
                    }
                }
            }
            Ok(Outcome::SerialPorts(ports)) => {
                if let Some(editor) = editor_view {
                    editor.set_serial_ports(ctx, ports);
                }
            }
            Ok(Outcome::Clipboard(text)) => {
                self.dialog = None;
                ctx.copy_text(text);
            }
            Ok(Outcome::Updated {
                sidebar: updated,
                connect,
            }) => {
                self.dialog = None;
                sidebar.replace_profiles(*updated, ctx);
                return Some(SaveCompletion {
                    editor,
                    connect: connect.and_then(|id| sidebar.profile(id).cloned()),
                });
            }
            Ok(Outcome::DeleteCredentialCleanupFailed) => {
                if let Some(Dialog::DeleteServer {
                    credential_cleanup_failed,
                    ..
                }) = &mut self.dialog
                {
                    *credential_cleanup_failed = true;
                }
            }
            Ok(Outcome::InvalidImport) => {
                self.dialog = None;
                self.error = Some(
                    super::i18n::Localizer::current(ctx)
                        .text("saved-import-invalid")
                        .into_owned(),
                );
            }
            Err(error) => {
                if let Some(editor) = editor_view {
                    editor.set_error(format!("{error:#}"));
                } else {
                    self.error = Some(format!("{error:#}"));
                }
            }
        }
        None
    }

    pub(super) fn show_connection_limit(&mut self, ctx: &egui::Context) {
        self.error = Some(
            super::i18n::Localizer::current(ctx)
                .text("sidebar-tab-limit")
                .into_owned(),
        );
    }

    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        runtime: &Handle,
        credential_access: &Arc<Semaphore>,
    ) {
        let locale = super::i18n::Localizer::current(ctx);
        let backdrop = egui::Color32::from_black_alpha(100);
        let id = egui::Id::new("saved-session-dialog");
        if let Some(pending) = &self.pending {
            if pending.progress == Progress::Background {
                return;
            }
            if ctx.input(|input| input.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            if matches!(pending.progress, Progress::Editor(_)) {
                return;
            }
            let (title, message) = match &self.openssh {
                Some(openssh::Dialog::Select(selection)) => (
                    "openssh-title",
                    if selection.preview.is_some() {
                        "saved-applying"
                    } else {
                        "openssh-reading"
                    },
                ),
                _ => (
                    self.dialog
                        .as_ref()
                        .map_or("saved-sessions", Dialog::title_message),
                    "saved-applying",
                ),
            };
            controls::dialog(ctx, id, locale.text(title), backdrop, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(locale.text(message));
                });
            });
            return;
        }
        if let Some(dialog) = &mut self.openssh {
            match dialog.show(ctx, &mut self.error, backdrop) {
                Some(openssh::Action::Preview(path)) => {
                    self.submit(
                        Operation::PreviewOpenSsh(path),
                        ctx,
                        runtime,
                        credential_access,
                    );
                }
                Some(openssh::Action::Import(preview)) => {
                    self.submit(
                        Operation::ImportOpenSsh(preview),
                        ctx,
                        runtime,
                        credential_access,
                    );
                }
                Some(openssh::Action::Close) => self.cancel(),
                None => {}
            }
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
        let mut profile_only = None;
        let response = controls::dialog(
            ctx,
            id,
            locale.text(dialog.title_message()),
            backdrop,
            |ui| {
                dialog.fields(ui, focus_name);
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                if let Dialog::DeleteServer {
                    profile,
                    credential_cleanup_failed: true,
                } = dialog
                    && ui
                        .button(locale.text("saved-delete-profile-only"))
                        .clicked()
                {
                    profile_only = Some(Operation::RemoveServer {
                        expected: profile.clone(),
                        preserve_credentials: true,
                    });
                }
                controls::dialog_actions(ui, &locale.text(dialog.confirm_message()), true)
            },
        );
        if let Some(operation) = profile_only {
            self.submit(operation, ctx, runtime, credential_access);
            return;
        }
        match response.inner {
            Some(DialogAction::Confirm) => {
                let operation = dialog.operation();
                self.submit(operation, ctx, runtime, credential_access);
            }
            Some(DialogAction::Cancel) => self.cancel(),
            None if response.should_close() => self.cancel(),
            None => {}
        }
    }

    fn cancel(&mut self) {
        self.dialog = None;
        self.openssh = None;
        self.error = None;
    }
}

impl Dialog {
    fn title_message(&self) -> &'static str {
        match self {
            Self::Group { previous: None, .. } => "shortcut-new-group",
            Self::Group { .. } => "sidebar-rename-group",
            Self::DeleteGroup(_) => "sidebar-delete-group",
            Self::DeleteServer { .. } => "sidebar-delete-server",
        }
    }

    fn confirm_message(&self) -> &'static str {
        match self {
            Self::DeleteGroup(_) | Self::DeleteServer { .. } => "saved-delete",
            _ => "settings-save",
        }
    }

    fn fields(&mut self, ui: &mut egui::Ui, focus_name: bool) {
        let locale = super::i18n::Localizer::current(ui.ctx());
        match self {
            Self::Group { name, .. } => {
                let name = editor::field(ui, &locale.text("saved-group-name"), name, 64);
                if focus_name {
                    name.request_focus();
                }
            }
            Self::DeleteGroup(name) => {
                ui.label(locale.with(
                    "saved-delete-group-confirm",
                    [("name", name.as_str().into())],
                ));
            }
            Self::DeleteServer {
                profile,
                credential_cleanup_failed,
            } => {
                ui.label(locale.with(
                    "saved-delete-server-confirm",
                    [("name", profile.name.as_str().into())],
                ));
                if *credential_cleanup_failed {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        locale.text("saved-delete-password-failed"),
                    );
                } else if profile
                    .ssh()
                    .is_some_and(|ssh| ssh.credential_storage.is_some())
                {
                    ui.label(locale.text("saved-delete-password-notice"));
                }
            }
        }
    }

    fn operation(&self) -> Operation {
        match self {
            Self::Group { previous, name } => Operation::SaveGroup {
                previous: previous.clone(),
                name: name.clone(),
            },
            Self::DeleteGroup(name) => Operation::RemoveGroup(name.clone()),
            Self::DeleteServer { profile, .. } => Operation::RemoveServer {
                expected: profile.clone(),
                preserve_credentials: false,
            },
        }
    }
}

impl Operation {
    fn touches_credentials(&self) -> bool {
        matches!(
            self,
            Self::SaveServer {
                password: Some(_),
                ..
            }
        ) || self.credential_to_remove().is_some()
    }

    fn credential_to_remove(&self) -> Option<&SessionProfile> {
        let profile = match self {
            Self::RemoveServer {
                expected,
                preserve_credentials: false,
            } => expected,
            Self::SaveServer {
                expected: Some(previous),
                profile,
                ..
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
        self.execute_with_credentials(config, CredentialStore::platform)
    }

    fn execute_with_credentials(
        mut self,
        config: &ConfigStore,
        credential_store: impl FnOnce() -> Result<CredentialStore>,
    ) -> Result<Outcome> {
        if let Self::PreviewOpenSsh(path) = &self {
            return Ok(Outcome::OpenSshPreview(read_openssh_import(path)?));
        }
        if matches!(self, Self::DiscoverSerial) {
            let mut ports = discover_serial_ports()?;
            ports.truncate(256);
            return Ok(Outcome::SerialPorts(ports));
        }
        if let Self::SaveSystems(detections) = &self {
            let result = super::system_detection::save(config, detections);
            return Ok(Outcome::SystemsSaved(match result {
                Ok(updated) => updated.map(Box::new),
                Err(error) => {
                    tracing::warn!(%error, "could not save detected SSH system");
                    None
                }
            }));
        }
        let mut store = config.load().context("could not read saved sessions")?;
        let mut replacement = None;
        if let Self::SaveServer {
            expected,
            profile,
            password,
            ..
        } = &mut self
            && let Some(password) = password.take()
        {
            let previous = expected.as_deref().and_then(SessionProfile::ssh);
            let previous_storage = previous.and_then(|ssh| ssh.credential_storage);
            let previous_generated = previous.is_some_and(|ssh| ssh.credential_vault_key_saved);
            let storage = previous_storage.unwrap_or(store.settings.credential_storage);
            let (vault_password, generated) = vault_password_for_save(storage, "");
            let ssh = profile
                .ssh_mut()
                .context("Only SSH servers can save a password")?;
            ssh.credential_storage = Some(storage);
            ssh.credential_vault_key_saved = generated;
            profile.validate()?;
            replacement = Some((
                profile.id,
                password,
                vault_password,
                storage,
                generated,
                previous_storage,
                previous_generated,
            ));
        }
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
        if let Err(error) = self.modify(&mut store) {
            if matches!(self, Self::ImportClipboard(_)) {
                return Ok(Outcome::InvalidImport);
            }
            return Err(error);
        }
        let rollback =
            if let Some((id, password, vault, storage, generated, previous, previous_generated)) =
                replacement
            {
                Some(write_password(
                    credential_store()?,
                    id,
                    PasswordChange {
                        storage,
                        password: password.as_str(),
                        vault_password: Some(vault.as_str()),
                        vault_password_generated: generated,
                        previous_vault_password_generated: previous_generated,
                        previous_storage: previous,
                    },
                )?)
            } else if let Some((id, storage, generated_key)) = remove_credential {
                let removal = credential_store()
                    .and_then(|store| remove_password(store, id, storage, generated_key));
                match removal {
                    Err(error) if matches!(self, Self::RemoveServer { .. }) => {
                        tracing::warn!(%error, "could not remove credentials for saved server");
                        return Ok(Outcome::DeleteCredentialCleanupFailed);
                    }
                    result => Some(result?),
                }
            } else {
                None
            };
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
        let sidebar = Box::new(sidebar);
        Ok(match self {
            Self::ImportOpenSsh(preview) => Outcome::OpenSshImported {
                sidebar,
                count: preview.profiles.len(),
            },
            Self::SaveServer {
                profile,
                connect: true,
                ..
            } => Outcome::Updated {
                sidebar,
                connect: Some(profile.id),
            },
            _ => Outcome::Updated {
                sidebar,
                connect: None,
            },
        })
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
            Self::SaveServer {
                expected, profile, ..
            } => {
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
            Self::RemoveServer { expected, .. } => {
                ensure!(
                    find_profile(store, expected.id) == Some(expected),
                    "saved server changed before deletion"
                );
                store.remove(expected.id);
            }
            Self::ImportClipboard(text) => {
                import_session_transfer_into_store(store, text, SessionImportMode::Automatic)?;
            }
            Self::ImportOpenSsh(preview) => {
                ensure!(
                    !preview.profiles.is_empty(),
                    "no OpenSSH profiles to import"
                );
                for mut profile in preview.profiles.iter().cloned() {
                    if let Some(existing) = find_profile(store, profile.id) {
                        // A failed directory sync can be reported after the atomic replace.
                        // Keep the existing name if this exact preview batch is retried.
                        profile.name.clone_from(&existing.name);
                        ensure!(existing == &profile, "imported server changed before retry");
                        continue;
                    }
                    profile.name = unique_imported_session_name(store, &profile.name)?;
                    store.upsert(profile);
                }
            }
            Self::SaveForwarding(change) => crate::forwarding_rules::save(
                store,
                change.profile,
                change.original.as_ref(),
                change.replacement.clone(),
            )?,
            Self::CopyGroup(_)
            | Self::CopyServer(_)
            | Self::PreviewOpenSsh(_)
            | Self::DiscoverSerial
            | Self::SaveSystems(_) => {
                anyhow::bail!("read-only operation does not modify the store");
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
