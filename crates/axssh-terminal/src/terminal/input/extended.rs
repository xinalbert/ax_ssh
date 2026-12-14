//! Keyboard encodings negotiated by the foreground application.

use std::fmt::Write as _;

use alacritty_terminal::term::TermMode;
use alacritty_terminal::vte::ansi::ModifyOtherKeys;

use axssh_core::terminal_input::TERMINAL_INPUT_CHUNK_BYTES;

use super::{TerminalKey, TerminalModifiers};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalKeyPhase {
    Press,
    Repeat,
    Release,
}

/// Layout identities are Unicode scalars. Functional codes use the Kitty
/// table and take precedence for keypad and standalone modifier keys.
pub struct TerminalKeyEvent<'a> {
    pub key: Option<&'a TerminalKey>,
    pub phase: TerminalKeyPhase,
    pub modifiers: TerminalModifiers,
    pub unshifted: Option<char>,
    pub shifted: Option<char>,
    pub base_layout: Option<char>,
    pub functional_code: Option<u32>,
    pub modifier_key: bool,
    pub text: &'a str,
}

impl TerminalKeyEvent<'_> {
    fn text_key(&self) -> Option<char> {
        self.unshifted.or_else(|| match self.key {
            Some(TerminalKey::Text(text)) => single_printable(text),
            _ => None,
        })
    }
}

pub(super) fn single_printable(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let first = chars.next()?;
    (!first.is_control() && chars.next().is_none()).then_some(first)
}

pub(crate) fn encode_kitty(event: &TerminalKeyEvent<'_>, mode: TermMode) -> Option<Vec<u8>> {
    let all = mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC);
    let disambiguate = all || mode.contains(TermMode::DISAMBIGUATE_ESC_CODES);
    let types = mode.contains(TermMode::REPORT_EVENT_TYPES);
    let release = event.phase == TerminalKeyPhase::Release;
    let mods = event.modifiers;
    let modified = mods.control || mods.alt || mods.meta;
    if (release && !types) || (event.modifier_key && !all) {
        return None;
    }

    let (code, suffix) = if let Some(code) = event.functional_code {
        if !all && (!disambiguate || (!event.text.is_empty() && !modified && !release)) {
            return None;
        }
        (code, 'u')
    } else {
        match event.key? {
            TerminalKey::Text(_) if all || (disambiguate && modified) => {
                (u32::from(event.text_key()?), 'u')
            }
            TerminalKey::Escape if disambiguate || types => (27, 'u'),
            TerminalKey::Return if all || (disambiguate && modified && !release) => (13, 'u'),
            TerminalKey::Tab if all || (disambiguate && modified && !release) => (9, 'u'),
            TerminalKey::Backspace if all || (disambiguate && modified && !release) => (127, 'u'),
            TerminalKey::Up => (1, 'A'),
            TerminalKey::Down => (1, 'B'),
            TerminalKey::Right => (1, 'C'),
            TerminalKey::Left => (1, 'D'),
            TerminalKey::Home => (1, 'H'),
            TerminalKey::End => (1, 'F'),
            TerminalKey::Insert => (2, '~'),
            TerminalKey::Delete => (3, '~'),
            TerminalKey::PageUp => (5, '~'),
            TerminalKey::PageDown => (6, '~'),
            TerminalKey::Function(1) => (1, 'P'),
            TerminalKey::Function(2) => (1, 'Q'),
            TerminalKey::Function(3) => (13, '~'),
            TerminalKey::Function(4) => (1, 'S'),
            TerminalKey::Function(number @ 5..=12) => (
                [15, 17, 18, 19, 20, 21, 23, 24][usize::from(*number - 5)],
                '~',
            ),
            TerminalKey::Function(number @ 13..=35) => (57376 + u32::from(*number - 13), 'u'),
            _ => return None,
        }
    };
    if !all && !disambiguate && !types {
        return None;
    }

    let kind = match (types, event.phase) {
        (true, TerminalKeyPhase::Repeat) => Some(2),
        (true, TerminalKeyPhase::Release) => Some(3),
        _ => None,
    };
    // Applications can keep using cursor/terminfo modes for ordinary
    // navigation presses until full key reporting has been requested.
    if !all
        && !types
        && suffix != 'u'
        && !mods.meta
        && !matches!(event.key, Some(TerminalKey::Function(3)))
    {
        return None;
    }

    let modifier_code = mods.xterm_code() + 8 * u8::from(mods.meta);
    let text = if all
        && mode.contains(TermMode::REPORT_ASSOCIATED_TEXT)
        && !release
        && !event.text.is_empty()
        && !event.text.chars().any(char::is_control)
    {
        event.text
    } else {
        ""
    };
    let mut sequence = String::from("\x1b[");
    if code != 1 || suffix == 'u' || modifier_code != 1 || kind.is_some() {
        let _ = write!(sequence, "{code}");
    }
    if suffix == 'u'
        && event.functional_code.is_none()
        && mode.contains(TermMode::REPORT_ALTERNATE_KEYS)
        && matches!(event.key, Some(TerminalKey::Text(_)))
    {
        let shifted = event.shifted.filter(|c| u32::from(*c) != code);
        let base = event.base_layout.filter(|c| u32::from(*c) != code);
        if let Some(shifted) = shifted {
            let _ = write!(sequence, ":{}", u32::from(shifted));
        } else if base.is_some() {
            sequence.push(':');
        }
        if let Some(base) = base {
            let _ = write!(sequence, ":{}", u32::from(base));
        }
    }
    if modifier_code != 1 || kind.is_some() || !text.is_empty() {
        let _ = write!(sequence, ";{modifier_code}");
    }
    if let Some(kind) = kind {
        let _ = write!(sequence, ":{kind}");
    }
    append_text(&mut sequence, text);
    sequence.push(suffix);
    Some(sequence.into_bytes())
}

fn append_text(sequence: &mut String, text: &str) {
    for (index, character) in text.chars().enumerate() {
        sequence.push(if index == 0 { ';' } else { ':' });
        let _ = write!(sequence, "{}", u32::from(character));
    }
}

pub(crate) fn encode_kitty_commit(text: &str, mode: TermMode) -> Option<Vec<u8>> {
    if !mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC | TermMode::REPORT_ASSOCIATED_TEXT)
        || text.is_empty()
        || text.chars().any(char::is_control)
        || text.len() > TERMINAL_INPUT_CHUNK_BYTES
    {
        return None;
    }
    let mut sequence = String::from("\x1b[0;1");
    append_text(&mut sequence, text);
    sequence.push('u');
    (sequence.len() <= TERMINAL_INPUT_CHUNK_BYTES).then(|| sequence.into_bytes())
}

pub(crate) fn encode_modify_other_keys(
    event: &TerminalKeyEvent<'_>,
    mode: ModifyOtherKeys,
) -> Option<Vec<u8>> {
    let mods = event.modifiers;
    if mode == ModifyOtherKeys::Reset || event.phase == TerminalKeyPhase::Release || mods.is_empty()
    {
        return None;
    }
    let character = match event.key? {
        TerminalKey::Text(_) => {
            let key = event.text_key()?;
            if !mods.alt
                && !mods.control
                && !mods.meta
                && (key != ' ' || mode == ModifyOtherKeys::EnableExceptWellDefined)
            {
                return None;
            }
            if mode == ModifyOtherKeys::EnableExceptWellDefined
                && mods.control
                && !mods.alt
                && !mods.meta
                && !mods.shift
                && super::encode_control_text(&key.to_string()).is_some()
            {
                return None;
            }
            if mods.shift {
                event.shifted.unwrap_or(key)
            } else {
                key
            }
        }
        TerminalKey::Tab if mods.control || mods.alt || mods.meta => '\t',
        TerminalKey::Return => '\r',
        TerminalKey::Tab if mode == ModifyOtherKeys::EnableAll => '\t',
        TerminalKey::Backspace if mode == ModifyOtherKeys::EnableAll => '\x7f',
        TerminalKey::Escape if mode == ModifyOtherKeys::EnableAll => '\x1b',
        _ => return None,
    };
    let modifier_code = mods.xterm_code() + 8 * u8::from(mods.meta);
    Some(format!("\x1b[27;{modifier_code};{}~", u32::from(character)).into_bytes())
}
