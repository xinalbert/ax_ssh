//! Keyboard bindings and the egui clipboard adapter.

use axssh_config::config::ShortcutSettings;
use eframe::egui::{self, Event, Id, Key, KeyboardShortcut, Modifiers};

use super::menu::{Availability, Command};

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

fn pending_paste_id(viewport: egui::ViewportId) -> Id {
    Id::new(("axssh-workspace-paste-target", viewport))
}

pub(super) fn request_paste(ctx: &egui::Context, target: Id) {
    let id = pending_paste_id(ctx.viewport_id());
    ctx.data_mut(|data| data.insert_temp(id, Some(target)));
    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
}

fn check_paste_focus(ctx: &egui::Context, input: &mut egui::RawInput, focus: Option<Id>) -> bool {
    let id = pending_paste_id(input.viewport_id);
    let Some(target) = ctx.data_mut(|data| data.remove_temp::<Option<Id>>(id).flatten()) else {
        return false;
    };
    let target_focused = input.focused && focus == Some(target);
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

/// Raw input arrives before egui selects the viewport's widget memory.
#[derive(Default)]
pub(super) struct ViewportInput {
    paste_target: Option<Id>,
    pub(super) availability: Availability,
    keys: TerminalKeys,
}

impl ViewportInput {
    pub(super) fn update(&mut self, focus: Option<Id>, availability: Availability) {
        self.paste_target = focus.filter(|_| availability.allows(Command::Paste));
        self.availability = availability;
    }

    pub(super) fn restore(
        &mut self,
        ctx: &egui::Context,
        input: &mut egui::RawInput,
        settings: &ShortcutSettings,
    ) {
        let explicit_paste = check_paste_focus(ctx, input, self.paste_target);
        if input.focused && self.availability.accepts_terminal_keys() {
            let modifiers = ctx.input_for(input.viewport_id, |state| state.modifiers);
            self.keys
                .restore(input, modifiers, settings, explicit_paste);
            if explicit_paste
                && !input
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Paste(_)))
            {
                // eframe's RequestPaste only returns text. Give the focused
                // terminal a chance to read an image when there was no text.
                input.events.push(Event::Paste(String::new()));
            }
        } else {
            self.keys.saw_v_press = false;
        }
    }
}

/// Recover terminal control keys that egui-winit translated into clipboard events.
#[derive(Default)]
struct TerminalKeys {
    saw_v_press: bool,
}

impl TerminalKeys {
    fn restore(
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
                    && (paste.is_some_and(|shortcut| matches(shortcut, Key::V, *modifiers))
                        || modifiers.ctrl && !modifiers.mac_cmd) =>
                {
                    // Image-only clipboard reads produce no text event. Recover
                    // the configured paste shortcut or a literal Ctrl+V.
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
