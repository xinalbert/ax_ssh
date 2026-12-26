use super::*;
use crate::egui_preview::sftp::directory::Listing;
use crate::egui_preview::sftp::drag::pane_drop;
use crate::egui_preview::sftp::transfers::Request;
use egui::{Color32, PointerButton};

fn ready_frame() -> Frame {
    let mut frame = Frame::default();
    for (directory, path) in [(&mut frame.local, "/local"), (&mut frame.remote, "/remote")] {
        directory.complete(Listing {
            path: path.into(),
            ..Listing::default()
        });
    }
    frame
}

#[test]
fn file_row_context_menu_uses_the_same_transfer_request_as_the_toolbar() {
    for (side, directory_path, target_path, label, row_index, idle) in [
        (Side::Local, "/local", "/remote", "Upload", 0, true),
        (Side::Remote, "/remote", "/local", "Download", 2, true),
        (Side::Local, "/local", "/remote", "Upload", 0, false),
    ] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let settings = axssh_config::config::AppSettings::default();
        super::super::super::configure_style(&ctx, &settings);
        let palette = settings.appearance.theme.dark_palette();
        let mut frame = ready_frame();
        let (source, target) = match side {
            Side::Local => (&mut frame.local, &frame.remote),
            Side::Remote => (&mut frame.remote, &frame.local),
        };
        let names = ["a.txt", "b.txt", "folder"];
        let paths = names.map(|name| format!("{directory_path}/{name}"));
        source.complete(Listing {
            path: directory_path.into(),
            entries: names
                .into_iter()
                .zip(&paths)
                .map(|(name, path)| Entry {
                    name: name.into(),
                    path: path.clone(),
                    directory: name == "folder",
                    symlink: false,
                    regular_file: name != "folder",
                    size: 4,
                    modified: String::new(),
                })
                .collect::<Vec<_>>()
                .into(),
            ..Listing::default()
        });
        let source_revision = source.revision;
        let mut pane = Pane {
            current_path: directory_path.into(),
            revision: source_revision,
            selected: paths[..2].iter().cloned().collect(),
            ..Pane::default()
        };
        let mut render = |events| {
            let mut pane_output = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(500.0, 450.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    pane_output = Some(pane.show(
                        ui,
                        (12, side),
                        &frame,
                        idle,
                        &palette,
                        &mut Icons::default(),
                    ));
                },
            );
            output.textures_delta.clear();
            (
                pane_output.unwrap(),
                output.platform_output.accesskit_update.unwrap(),
            )
        };
        let (pane_output, _) = render(vec![]);
        let row = pane_output.drop_rect.left_top() + vec2(70.0, ROW * (row_index as f32 + 0.5));
        let right_click = |pressed| egui::Event::PointerButton {
            pos: row,
            button: PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let (output, _) = render(vec![
            egui::Event::PointerMoved(row),
            right_click(true),
            right_click(false),
        ]);
        assert!(output.intent.is_none());
        let (output, tree) = render(vec![]);
        assert!(output.intent.is_none());
        let (id, action) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap();
        assert_eq!(action.is_disabled(), !idle);
        let (output, _) = render(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: *id,
                data: None,
            },
        )]);
        if !idle {
            assert!(output.intent.is_none());
            continue;
        }
        let Some(Intent::Transfer(Request::Selection {
            from,
            source_revision: revision,
            mut sources,
            destination,
        })) = output.intent
        else {
            panic!("{label} did not submit a transfer");
        };
        sources.sort();
        assert!(from == side);
        assert_eq!(revision, source_revision);
        assert_eq!(destination.path, target_path);
        assert!(destination.matches(target));
        if row_index == 0 {
            assert_eq!(sources, paths[..2]);
        } else {
            assert_eq!(sources, paths[2..]);
        }
    }
}

#[test]
fn dragging_a_selected_row_between_rendered_panes_queues_the_selection() {
    let ctx = egui::Context::default();
    let settings = axssh_config::config::AppSettings::default();
    super::super::super::configure_style(&ctx, &settings);
    let mut frame = ready_frame();
    frame.local.complete(Listing {
        path: "/local".into(),
        entries: ["a.txt", "b.txt"]
            .into_iter()
            .map(|name| Entry {
                name: name.into(),
                path: format!("/local/{name}"),
                directory: false,
                symlink: false,
                regular_file: true,
                size: 4,
                modified: String::new(),
            })
            .collect::<Vec<_>>()
            .into(),
        ..Listing::default()
    });
    let palette = axssh_config::config::ThemePalette::default();
    let mut remote = Pane::default();
    let mut local = Pane {
        current_path: "/local".into(),
        input: "/local".into(),
        revision: frame.local.revision,
        selected: ["/local/a.txt".into(), "/local/b.txt".into()].into(),
        ..Pane::default()
    };
    let mut render = |events| {
        let mut result = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(850.0, 550.0),
                )),
                events,
                ..egui::RawInput::default()
            },
            |ui| {
                let (remote, local) = ui.columns(2, |columns| {
                    (
                        remote.show(
                            &mut columns[0],
                            (12, Side::Remote),
                            &frame,
                            true,
                            &palette,
                            &mut Icons::default(),
                        ),
                        local.show(
                            &mut columns[1],
                            (12, Side::Local),
                            &frame,
                            true,
                            &palette,
                            &mut Icons::default(),
                        ),
                    )
                });
                let request = pane_drop(
                    ui,
                    12,
                    &frame,
                    remote.drop_rect,
                    local.drop_rect,
                    Color32::WHITE,
                );
                result = Some((remote.drop_rect, local.drop_rect, request));
            },
        );
        output.textures_delta.clear();
        result.unwrap()
    };

    let (remote_rect, local_rect, _) = render(Vec::new());
    let row = local_rect.left_top() + egui::vec2(70.0, 15.0);
    let press = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let target = remote_rect.center();
    render(vec![egui::Event::PointerMoved(row), press(row, true)]);
    render(vec![egui::Event::PointerMoved(target)]);
    let (_, _, request) = render(vec![press(target, false)]);
    let Some(Request::Selection {
        from: Side::Local,
        mut sources,
        ..
    }) = request
    else {
        panic!("the rendered local row did not start a drag");
    };
    sources.sort();
    assert_eq!(sources, ["/local/a.txt", "/local/b.txt"]);
}

#[test]
fn pane_keeps_the_hidden_filter_out_of_bulk_uploads() {
    let ctx = egui::Context::default();
    let settings = axssh_config::config::AppSettings::default();
    super::super::super::configure_style(&ctx, &settings);
    let palette = settings.appearance.theme.dark_palette();
    let mut frame = ready_frame();
    frame.local.complete(Listing {
        path: "/local".into(),
        entries: [".hidden", "visible"]
            .map(|name| Entry {
                name: name.into(),
                path: format!("/local/{name}"),
                directory: false,
                symlink: false,
                regular_file: true,
                size: 4,
                modified: String::new(),
            })
            .to_vec()
            .into(),
        ..Listing::default()
    });
    let mut local = Pane {
        show_hidden: true,
        ..Pane::default()
    };
    let mut render = |events| {
        let mut result = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 450.0))),
                events,
                ..egui::RawInput::default()
            },
            |ui| {
                let pane = local.show(
                    ui,
                    (12, Side::Local),
                    &frame,
                    true,
                    &palette,
                    &mut Icons::default(),
                );
                result = Some(pane);
            },
        );
        output.textures_delta.clear();
        result.unwrap()
    };

    let pane = render(Vec::new());
    let origin = pane.drop_rect.left_top() - vec2(0.0, TOOLBAR + PATH_BAR + ROW);
    let click = |pos| {
        let pointer = |pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        vec![
            egui::Event::PointerMoved(pos),
            pointer(true),
            pointer(false),
        ]
    };

    render(click(origin + vec2(16.0, TOOLBAR + PATH_BAR + ROW / 2.0)));
    render(click(origin + vec2(500.0 - 264.0, TOOLBAR / 2.0)));
    let result = render(click(origin + vec2(500.0 - 52.0, TOOLBAR / 2.0)));
    let Some(Intent::Transfer(Request::Selection { sources, .. })) = result.intent else {
        panic!("the pane did not submit the visible selection");
    };
    assert_eq!(sources, ["/local/visible"]);
}

#[test]
fn remote_address_editor_displays_and_accepts_native_windows_paths() {
    let ctx = egui::Context::default();
    let settings = axssh_config::config::AppSettings::default();
    super::super::super::configure_style(&ctx, &settings);
    let palette = settings.appearance.theme.dark_palette();
    let mut frame = ready_frame();
    frame.remote_home = "/G:/Users/alice".into();
    frame.remote.complete(Listing {
        path: "/G:/albertxin/2026/mol_vs".into(),
        ..Listing::default()
    });
    let mut pane = Pane::default();
    pane.sync(&frame.remote);
    pane.start_editing(Side::Remote);
    assert_eq!(pane.input, r"G:\albertxin\2026\mol_vs");
    frame.remote.complete(Listing {
        path: "/".into(),
        ..Listing::default()
    });
    pane.sync(&frame.remote);
    pane.start_editing(Side::Remote);
    pane.input.clear();
    let mut intent = None;
    for events in [
        vec![],
        vec![
            egui::Event::Paste(r#""D:\Program Files/示例""#.into()),
            egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    ] {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(236.0, 350.0))),
                events,
                ..egui::RawInput::default()
            },
            |ui| {
                let output = pane.show(
                    ui,
                    (12, Side::Remote),
                    &frame,
                    true,
                    &palette,
                    &mut Icons::default(),
                );
                intent = output.intent;
            },
        );
        output.textures_delta.clear();
    }
    let Some(Intent::Navigate(Side::Remote, Navigate::Open(path))) = intent else {
        panic!("Enter did not submit the directory");
    };
    assert_eq!(path, "/D:/Program Files/示例");
}

#[test]
fn a_same_directory_refresh_preserves_the_address_draft() {
    let mut frame = ready_frame();
    let mut pane = Pane::default();
    pane.sync(&frame.remote);
    pane.start_editing(Side::Remote);
    pane.input = "/other/path".into();

    frame.remote.complete(frame.remote.listing.clone());
    pane.sync(&frame.remote);
    assert!(pane.editing);
    assert_eq!(pane.input, "/other/path");

    frame.remote.complete(Listing {
        path: "/new".into(),
        ..Listing::default()
    });
    pane.sync(&frame.remote);
    assert!(!pane.editing);
    assert_eq!(pane.input, "/new");
}
