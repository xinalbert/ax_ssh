//! Keyboard bindings and the egui clipboard adapter.

use axssh_config::config::ShortcutSettings;
use eframe::egui::{self, Event, Id, Key, KeyboardShortcut, Modifiers};

pub(super) mod editor;

pub(super) fn configured(value: &str) -> Option<KeyboardShortcut> {
    let (modifiers, key) = value.trim().rsplit_once('+')?;
    let mut flags = Modifiers::NONE;
    for modifier in modifiers.split('+') {
        flags |= match modifier {
            "Ctrl" => Modifiers::CTRL,
            "Cmd" | "Meta" if cfg!(target_os = "macos") => Modifiers::MAC_CMD | Modifiers::COMMAND,
            "Alt" => Modifiers::ALT,
            "Shift" => Modifiers::SHIFT,
            _ => return None,
        };
    }
    let key = Key::from_name(key).or_else(|| Key::from_name(&key.to_ascii_uppercase()))?;
    Some(KeyboardShortcut::new(flags, key))
}

pub(super) fn matches(shortcut: KeyboardShortcut, key: Key, modifiers: Modifiers) -> bool {
    key == shortcut.logical_key
        && modifiers.mac_cmd == shortcut.modifiers.mac_cmd
        && modifiers.matches_exact(shortcut.modifiers)
}

fn pending_paste_id() -> Id {
    Id::new("axssh-workspace-paste-target")
}

pub(super) fn request_paste(ctx: &egui::Context, target: Id) {
    ctx.data_mut(|data| data.insert_temp(pending_paste_id(), Some(target)));
    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
}

pub(super) fn check_paste_target(ctx: &egui::Context, input: &mut egui::RawInput) -> bool {
    let Some(target) =
        ctx.data_mut(|data| data.remove_temp::<Option<Id>>(pending_paste_id()).flatten())
    else {
        return false;
    };
    let target_focused = input.focused
        && ctx.memory(|memory| memory.has_focus(target) && memory.top_modal_layer().is_none());
    let focus_may_change = input.events.iter().any(|event| {
        matches!(
            event,
            Event::PointerButton { pressed: true, .. } | Event::Key { pressed: true, .. }
        )
    });
    if !target_focused || focus_may_change {
        input
            .events
            .retain(|event| !matches!(event, Event::Paste(_)));
        return false;
    }
    true
}

/// Recover terminal control keys that egui-winit translated into clipboard events.
#[derive(Default)]
pub(super) struct TerminalKeys {
    saw_v_press: bool,
}

impl TerminalKeys {
    pub(super) fn clear(&mut self) {
        self.saw_v_press = false;
    }

    pub(super) fn restore(
        &mut self,
        input: &mut egui::RawInput,
        mut modifiers: Modifiers,
        settings: &ShortcutSettings,
        mut explicit_paste: bool,
    ) {
        let copy = configured(&settings.copy_selection);
        let paste = configured(&settings.paste);
        let mut recovered_presses = Vec::new();
        let mut kept = 0;
        input.events.retain_mut(|event| {
            kept += 1;
            let key = match event {
                Event::ModifiersChanged(next) => {
                    modifiers = *next;
                    return true;
                }
                // eframe queues a requested paste before further window input.
                Event::Paste(_) if std::mem::take(&mut explicit_paste) => return true,
                Event::Paste(_) => {
                    self.saw_v_press |= modifiers.command;
                    Key::V
                }
                Event::Copy => Key::C,
                Event::Cut => Key::X,
                Event::Key {
                    key: Key::V,
                    pressed: true,
                    ..
                } => {
                    self.saw_v_press = true;
                    return true;
                }
                Event::Key {
                    key: Key::V,
                    pressed: false,
                    modifiers,
                    ..
                } if !std::mem::take(&mut self.saw_v_press)
                    && modifiers.command
                    && modifiers.ctrl
                    && !modifiers.mac_cmd
                    && !paste.is_some_and(|shortcut| matches(shortcut, Key::V, *modifiers)) =>
                {
                    // Empty clipboard reads produce no paste event. Recover Ctrl+V
                    // from its release if the control modifier is still held.
                    recovered_presses.push((kept - 1, key_press(Key::V, *modifiers)));
                    return true;
                }
                _ => return true,
            };
            if !modifiers.command
                || key == Key::C && copy.is_some_and(|shortcut| matches(shortcut, key, modifiers))
                || key == Key::V && paste.is_some_and(|shortcut| matches(shortcut, key, modifiers))
            {
                return true;
            }
            if modifiers.mac_cmd && !modifiers.ctrl {
                kept -= 1;
                return false;
            }
            *event = key_press(key, modifiers);
            true
        });
        for (index, press) in recovered_presses.into_iter().rev() {
            input.events.insert(index, press);
        }
    }
}

fn key_press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[cfg(test)]
mod tests;
