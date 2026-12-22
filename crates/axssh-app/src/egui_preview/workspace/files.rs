//! Explicit workspace-file operations, independent of the automatic checkpoint.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, ensure};
use axssh_config::config::{ConfigStore, ThemePalette, WorkspaceSnapshot};
use eframe::egui::{self, Context, Id, RichText};
use tokio::sync::oneshot;

use super::{Workspace, valid_path};
use crate::egui_preview::{
    MAX_TABS, color,
    controls::{self, DialogAction},
    menu::Command,
};

#[derive(Default)]
pub(in crate::egui_preview) struct Files {
    recent: Vec<String>,
    current: Option<PathBuf>,
    dialog: Option<Dialog>,
    job: Option<oneshot::Receiver<Result<Completed>>>,
    restore: Option<WorkspaceSnapshot>,
    error: Option<String>,
}

struct Dialog {
    command: Command,
    path: String,
    focus: bool,
}

enum Operation {
    Open(PathBuf),
    Save(PathBuf, WorkspaceSnapshot),
    ClearRecent,
}

struct Completed {
    path: Option<PathBuf>,
    snapshot: Option<WorkspaceSnapshot>,
    recent: Option<Vec<String>>,
}

impl Files {
    pub(in crate::egui_preview) fn new(recent: Vec<String>) -> Self {
        Self {
            recent,
            ..Default::default()
        }
    }

    pub(in crate::egui_preview) fn active(&self) -> bool {
        self.dialog.is_some() || self.job.is_some() || self.replacing() || self.error.is_some()
    }

    pub(in crate::egui_preview) fn replacing(&self) -> bool {
        self.restore.is_some()
    }

    pub(super) fn pending_snapshot(&self) -> Option<&WorkspaceSnapshot> {
        self.restore.as_ref()
    }

    pub(in crate::egui_preview) fn has_recent(&self) -> bool {
        !self.recent.is_empty()
    }
}

impl Workspace {
    pub(in crate::egui_preview) fn workspace_file_action(
        &mut self,
        ctx: &Context,
        command: Command,
    ) {
        if command == Command::WorkspaceSave
            && let Some(path) = self.workspace_files.current.clone()
        {
            self.start_workspace_file_job(
                ctx,
                Operation::Save(path, self.capture_workspace().with_cached_text()),
            );
        } else if command == Command::WorkspaceClearRecent {
            self.start_workspace_file_job(ctx, Operation::ClearRecent);
        } else {
            self.workspace_files.dialog = Some(Dialog {
                command: if command == Command::WorkspaceSave {
                    Command::WorkspaceSaveAs
                } else {
                    command
                },
                path: String::new(),
                focus: true,
            });
        }
    }

    fn start_workspace_file_job(&mut self, ctx: &Context, operation: Operation) {
        let (send, receive) = oneshot::channel();
        self.workspace_files.job = Some(receive);
        let wake = ctx.clone();
        let config = self.config.clone();
        self.runtime.spawn_blocking(move || {
            let result = run(&config, operation);
            if send.send(result).is_ok() {
                wake.request_repaint_of(egui::ViewportId::ROOT);
            }
        });
    }

    pub(in crate::egui_preview) fn show_workspace_files(
        &mut self,
        ctx: &Context,
        palette: &ThemePalette,
    ) {
        if let Some(job) = &mut self.workspace_files.job {
            match job.try_recv() {
                Ok(result) => {
                    self.workspace_files.job = None;
                    match result {
                        Ok(completed) => self.workspace_file_completed(ctx, completed),
                        Err(error) => self.workspace_files.error = Some(format!("{error:#}")),
                    }
                }
                Err(oneshot::error::TryRecvError::Closed) => {
                    self.workspace_files.job = None;
                    self.workspace_files.error = Some(String::new());
                }
                Err(oneshot::error::TryRecvError::Empty) => {}
            }
        }
        if self.workspace_files.replacing() {
            if self.permits.available_permits() == MAX_TABS as usize {
                if let Some(snapshot) = self.workspace_files.restore.take() {
                    let placement = super::main_placement(&snapshot);
                    if let Some(placement) = placement {
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                            placement.width.max(520) as f32,
                            placement.height.max(360) as f32,
                        )));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(
                            placement.maximized,
                        ));
                    }
                    self.restore_workspace(ctx, snapshot);
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        let locale = self.locale.clone();
        let backdrop = color(&palette.overlay);
        if self.workspace_files.job.is_some() || self.workspace_files.replacing() {
            if ctx.input(|input| input.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            controls::dialog(
                ctx,
                Id::new("workspace-file-progress"),
                locale.text("workspace-working"),
                backdrop,
                |ui| {
                    ui.spinner();
                },
            );
            return;
        }
        if let Some(error) = self.workspace_files.error.as_deref() {
            let response = controls::dialog(
                ctx,
                Id::new("workspace-file-error"),
                locale.text("workspace-file-error"),
                backdrop,
                |ui| {
                    if !error.is_empty() {
                        ui.label(error);
                    }
                    ui.button(locale.text("settings-cancel")).clicked()
                },
            );
            if response.inner || response.should_close() {
                self.workspace_files.error = None;
            }
            return;
        }

        let unsaved_settings = self.settings_have_unsaved_changes();
        let Some(dialog) = self.workspace_files.dialog.as_mut() else {
            return;
        };
        let recent = &self.workspace_files.recent;
        let is_save = dialog.command == Command::WorkspaceSaveAs;
        let response = controls::dialog(
            ctx,
            Id::new("workspace-file"),
            locale.text(dialog.command.message()),
            backdrop,
            |ui| {
                if is_save {
                    ui.label(locale.text("workspace-replace-file"));
                } else {
                    ui.label(locale.text("workspace-replace-tabs"));
                    if unsaved_settings {
                        ui.label(locale.text("settings-discard-title"));
                    }
                }
                if dialog.command == Command::WorkspaceRecent {
                    for path in recent {
                        let selected = path == &dialog.path;
                        if ui
                            .add(egui::Button::selectable(selected, RichText::new(path)).truncate())
                            .on_hover_text(path)
                            .clicked()
                        {
                            dialog.path.clone_from(path);
                        }
                    }
                } else {
                    let path = ui.add(
                        controls::text_input(&mut dialog.path)
                            .hint_text(locale.text("workspace-file-path"))
                            .desired_width(f32::INFINITY),
                    );
                    if std::mem::take(&mut dialog.focus) {
                        path.request_focus();
                    }
                }
                controls::dialog_actions(
                    ui,
                    &locale.text(if is_save {
                        "workspace-save"
                    } else {
                        "workspace-open"
                    }),
                    !dialog.path.trim().is_empty() && valid_path(dialog.path.trim()),
                )
            },
        );
        if response.inner == Some(DialogAction::Confirm) {
            let path = PathBuf::from(dialog.path.trim());
            self.workspace_files.dialog = None;
            let operation = if is_save {
                Operation::Save(path, self.capture_workspace().with_cached_text())
            } else {
                Operation::Open(path)
            };
            self.start_workspace_file_job(ctx, operation);
        } else if response.inner == Some(DialogAction::Cancel) || response.should_close() {
            self.workspace_files.dialog = None;
        }
    }

    fn workspace_file_completed(&mut self, ctx: &Context, completed: Completed) {
        if let Some(recent) = completed.recent {
            self.workspace_files.recent = recent;
        }
        if let Some(path) = completed.path {
            self.workspace_files.current = Some(path);
        }
        if let Some(snapshot) = completed.snapshot {
            self.workspace_files.restore = Some(snapshot);
            self.active = None;
            for mut tab in self.views.drain(..) {
                tab.disconnect();
            }
            for window in self.detached.drain(..) {
                ctx.send_viewport_cmd_to(window.id, egui::ViewportCommand::Close);
                window.disconnect();
            }
        }
    }
}

fn run(config: &ConfigStore, operation: Operation) -> Result<Completed> {
    match operation {
        Operation::Open(path) => {
            let path = path
                .canonicalize()
                .context("Cannot resolve workspace file")?;
            ensure!(path.is_file(), "Choose a regular workspace file");
            let snapshot = ConfigStore::load_workspace_file(&path)?;
            let recent = match (|| {
                let mut store = config.load()?;
                store.record_workspace_path(&path)?;
                config.save(&store)?;
                Ok::<_, anyhow::Error>(store.recent_workspaces)
            })() {
                Ok(recent) => Some(recent),
                Err(error) => {
                    tracing::warn!(%error, "Could not update recent workspace files");
                    None
                }
            };
            Ok(Completed {
                path: Some(path),
                snapshot: Some(snapshot),
                recent,
            })
        }
        Operation::Save(path, snapshot) => {
            let path = save_path(config, &path)?;
            ConfigStore::save_workspace_file(&path, &snapshot)?;
            Ok(Completed {
                path: Some(path),
                snapshot: None,
                recent: None,
            })
        }
        Operation::ClearRecent => {
            let mut store = config.load()?;
            store.clear_workspace_paths();
            config.save(&store)?;
            Ok(Completed {
                path: None,
                snapshot: None,
                recent: Some(store.recent_workspaces),
            })
        }
    }
}

fn save_path(config: &ConfigStore, path: &Path) -> Result<PathBuf> {
    let path = if path.try_exists()? {
        path.canonicalize()
            .context("Cannot resolve workspace file")?
    } else {
        let name = path.file_name().context("Workspace filename is missing")?;
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        directory
            .canonicalize()
            .context("Cannot resolve workspace directory")?
            .join(name)
    };
    if let Some(config_dir) = config
        .path()
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
    {
        ensure!(
            !path.starts_with(config_dir),
            "Choose a path outside the private AxSSH configuration directory"
        );
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axssh_config::config::WORKSPACE_SNAPSHOT_VERSION;

    #[test]
    fn validates_files_before_recording_recent_workspaces() {
        let temp = tempfile::tempdir().unwrap();
        let private = temp.path().join("private");
        std::fs::create_dir(&private).unwrap();
        let config = ConfigStore::new(private.join("sessions.json"));
        let snapshot = WorkspaceSnapshot {
            version: WORKSPACE_SNAPSHOT_VERSION,
            ..Default::default()
        };
        let path = temp.path().join("shareable.json");
        let saved = run(&config, Operation::Save(path.clone(), snapshot.clone())).unwrap();
        assert_eq!(saved.recent, None);
        assert!(
            run(
                &config,
                Operation::Save(config.workspace_path(), snapshot.clone())
            )
            .is_err()
        );
        let loaded = run(&config, Operation::Open(path.clone())).unwrap();
        assert_eq!(loaded.snapshot, Some(snapshot));
        assert_eq!(loaded.recent.unwrap().len(), 1);

        let broken = temp.path().join("broken.json");
        std::fs::write(&broken, br#"{"version":999}"#).unwrap();
        assert!(run(&config, Operation::Open(broken)).is_err());
        assert_eq!(config.load().unwrap().recent_workspace_paths().len(), 1);
        let cleared = run(&config, Operation::ClearRecent).unwrap();
        assert_eq!(cleared.recent, Some(Vec::new()));
        assert!(path.is_file());
    }
}
