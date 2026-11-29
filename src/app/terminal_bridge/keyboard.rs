//! Event-scoped Winit keyboard data for the focused Slint terminal input.

use std::cell::RefCell;

use ax_ssh::terminal::{TerminalKey, TerminalKeyEvent, TerminalKeyPhase, TerminalModifiers};
use slint::winit_030::winit::{
    event::{ElementState, KeyEvent, Modifiers},
    keyboard::{Key, KeyCode, KeyLocation, ModifiersKeyState, NamedKey, PhysicalKey},
    platform::modifier_supplement::KeyEventExtModifierSupplement,
};
use uuid::Uuid;

use crate::app::input::{normalized_keyboard_input_from_winit, terminal_key_from_normalized_input};

thread_local! {
    // Winit invokes the filter immediately before dispatching the same event
    // through Slint. The next window event replaces this bounded slot.
    static NATIVE_KEY: RefCell<Option<(Uuid, NativeTerminalKey)>> = const { RefCell::new(None) };
}

pub(super) struct NativeTerminalKey {
    pub(super) physical: PhysicalKey,
    pub(super) phase: TerminalKeyPhase,
    modifiers: TerminalModifiers,
    key: Option<TerminalKey>,
    text: String,
    unshifted: Option<char>,
    shifted: Option<char>,
    base_layout: Option<char>,
    functional_code: Option<u32>,
    modifier_key: bool,
}

pub(super) fn record_native_key(
    window: Uuid,
    event: &KeyEvent,
    snapshot: Modifiers,
    fallback: Option<TerminalModifiers>,
) {
    NATIVE_KEY.with_borrow_mut(|slot| {
        *slot = NativeTerminalKey::new(event, snapshot, fallback).map(|key| (window, key));
    });
}

/// Slint 1.18.1 has no key mapping for these non-text native events.
pub(super) fn only_native_delivery(event: &KeyEvent) -> bool {
    matches!(
        event.logical_key,
        Key::Named(
            NamedKey::CapsLock
                | NamedKey::NumLock
                | NamedKey::F25
                | NamedKey::F26
                | NamedKey::F27
                | NamedKey::F28
                | NamedKey::F29
                | NamedKey::F30
                | NamedKey::F31
                | NamedKey::F32
                | NamedKey::F33
                | NamedKey::F34
                | NamedKey::F35
        )
    )
}

pub(super) fn clear_native_key() {
    NATIVE_KEY.with_borrow_mut(|slot| *slot = None);
}

pub(super) fn take_native_key(window: Uuid, released: bool) -> Option<NativeTerminalKey> {
    NATIVE_KEY.with_borrow_mut(|slot| {
        if slot.as_ref().is_some_and(|(owner, key)| {
            *owner == window && (key.phase == TerminalKeyPhase::Release) == released
        }) {
            slot.take().map(|(_, key)| key)
        } else {
            None
        }
    })
}

impl NativeTerminalKey {
    fn new(
        event: &KeyEvent,
        snapshot: Modifiers,
        fallback: Option<TerminalModifiers>,
    ) -> Option<Self> {
        let state = snapshot.state();
        let mut modifiers = fallback.unwrap_or(TerminalModifiers {
            alt: state.alt_key(),
            control: state.control_key(),
            shift: state.shift_key(),
            meta: state.super_key(),
        });
        if matches!(event.logical_key, Key::Dead(_)) {
            return None;
        }
        let phase = match (event.state, event.repeat) {
            (ElementState::Released, _) => TerminalKeyPhase::Release,
            (ElementState::Pressed, true) => TerminalKeyPhase::Repeat,
            _ => TerminalKeyPhase::Press,
        };
        let key = normalized_keyboard_input_from_winit(event, modifiers, false)
            .as_ref()
            .and_then(terminal_key_from_normalized_input);
        let text = event.text.as_deref().unwrap_or_default();
        let unshifted = match event.key_without_modifiers() {
            Key::Character(value) => printable_scalar(&value),
            Key::Named(NamedKey::Space) => Some(' '),
            _ => None,
        };
        let shifted = match &event.logical_key {
            Key::Character(value) if modifiers.shift => printable_scalar(value),
            _ => None,
        };
        let mut code = keypad_code(&event.logical_key, event.physical_key, event.location);
        let mut modifier_key = false;
        if let Key::Named(named) = event.logical_key {
            let right = event.location == KeyLocation::Right;
            let down = phase != TerminalKeyPhase::Release;
            let pressed = |left, right_state| {
                down || if right { left } else { right_state } == ModifiersKeyState::Pressed
            };
            let modifier_code = match named {
                NamedKey::Shift => {
                    modifiers.shift = pressed(snapshot.lshift_state(), snapshot.rshift_state());
                    Some(57441)
                }
                NamedKey::Control => {
                    modifiers.control =
                        pressed(snapshot.lcontrol_state(), snapshot.rcontrol_state());
                    Some(57442)
                }
                NamedKey::Alt => {
                    modifiers.alt = pressed(snapshot.lalt_state(), snapshot.ralt_state());
                    Some(57443)
                }
                NamedKey::Super => {
                    modifiers.meta = pressed(snapshot.lsuper_state(), snapshot.rsuper_state());
                    Some(57444)
                }
                NamedKey::Meta => {
                    modifiers.meta = pressed(snapshot.lsuper_state(), snapshot.rsuper_state());
                    Some(57446)
                }
                NamedKey::AltGraph => Some(57453),
                _ => None,
            };
            modifier_key = modifier_code.is_some()
                || matches!(
                    named,
                    NamedKey::CapsLock | NamedKey::NumLock | NamedKey::ScrollLock
                );
            code = modifier_code
                .map(|code| code + 6 * u32::from(right && named != NamedKey::AltGraph))
                .or(match named {
                    NamedKey::CapsLock => Some(57358),
                    NamedKey::ScrollLock => Some(57359),
                    NamedKey::NumLock => Some(57360),
                    NamedKey::PrintScreen => Some(57361),
                    NamedKey::Pause => Some(57362),
                    NamedKey::ContextMenu => Some(57363),
                    _ => code,
                });
        }
        if key.is_none() && code.is_none() {
            return None;
        }
        // Winit reports printable AltGr output as Ctrl+Alt on some platforms.
        // Keep the ordinary Ctrl+Alt chord when it produced the base character.
        if !cfg!(target_os = "macos")
            && modifiers.control
            && modifiers.alt
            && !modifiers.meta
            && printable_scalar(text).is_some_and(|value| {
                snapshot.ralt_state() == ModifiersKeyState::Pressed || Some(value) != unshifted
            })
        {
            modifiers.control = false;
            modifiers.alt = false;
        }
        Some(Self {
            physical: event.physical_key,
            phase,
            key,
            modifiers,
            text: text.to_owned(),
            unshifted,
            shifted,
            base_layout: base_layout_key(event.physical_key),
            functional_code: code,
            modifier_key,
        })
    }

    pub(super) fn terminal_event(&self, option_as_meta: bool) -> TerminalKeyEvent<'_> {
        let mut modifiers = self.modifiers;
        if cfg!(target_os = "macos") && !option_as_meta && !self.modifier_key {
            modifiers.alt = false;
        }
        let text = if modifiers.control || modifiers.meta || modifiers.alt {
            ""
        } else {
            &self.text
        };
        TerminalKeyEvent {
            key: self.key.as_ref(),
            phase: self.phase,
            modifiers,
            unshifted: self.unshifted,
            shifted: self.shifted,
            base_layout: self.base_layout,
            functional_code: self.functional_code,
            modifier_key: self.modifier_key,
            text,
        }
    }
}

fn printable_scalar(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let character = chars.next()?;
    (!character.is_control() && chars.next().is_none()).then_some(character)
}

fn keypad_code(key: &Key, physical: PhysicalKey, location: KeyLocation) -> Option<u32> {
    if location != KeyLocation::Numpad {
        return None;
    }
    if let Key::Named(named) = key {
        match named {
            NamedKey::ArrowLeft => return Some(57417),
            NamedKey::ArrowRight => return Some(57418),
            NamedKey::ArrowUp => return Some(57419),
            NamedKey::ArrowDown => return Some(57420),
            NamedKey::PageUp => return Some(57421),
            NamedKey::PageDown => return Some(57422),
            NamedKey::Home => return Some(57423),
            NamedKey::End => return Some(57424),
            NamedKey::Insert => return Some(57425),
            NamedKey::Delete => return Some(57426),
            _ => {}
        }
    }
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    use KeyCode::*;
    Some(match code {
        Numpad0 => 57399,
        Numpad1 => 57400,
        Numpad2 => 57401,
        Numpad3 => 57402,
        Numpad4 => 57403,
        Numpad5 => 57404,
        Numpad6 => 57405,
        Numpad7 => 57406,
        Numpad8 => 57407,
        Numpad9 => 57408,
        NumpadDecimal => 57409,
        NumpadDivide => 57410,
        NumpadMultiply => 57411,
        NumpadSubtract => 57412,
        NumpadAdd => 57413,
        NumpadEnter => 57414,
        NumpadEqual => 57415,
        NumpadComma => 57416,
        _ => return None,
    })
}

fn base_layout_key(physical: PhysicalKey) -> Option<char> {
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    use KeyCode::*;
    const LETTERS: [KeyCode; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const DIGITS: [KeyCode; 10] = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    if let Some(index) = LETTERS.iter().position(|&key| key == code) {
        return Some(char::from(b'a' + index as u8));
    }
    if let Some(index) = DIGITS.iter().position(|&key| key == code) {
        return Some(char::from(b'0' + index as u8));
    }
    Some(match code {
        Backquote => '`',
        Minus => '-',
        Equal => '=',
        BracketLeft => '[',
        BracketRight => ']',
        Backslash => '\\',
        Semicolon => ';',
        Quote => '\'',
        Comma => ',',
        Period => '.',
        Slash => '/',
        Space => ' ',
        _ => return None,
    })
}

#[cfg(test)]
pub(in crate::app) fn stage_test_a(window: Uuid, phase: TerminalKeyPhase) {
    NATIVE_KEY.with_borrow_mut(|slot| {
        *slot = Some((
            window,
            NativeTerminalKey {
                physical: PhysicalKey::Code(KeyCode::KeyA),
                phase,
                modifiers: TerminalModifiers::default(),
                key: Some(TerminalKey::Text("a".into())),
                text: "a".into(),
                unshifted: Some('a'),
                shifted: None,
                base_layout: Some('a'),
                functional_code: None,
                modifier_key: false,
            },
        ));
    });
}
