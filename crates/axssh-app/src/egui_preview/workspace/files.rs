//! Explicit workspace-file operations, independent of the automatic checkpoint.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, ensure};
use axssh_config::config::{ConfigStore, SessionStore, ThemePalette, WorkspaceSnapshot};
use eframe::egui::{self, Context, Id};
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
    Open { path: PathBuf, recent: bool },
    Save(PathBuf, WorkspaceSnapshot),
    ClearRecent,
}

#[derive(Default)]
struct Completed {
    path: Option<PathBuf>,
    snapshot: Option<WorkspaceSnapshot>,
    recent: Option<Vec<String>>,
    error: Option<anyhow::Error>,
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

    pub(in crate::egui_preview) fn recent_paths(&self) -> &[String] {
        &self.recent
    }
}

impl Workspace {
    pub(in crate::egui_preview) fn open_recent_workspace(&mut self, path: String) {
        if self.workspace_files.recent.contains(&path) {
            self.workspace_files.dialog = Some(Dialog {
                command: Command::WorkspaceRecent,
                path,
                focus: false,
            });
        }
    }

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
        let is_save = dialog.command == Command::WorkspaceSaveAs;
        let is_recent = dialog.command == Command::WorkspaceRecent;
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
                if is_recent {
                    egui::ScrollArea::vertical()
                        .max_height(120.0)
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(dialog.path.as_str()).wrap());
                        });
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
                let path = if is_recent {
                    &dialog.path
                } else {
                    dialog.path.trim()
                };
                controls::dialog_actions(
                    ui,
                    &locale.text(if is_save {
                        "workspace-save"
                    } else {
                        "workspace-open"
                    }),
                    !path.is_empty() && valid_path(path),
                )
            },
        );
        if response.inner == Some(DialogAction::Confirm) {
            let path = PathBuf::from(if is_recent {
                &dialog.path
            } else {
                dialog.path.trim()
            });
            self.workspace_files.dialog = None;
            let operation = if is_save {
                Operation::Save(path, self.capture_workspace().with_cached_text())
            } else {
                Operation::Open {
                    path,
                    recent: is_recent,
                }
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
        if let Some(error) = completed.error {
            self.workspace_files.error = Some(format!("{error:#}"));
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
        Operation::Open { path, recent } => open(config, &path, recent),
        Operation::Save(path, snapshot) => {
            let path = save_path(config, &path)?;
            ConfigStore::save_workspace_file(&path, &snapshot)?;
            Ok(Completed {
                path: Some(path),
                ..Default::default()
            })
        }
        Operation::ClearRecent => Ok(Completed {
            recent: Some(update_recent(config, |store| {
                store.clear_workspace_paths();
                Ok(())
            })?),
            ..Default::default()
        }),
    }
}

fn open(config: &ConfigStore, path: &Path, from_recent: bool) -> Result<Completed> {
    let loaded = (|| {
        let path = path
            .canonicalize()
            .context("Cannot resolve workspace file")?;
        ensure!(path.is_file(), "Choose a regular workspace file");
        let snapshot = ConfigStore::load_workspace_file(&path)?;
        Ok((path, snapshot))
    })();
    match loaded {
        Ok((path, snapshot)) => Ok(Completed {
            recent: update_recent(config, |store| store.record_workspace_path(&path))
                .inspect_err(
                    |error| tracing::warn!(%error, "Could not update recent workspace files"),
                )
                .ok(),
            path: Some(path),
            snapshot: Some(snapshot),
            error: None,
        }),
        Err(error) if from_recent => Ok(Completed {
            recent: update_recent(config, |store| {
                store.remove_workspace_path(path);
                Ok(())
            })
            .inspect_err(|error| tracing::warn!(%error, "Could not remove recent workspace file"))
            .ok(),
            error: Some(error),
            ..Default::default()
        }),
        Err(error) => Err(error),
    }
}

fn update_recent(
    config: &ConfigStore,
    change: impl FnOnce(&mut SessionStore) -> Result<()>,
) -> Result<Vec<String>> {
    let mut store = config.load()?;
    change(&mut store)?;
    config.save(&store)?;
    Ok(store.recent_workspaces)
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
        let loaded = open(&config, &path, false).unwrap();
        assert_eq!(loaded.snapshot, Some(snapshot.clone()));
        assert_eq!(loaded.recent.unwrap().len(), 1);

        let broken = temp.path().join("broken.json");
        std::fs::write(&broken, br#"{"version":999}"#).unwrap();
        assert!(open(&config, &broken, false).is_err());
        assert_eq!(config.load().unwrap().recent_workspace_paths().len(), 1);
        let cleared = run(&config, Operation::ClearRecent).unwrap();
        assert_eq!(cleared.recent, Some(Vec::new()));
        assert!(config.load().unwrap().recent_workspace_paths().is_empty());
        let reopened = open(&config, &path, false).unwrap();
        assert_eq!(reopened.snapshot, Some(snapshot));
        assert_eq!(reopened.recent.unwrap().len(), 1);
    }

    #[test]
    fn opening_a_stale_recent_file_removes_only_its_history_entry() {
        let temp = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(temp.path().join("sessions.json"));
        let stale = temp.path().join("missing.json");
        let other = temp.path().join("other.json");
        let mut store = config.load().unwrap();
        store.record_workspace_path(&other).unwrap();
        store.record_workspace_path(&stale).unwrap();
        config.save(&store).unwrap();

        let completed = open(&config, &stale, true).unwrap();
        assert!(completed.error.is_some());
        assert!(completed.path.is_none());
        assert!(completed.snapshot.is_none());
        let remaining = [other.to_str().unwrap()];
        assert_eq!(completed.recent.unwrap(), remaining);
        assert_eq!(config.load().unwrap().recent_workspace_paths(), remaining);
    }
}
