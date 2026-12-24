use super::*;

#[test]
fn terminal_control_keys_use_modifiers_at_the_time_of_each_event() {
    let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
    let ctrl_shift = ctrl | Modifiers::SHIFT;
    let clipboard = Event::Paste("clipboard text".into());
    let settings = ShortcutSettings {
        copy_selection: "Ctrl+Shift+C".into(),
        paste: "Ctrl+Shift+V".into(),
        ..ShortcutSettings::default()
    };
    let mut input = egui::RawInput {
        events: vec![
            Event::ModifiersChanged(ctrl),
            Event::Copy,
            clipboard.clone(),
            Event::Cut,
            Event::ModifiersChanged(ctrl_shift),
            Event::Copy,
            clipboard.clone(),
            Event::ModifiersChanged(Modifiers::NONE),
        ],
        ..Default::default()
    };
    TerminalKeys::default().restore(&mut input, Modifiers::NONE, &settings, false);
    assert_eq!(
        input.events,
        vec![
            Event::ModifiersChanged(ctrl),
            key_press(Key::C, ctrl),
            key_press(Key::V, ctrl),
            key_press(Key::X, ctrl),
            Event::ModifiersChanged(ctrl_shift),
            Event::Copy,
            clipboard,
            Event::ModifiersChanged(Modifiers::NONE),
        ]
    );
}

#[test]
fn empty_clipboard_recovers_control_v_once() {
    let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
    let settings = ShortcutSettings {
        paste: "Ctrl+Shift+V".into(),
        ..Default::default()
    };
    let press = key_press(Key::V, ctrl);
    let release = Event::Key {
        key: Key::V,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: ctrl,
    };
    let mut keys = TerminalKeys::default();
    let mut input = egui::RawInput {
        events: vec![release.clone()],
        ..Default::default()
    };
    keys.restore(&mut input, ctrl, &settings, false);
    assert_eq!(input.events, vec![press.clone(), release.clone()]);

    input.events = vec![Event::Paste("text".into())];
    keys.restore(&mut input, ctrl, &settings, false);
    assert_eq!(input.events, vec![press]);
    input.events = vec![release.clone()];
    keys.restore(&mut input, ctrl, &settings, false);
    assert_eq!(input.events, vec![release]);
}

#[test]
fn explicit_paste_keeps_clipboard_text_with_control_held() {
    let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
    let settings = ShortcutSettings {
        paste: "Ctrl+Shift+V".into(),
        ..Default::default()
    };
    let paste = Event::Paste("selected".into());
    let mut input = egui::RawInput {
        events: vec![paste.clone()],
        ..Default::default()
    };
    TerminalKeys::default().restore(&mut input, ctrl, &settings, true);
    assert_eq!(input.events, vec![paste]);
}

#[test]
fn missing_clipboard_text_recovers_configured_paste_once() {
    let modifiers = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::SHIFT;
    let settings = ShortcutSettings {
        paste: "Ctrl+Shift+V".into(),
        ..Default::default()
    };
    let release = Event::Key {
        key: Key::V,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers,
    };
    let mut keys = TerminalKeys::default();
    let mut input = egui::RawInput {
        events: vec![release.clone()],
        ..Default::default()
    };
    keys.restore(&mut input, modifiers, &settings, false);
    assert_eq!(
        input.events,
        vec![key_press(Key::V, modifiers), release.clone()]
    );

    let paste = Event::Paste("text".into());
    input.events = vec![paste.clone(), release.clone()];
    keys.restore(&mut input, modifiers, &settings, false);
    assert_eq!(input.events, vec![paste, release]);
}
