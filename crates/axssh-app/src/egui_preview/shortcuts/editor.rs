use anyhow::{Context, Result, ensure};
use axssh_config::config::{ConfigStore, ShortcutSettings};
use eframe::egui;
use tokio::runtime::Handle;
use tokio::sync::oneshot;

use super::super::controls::{self, DialogAction};
use super::super::menu::{Availability, Command, EDITABLE_COMMANDS, commands};

pub(in crate::egui_preview) struct ShortcutEditor {
    draft: ShortcutSettings,
    pending: Option<oneshot::Receiver<Result<ShortcutSettings>>>,
    error: Option<String>,
}

impl ShortcutEditor {
    pub(in crate::egui_preview) fn new(settings: &ShortcutSettings) -> Self {
        Self {
            draft: settings.clone(),
            pending: None,
            error: None,
        }
    }

    pub(in crate::egui_preview) fn poll(&mut self) -> Option<ShortcutSettings> {
        let result = match self.pending.as_mut()?.try_recv() {
            Ok(result) => result,
            Err(oneshot::error::TryRecvError::Empty) => return None,
            Err(error) => Err(error).context("shortcut save worker stopped"),
        };
        self.pending = None;
        match result {
            Ok(settings) => Some(settings),
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                None
            }
        }
    }

    pub(in crate::egui_preview) fn show(
        &mut self,
        ctx: &egui::Context,
        current: &ShortcutSettings,
        backdrop: egui::Color32,
        config: &ConfigStore,
        runtime: &Handle,
    ) -> bool {
        let saving = self.pending.is_some();
        if saving && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let response = controls::dialog(
            ctx,
            egui::Id::new("shortcut-editor"),
            "Keyboard Shortcuts",
            backdrop,
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 135.0).max(72.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let example = if cfg!(target_os = "macos") {
                            "Cmd+Shift+K"
                        } else {
                            "Ctrl+Shift+K"
                        };
                        ui.label(format!("Enter a key combination such as {example}."));
                        ui.add_enabled_ui(!saving, |ui| {
                            egui::Grid::new("editable-shortcuts")
                                .striped(true)
                                .show(ui, |ui| {
                                    for (command, value) in editable_fields(&mut self.draft) {
                                        let label = match command {
                                            Command::Copy => "Copy Terminal Selection",
                                            Command::Paste => "Paste into Terminal",
                                            _ => command.label(),
                                        };
                                        let label = ui.label(label);
                                        ui.add(
                                            egui::TextEdit::singleline(value)
                                                .desired_width(136.0)
                                                .char_limit(64),
                                        )
                                        .labelled_by(label.id);
                                        ui.end_row();
                                    }
                                });
                            if ui.button("Restore Defaults").clicked() {
                                let mut defaults = ShortcutSettings::default();
                                for ((_, target), (_, value)) in editable_fields(&mut self.draft)
                                    .into_iter()
                                    .zip(editable_fields(&mut defaults))
                                {
                                    *target = std::mem::take(value);
                                }
                                self.error = None;
                            }
                        });
                        ui.separator();
                        egui::Grid::new("fixed-shortcuts")
                            .striped(true)
                            .show(ui, |ui| {
                                for command in commands()
                                    .filter(|command| !EDITABLE_COMMANDS.contains(command))
                                {
                                    let availability = Availability::for_terminal_shortcuts();
                                    if let Some(binding) = availability.shortcut(command, current) {
                                        ui.label(if command == Command::SelectAll {
                                            "Select Visible Terminal Text"
                                        } else {
                                            command.label()
                                        });
                                        ui.monospace(ctx.format_shortcut(&binding));
                                        ui.end_row();
                                    }
                                }
                                ui.label("Open Sidebar Context Menu");
                                ui.monospace("Shift+F10");
                                ui.end_row();
                            });
                    });
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                if saving {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Saving shortcuts…");
                    });
                    None
                } else {
                    controls::dialog_actions(ui, "Save", &self.draft != current)
                }
            },
        );
        if saving {
            return false;
        }
        if response.inner == Some(DialogAction::Confirm) {
            let mut draft = self.draft.clone();
            for (_, value) in editable_fields(&mut draft) {
                *value = value.trim().to_owned();
            }
            match validate(&draft) {
                Ok(()) => self.save(ctx, config, runtime, current.clone(), draft),
                Err(error) => self.error = Some(error.to_string()),
            }
            ctx.request_repaint();
            return false;
        }
        response.inner == Some(DialogAction::Cancel) || response.should_close()
    }

    fn save(
        &mut self,
        ctx: &egui::Context,
        config: &ConfigStore,
        runtime: &Handle,
        current: ShortcutSettings,
        draft: ShortcutSettings,
    ) {
        let config = config.clone();
        let ctx = ctx.clone();
        let (send, receive) = oneshot::channel();
        self.pending = Some(receive);
        self.error = None;
        runtime.spawn_blocking(move || {
            let result = save_shortcuts(&config, current, draft);
            match send.send(result) {
                Ok(()) => ctx.request_repaint(),
                Err(Err(error)) => {
                    tracing::warn!(%error, "shortcut save failed after the window closed")
                }
                Err(Ok(_)) => {}
            }
        });
    }
}

fn editable_fields(settings: &mut ShortcutSettings) -> [(Command, &mut String); 6] {
    [
        (Command::Shortcuts, &mut settings.open_settings),
        (Command::NewServer, &mut settings.new_session),
        (Command::ToggleSidebar, &mut settings.toggle_sidebar),
        (Command::SwitchSftp, &mut settings.open_sftp),
        (Command::Copy, &mut settings.copy_selection),
        (Command::Paste, &mut settings.paste),
    ]
}

fn validate(settings: &ShortcutSettings) -> Result<()> {
    settings.validate()?;
    for &command in EDITABLE_COMMANDS {
        let binding = command.shortcut(settings).with_context(|| {
            format!(
                "{} has an unsupported key combination on this platform.",
                command.label()
            )
        })?;
        ensure!(
            !matches!(
                binding.logical_key,
                egui::Key::Copy | egui::Key::Paste | egui::Key::Cut
            ),
            "{} needs a keyboard key such as K or F6.",
            command.label()
        );
        let modifiers = binding.modifiers;
        let function_key = binding
            .logical_key
            .name()
            .strip_prefix('F')
            .is_some_and(|number| number.parse::<u8>().is_ok());
        ensure!(
            modifiers.ctrl || modifiers.mac_cmd || modifiers.alt || function_key,
            "{} needs Ctrl, Cmd, Alt, or a function key.",
            command.label()
        );
        let platform_command = if cfg!(target_os = "macos") {
            modifiers.mac_cmd
        } else {
            modifiers.ctrl
        };
        ensure!(
            matches!(command, Command::Copy | Command::Paste)
                || !platform_command
                || !matches!(
                    binding.logical_key,
                    egui::Key::C | egui::Key::V | egui::Key::X
                ),
            "That key combination is reserved for clipboard actions."
        );
        if let Some(other) =
            commands().find(|&other| other != command && other.shortcut(settings) == Some(binding))
        {
            anyhow::bail!("{} already uses this shortcut.", other.label());
        }
        ensure!(
            binding != egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::F10),
            "Shift+F10 opens the sidebar context menu."
        );
    }
    Ok(())
}

fn save_shortcuts(
    config: &ConfigStore,
    mut current: ShortcutSettings,
    mut draft: ShortcutSettings,
) -> Result<ShortcutSettings> {
    let mut store = config.load().context("could not read AxSSH settings")?;
    for (((_, saved), (_, previous)), (_, updated)) in
        editable_fields(&mut store.settings.shortcuts)
            .into_iter()
            .zip(editable_fields(&mut current))
            .zip(editable_fields(&mut draft))
    {
        if previous != updated {
            ensure!(
                saved == previous || saved == updated,
                "This shortcut changed on disk. Restart AxSSH before editing it again."
            );
            *saved = std::mem::take(updated);
        }
    }
    validate(&store.settings.shortcuts)?;
    config
        .save(&store)
        .context("could not save AxSSH shortcuts")?;
    Ok(store.settings.shortcuts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_aliases_and_fixed_shortcut_conflicts() {
        let mut settings = ShortcutSettings::default();
        assert!(validate(&settings).is_ok());
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        settings.copy_selection = format!("Shift+{modifier}+t");
        assert!(
            validate(&settings)
                .unwrap_err()
                .to_string()
                .contains("New Local Shell")
        );
        settings.copy_selection = "Ctrl+Alt+K".to_owned();
        settings.paste = "Alt+Ctrl+k".to_owned();
        assert!(validate(&settings).is_err());
    }

    #[test]
    fn saves_shortcuts_without_overwriting_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let config = ConfigStore::new(dir.path().join("sessions.json"));
        let mut store = config.load().unwrap();
        let baseline = store.settings.shortcuts.clone();
        store.add_group("Testing").unwrap();
        store.settings.shortcuts.export_selected = "Ctrl+Alt+E".to_owned();
        config.save(&store).unwrap();

        let draft = ShortcutSettings {
            copy_selection: "Ctrl+Alt+K".to_owned(),
            ..baseline.clone()
        };
        let saved = save_shortcuts(&config, baseline.clone(), draft).unwrap();
        let updated = config.load().unwrap();
        assert_eq!(updated.groups, store.groups);
        assert_eq!(updated.settings.shortcuts, saved);
        assert_eq!(saved.export_selected, "Ctrl+Alt+E");
        assert_eq!(saved.copy_selection, "Ctrl+Alt+K");

        let stale = ShortcutSettings {
            copy_selection: "Ctrl+Alt+D".to_owned(),
            ..baseline.clone()
        };
        assert!(save_shortcuts(&config, baseline, stale).is_err());
        assert_eq!(config.load().unwrap().settings.shortcuts, saved);
    }
}
