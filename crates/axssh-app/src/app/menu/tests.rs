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
fn openssh_import_is_a_main_file_menu_action() {
    assert!(
        SECTIONS.iter().any(|(section, entries)| {
            *section == "menu-file" && entries.contains(&ImportOpenSsh)
        })
    );
    assert!(Availability::default().allows(ImportOpenSsh));
    for unavailable in [
        Availability {
            detached: true,
            ..Default::default()
        },
        Availability {
            modal: true,
            ..Default::default()
        },
        Availability {
            saving_settings: true,
            ..Default::default()
        },
    ] {
        assert!(!unavailable.allows(ImportOpenSsh));
    }
    assert!(
        ImportOpenSsh
            .shortcut(&ShortcutSettings::default())
            .is_none()
    );
}

#[test]
fn window_menu_moves_tabs_only_from_their_owning_window() {
    let main = Availability {
        has_tab: true,
        can_detach: true,
        ..Default::default()
    };
    let detached = Availability {
        has_tab: true,
        detached: true,
        ..Default::default()
    };
    assert!(main.allows(DetachTab));
    assert!(!main.allows(ReturnTab));
    assert!(!Availability::default().allows(DetachTab));
    assert!(!detached.allows(DetachTab));
    assert!(detached.allows(ReturnTab));
    assert!(
        !Availability {
            modal: true,
            ..main
        }
        .allows(DetachTab)
    );
    assert!(
        !Availability {
            modal: true,
            ..detached
        }
        .allows(ReturnTab)
    );
}

#[test]
fn clipboard_import_uses_the_configured_shortcut_in_the_main_window() {
    let settings = ShortcutSettings::default();
    let shortcut = ImportSessions.shortcut(&settings).unwrap();
    let mut input = egui::InputState::default();
    input
        .events
        .push(key(shortcut.logical_key, shortcut.modifiers));
    assert_eq!(
        keyboard_command(
            &mut input,
            &settings,
            Availability {
                detached: true,
                ..Default::default()
            },
            false,
        ),
        None
    );
    assert_eq!(
        keyboard_command(&mut input, &settings, Availability::default(), false),
        Some(ImportSessions)
    );
    assert!(input.events.is_empty());
}

#[test]
fn clipboard_export_shortcut_requires_an_available_selection() {
    let settings = ShortcutSettings {
        export_selected: "Ctrl+Alt+E".into(),
        ..Default::default()
    };
    let event = key(Key::E, Modifiers::CTRL | Modifiers::ALT);
    let mut input = egui::InputState::default();
    input.events.push(event.clone());
    let selected = Availability {
        can_export_selection: true,
        ..Default::default()
    };
    for unavailable in [
        Availability::default(),
        Availability {
            detached: true,
            ..selected
        },
        Availability {
            modal: true,
            ..selected
        },
        Availability {
            saving_settings: true,
            ..selected
        },
    ] {
        assert_eq!(
            keyboard_command(&mut input, &settings, unavailable, false),
            None
        );
        assert_eq!(input.events, std::slice::from_ref(&event));
    }
    assert_eq!(
        keyboard_command(&mut input, &settings, selected, false),
        Some(ExportSelected)
    );
    assert!(input.events.is_empty());
}

#[test]
fn split_shortcuts_consume_composed_keys_only_when_a_split_is_available() {
    let mut input = egui::InputState::default();
    let settings = ShortcutSettings::default();
    let events = vec![
        egui::Event::Key {
            key: Key::U,
            physical_key: Some(Key::L),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::ALT | Modifiers::SHIFT,
        },
        egui::Event::Text("Ł".into()),
    ];
    input.events = events.clone();
    assert_eq!(
        keyboard_command(&mut input, &settings, Availability::default(), false),
        None
    );
    assert_eq!(input.events, events);
    let availability = Availability {
        detached: true,
        can_split: true,
        ..Default::default()
    };
    assert_eq!(
        keyboard_command(&mut input, &settings, availability, false),
        Some(SplitRight)
    );
    assert!(input.events.is_empty());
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
    let target = Id::unique("term");
    shortcuts::request_paste(&ctx, target);
    let paste = egui::Event::Paste("text".into());
    let mut input = egui::RawInput {
        events: vec![paste.clone()],
        ..Default::default()
    };
    let mut viewport = shortcuts::ViewportInput::default();
    let availability = Availability {
        editable: true,
        ..Default::default()
    };
    viewport.update(Some(Id::unique("other term")), availability);
    viewport.restore(&ctx, &mut input, &ShortcutSettings::default());
    assert!(input.events.is_empty());

    viewport.update(Some(target), availability);
    shortcuts::request_paste(&ctx, target);
    input.events.push(paste.clone());
    viewport.restore(&ctx, &mut input, &ShortcutSettings::default());
    assert_eq!(input.events, vec![paste]);
}

#[test]
fn menu_paste_is_delivered_to_the_originating_viewport() {
    let ctx = egui::Context::default();
    let target = Id::unique("root terminal");
    let child_id = egui::ViewportId::from_hash_of("detached terminal");
    let mut root = shortcuts::ViewportInput::default();
    root.update(
        Some(target),
        Availability {
            editable: true,
            terminal_focused: true,
            ..Default::default()
        },
    );
    let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
    ctx.input_mut_for(egui::ViewportId::ROOT, |input| input.modifiers = ctrl);
    let settings = ShortcutSettings {
        paste: "Ctrl+Shift+V".into(),
        ..ShortcutSettings::default()
    };
    shortcuts::request_paste(&ctx, target);

    let other_paste = egui::Event::Paste("child clipboard".into());
    let mut child_input = egui::RawInput {
        viewport_id: child_id,
        events: vec![other_paste.clone()],
        ..Default::default()
    };
    shortcuts::ViewportInput::default().restore(&ctx, &mut child_input, &settings);
    assert_eq!(child_input.events, [other_paste]);

    let requested_paste = egui::Event::Paste("root clipboard".into());
    let mut root_input = egui::RawInput {
        events: vec![requested_paste.clone()],
        ..Default::default()
    };
    root.restore(&ctx, &mut root_input, &settings);
    assert_eq!(root_input.events, [requested_paste]);
}

#[test]
fn delayed_native_paste_does_not_also_trigger_a_clipboard_read() {
    let ctx = egui::Context::default();
    let target = Id::unique("terminal");
    let settings = ShortcutSettings::default();
    let mut viewport = shortcuts::ViewportInput::default();
    viewport.update(
        Some(target),
        Availability {
            editable: true,
            terminal_focused: true,
            ..Default::default()
        },
    );
    shortcuts::request_paste(&ctx, target);

    // The WGPU integration services the request after the next raw input hook.
    let mut waiting = egui::RawInput::default();
    viewport.restore(&ctx, &mut waiting, &settings);
    let text = egui::Event::Paste("clipboard text".into());
    let mut delivered = egui::RawInput {
        events: vec![text.clone()],
        ..Default::default()
    };
    viewport.restore(&ctx, &mut delivered, &settings);
    waiting.events.append(&mut delivered.events);

    assert_eq!(waiting.events, [text]);
}

#[test]
fn clicking_the_edit_menu_keeps_its_original_text_target() {
    let context = egui::Context::default();
    context.enable_accesskit();
    let settings = ShortcutSettings::default();
    let mut menu = Menu::default();
    let mut text = String::from("example");
    let editor = Id::unique("workspace-text");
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
                    &[],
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
    let (_, tree) = frame(vec![]);
    center(&tree, "Settings");
    let paste = center(&tree, "Paste");
    frame(vec![egui::Event::PointerMoved(paste), button(paste, true)]);
    assert_eq!(
        frame(vec![button(paste, false)]).0,
        Some((MenuAction::Command(Paste), Some(editor)))
    );
}

#[test]
fn file_menu_opens_a_recent_workspace_path_with_the_keyboard() {
    use egui::accesskit::{Action, ActionRequest, TreeId};

    let context = egui::Context::default();
    context.enable_accesskit();
    let settings = ShortcutSettings::default();
    let mut menu = Menu::default();
    let recent = ["/workspaces/研究组.json".to_owned()];
    let mut frame = |events, has_recent_workspaces| {
        let mut selected = None;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 420.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                selected = menu.show(
                    ui,
                    &settings,
                    Availability {
                        has_recent_workspaces,
                        ..Default::default()
                    },
                    if has_recent_workspaces { &recent } else { &[] },
                );
            },
        );
        output.textures_delta.clear();
        (selected, output.platform_output.accesskit_update.unwrap())
    };
    let locale = Localizer::current(&context);
    let find = |tree: &egui::accesskit::TreeUpdate, label: &str| {
        tree.nodes.iter().find_map(|(id, node)| {
            node.label()
                .is_some_and(|text| text == label || text.starts_with(&format!("{label} ")))
                .then_some((*id, node.is_disabled()))
        })
    };
    let focus = |node| {
        egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Focus,
            target_node: node,
            target_tree: TreeId::ROOT,
            data: None,
        })
    };
    let enter = || vec![key(Key::Enter, Modifiers::NONE)];
    let tree = frame(vec![], false).1;
    let file = find(&tree, &locale.text("menu-file")).unwrap().0;
    frame(vec![focus(file)], false);
    // New popups publish accessible children after their sizing pass.
    frame(enter(), false);
    let tree = frame(vec![], false).1;
    let header = locale.text(WorkspaceRecent.message());
    let clear = locale.text(WorkspaceClearRecent.message());
    assert!(find(&tree, &header).unwrap().1);
    assert!(find(&tree, &locale.text(WorkspaceSaveAs.message())).is_some());
    assert!(find(&tree, &locale.text(Settings.message())).is_none());
    assert!(find(&tree, &clear).is_none());

    let tree = frame(vec![], true).1;
    let (open_recent, disabled) = find(&tree, &header).unwrap();
    assert!(!disabled);
    frame(vec![focus(open_recent)], true);
    frame(enter(), true);
    let tree = frame(vec![], true).1;
    let path = find(&tree, &recent[0]).unwrap().0;
    assert!(find(&tree, &clear).is_some());
    assert_eq!(tree.focus, path);
    assert_eq!(
        frame(enter(), true).0,
        Some(MenuAction::OpenRecent(recent[0].clone()))
    );
    assert!(find(&frame(vec![], true).1, &clear).is_none());
}
