use super::*;

fn key(key: Key, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        modifiers,
        physical_key: None,
        pressed: true,
        repeat: false,
    }
}

#[test]
fn workspace_shortcut_only_consumes_the_matching_available_command() {
    let settings = ShortcutSettings {
        toggle_sidebar: "Ctrl+Shift+B".into(),
        ..Default::default()
    };
    let mut input = egui::InputState::default();
    // Plain Ctrl+B must stay available to the terminal.
    input.events.push(key(Key::B, Modifiers::CTRL));
    input
        .events
        .push(key(Key::B, Modifiers::CTRL | Modifiers::SHIFT));
    assert_eq!(
        keyboard_command(
            &mut input,
            &settings,
            Availability {
                modal: true,
                ..Default::default()
            },
            false
        ),
        None
    );
    assert_eq!(input.events.len(), 2);
    assert_eq!(
        keyboard_command(&mut input, &settings, Availability::default(), false),
        Some(ToggleSidebar)
    );
    assert_eq!(input.events, vec![key(Key::B, Modifiers::CTRL)]);
}

#[test]
fn tab_commands_use_independent_availability() {
    let availability = Availability {
        has_tab: true,
        can_switch_sftp: true,
        ..Default::default()
    };
    assert!(availability.allows(CloseTab));
    assert!(availability.allows(SwitchSftp));
    assert!(!availability.allows(NextTab));
    assert!(!availability.allows(LocalShell));
    assert!(!availability.allows(Paste));
}

#[test]
fn terminal_edit_bindings_follow_focus_and_consume_the_associated_text() {
    let settings = ShortcutSettings {
        copy_selection: "Alt+K".to_owned(),
        ..Default::default()
    };
    let events = vec![
        key(Key::K, Modifiers::ALT),
        egui::Event::Text("letter".into()),
    ];
    let terminal = Availability {
        terminal_focused: true,
        editable: true,
        ..Default::default()
    };
    let editor = Availability {
        text_edit: true,
        editable: true,
        ..Default::default()
    };
    let mut input = egui::InputState::default();
    input.events = events.clone();
    assert_eq!(keyboard_command(&mut input, &settings, editor, false), None);
    assert_eq!(input.events, events);
    assert_eq!(
        keyboard_command(&mut input, &settings, terminal, false),
        Some(Copy)
    );
    assert!(input.events.is_empty());

    assert_eq!(
        terminal.shortcut(Copy, &settings),
        shortcuts::configured("Alt+K")
    );
    assert_eq!(
        editor
            .shortcut(Copy, &settings)
            .map(|shortcut| shortcut.logical_key),
        Some(Key::C)
    );
}

#[test]
fn configured_binding_has_priority_over_a_fixed_workspace_shortcut() {
    let mut settings = ShortcutSettings::default();
    let availability = Availability {
        can_open: true,
        ..Default::default()
    };
    let binding = LocalShell.shortcut(&settings).unwrap();
    let mut input = egui::InputState::default();
    input
        .events
        .push(key(binding.logical_key, binding.modifiers));
    assert_eq!(
        keyboard_command(&mut input, &settings, availability, false),
        Some(LocalShell)
    );
    settings.toggle_sidebar = if cfg!(target_os = "macos") {
        "Cmd+Shift+T".into()
    } else {
        "Ctrl+Shift+T".into()
    };
    assert!(availability.shortcut(LocalShell, &settings).is_none());
    input
        .events
        .push(key(binding.logical_key, binding.modifiers));
    assert_eq!(
        keyboard_command(&mut input, &settings, availability, false),
        Some(ToggleSidebar)
    );
}

#[test]
fn menu_paste_cannot_follow_focus_to_another_widget() {
    let ctx = egui::Context::default();
    let target = Id::new("term");
    shortcuts::request_paste(&ctx, target);
    let paste = egui::Event::Paste("text".into());
    let mut input = egui::RawInput {
        events: vec![paste.clone()],
        ..Default::default()
    };
    ctx.memory_mut(|memory| memory.request_focus(Id::new("other term")));
    assert!(!shortcuts::check_paste_target(&ctx, &mut input));
    assert!(input.events.is_empty());

    ctx.memory_mut(|memory| memory.request_focus(target));
    shortcuts::request_paste(&ctx, target);
    input.events.push(paste.clone());
    assert!(shortcuts::check_paste_target(&ctx, &mut input));
    assert_eq!(input.events, vec![paste]);
}

#[test]
fn clicking_the_edit_menu_keeps_its_original_text_target() {
    let context = egui::Context::default();
    context.enable_accesskit();
    let settings = ShortcutSettings::default();
    let mut menu = Menu::default();
    let mut text = String::from("example");
    let editor = Id::new("workspace-text");
    let mut frame = |events| {
        let mut clicked = None;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(520.0, 360.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let focus = menu.focus(ui.ctx());
                if let Some(command) = menu.show(
                    ui,
                    &settings,
                    Availability {
                        editable: focus == Some(editor),
                        ..Default::default()
                    },
                ) {
                    clicked = Some((command, focus));
                }
                ui.add(egui::TextEdit::singleline(&mut text).id(editor));
            },
        );
        output.textures_delta.clear();
        (clicked, output.platform_output.accesskit_update.unwrap())
    };
    let center = |access: &egui::accesskit::TreeUpdate, label: &str| {
        let rect = access
            .nodes
            .iter()
            .find(|(_, node)| {
                node.label().is_some_and(|value| {
                    value == label
                        || value
                            .strip_prefix(label)
                            .is_some_and(|rest| rest.starts_with(' '))
                })
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing {label}, available labels: {:?}",
                    access
                        .nodes
                        .iter()
                        .filter_map(|(_, node)| node.label())
                        .collect::<Vec<_>>()
                )
            })
            .1
            .bounds()
            .unwrap();
        assert!(rect.x0 >= 0.0 && rect.x1 <= 520.0);
        egui::pos2(
            ((rect.x0 + rect.x1) / 2.0) as f32,
            ((rect.y0 + rect.y1) / 2.0) as f32,
        )
    };
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    context.memory_mut(|memory| memory.request_focus(editor));
    let edit = center(&frame(vec![]).1, "Edit");
    frame(vec![egui::Event::PointerMoved(edit), button(edit, true)]);
    frame(vec![button(edit, false)]);
    let paste = center(&frame(vec![]).1, "Paste");
    frame(vec![egui::Event::PointerMoved(paste), button(paste, true)]);
    assert_eq!(
        frame(vec![button(paste, false)]).0,
        Some((Paste, Some(editor)))
    );
}
