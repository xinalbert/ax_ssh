use anyhow::{Context, Result, ensure};
use axssh_config::config::ShortcutSettings;
use eframe::egui;

use super::super::menu::{Command, EDITABLE_COMMANDS, commands};

pub(in crate::egui_preview) fn editable_fields(
    settings: &mut ShortcutSettings,
) -> [(Command, &mut String); 9] {
    [
        (Command::Settings, &mut settings.open_settings),
        (Command::NewServer, &mut settings.new_session),
        (Command::ImportSessions, &mut settings.import_sessions),
        (Command::ExportSelected, &mut settings.export_selected),
        (Command::ToggleSidebar, &mut settings.toggle_sidebar),
        (Command::SwitchSftp, &mut settings.open_sftp),
        (
            Command::ForwardingManager,
            &mut settings.open_forwarding_manager,
        ),
        (Command::Copy, &mut settings.copy_selection),
        (Command::Paste, &mut settings.paste),
    ]
}

pub(in crate::egui_preview) fn validate(settings: &ShortcutSettings) -> Result<()> {
    settings.validate()?;
    for &command in EDITABLE_COMMANDS {
        if command == Command::ForwardingManager
            && command
                .setting(settings)
                .is_some_and(|value| value.trim().is_empty())
        {
            continue;
        }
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
}
