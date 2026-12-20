use std::path::Path;
use std::sync::Arc;

use super::super::directory::{Directory, Listing};
use super::*;

fn directory(path: &str) -> Directory {
    let mut directory = Directory::default();
    directory.complete(Listing {
        path: path.to_owned(),
        ..Listing::default()
    });
    directory
}

fn ready_frame() -> Frame {
    Frame {
        local: directory("/local"),
        remote: directory("/remote"),
        ..Frame::default()
    }
}

fn drop_request(frame: &Frame, tab: u64, release_x: f32, final_x: f32) -> Option<Request> {
    let ctx = egui::Context::default();
    let remote_rect = Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(150.0, 160.0));
    let local_rect = Rect::from_min_max(egui::pos2(180.0, 10.0), egui::pos2(320.0, 160.0));
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(340.0, 200.0),
        )),
        events: vec![
            egui::Event::PointerButton {
                pos: egui::pos2(release_x, 90.0),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerMoved(egui::pos2(final_x, 90.0)),
        ],
        ..egui::RawInput::default()
    };
    let mut request = None;
    let mut render = ctx.run_ui(input, |ui| {
        egui::DragAndDrop::set_payload(
            ui.ctx(),
            PaneDrag {
                tab: 12,
                from: Side::Local,
                source_revision: frame.local.revision,
                paths: vec!["/local/report.txt".to_owned()],
                destination: Destination::capture(&frame.remote).unwrap(),
            },
        );
        request = pane_drop(ui, tab, frame, remote_rect, local_rect, Color32::WHITE);
    });
    render.textures_delta.clear();
    request
}

#[test]
fn internal_drop_uses_the_primary_release_on_the_opposite_pane() {
    let frame = ready_frame();
    let request = drop_request(&frame, 12, 80.0, 230.0).unwrap();
    let Request::Selection {
        from,
        source_revision,
        sources,
        destination,
    } = request
    else {
        panic!("pane drag should use the selected-entry transfer");
    };
    assert!(from == Side::Local);
    assert_eq!(source_revision, frame.local.revision);
    assert_eq!(sources, ["/local/report.txt"]);
    assert_eq!(destination.path, "/remote");

    assert!(drop_request(&frame, 12, 230.0, 80.0).is_none());
    assert!(drop_request(&frame, 12, 165.0, 80.0).is_none());
    assert!(drop_request(&frame, 13, 80.0, 230.0).is_none());
}

#[test]
fn a_refresh_invalidates_drag_origins_and_destinations() {
    let mut frame = ready_frame();
    let source = PaneDrag {
        tab: 12,
        from: Side::Remote,
        source_revision: frame.remote.revision,
        paths: vec!["/remote/file.txt".into()],
        destination: Destination::capture(&frame.local).unwrap(),
    };
    assert!(source.matches(12, &frame));
    frame.remote.complete(frame.remote.listing.clone());
    assert!(!source.matches(12, &frame));

    let source = PaneDrag {
        source_revision: frame.remote.revision,
        ..source
    };
    assert!(source.matches(12, &frame));
    frame.local.complete(frame.local.listing.clone());
    assert!(!source.matches(12, &frame));
}

#[derive(Debug)]
struct FileDrop(PathBuf);

impl egui::DroppedFile for FileDrop {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        panic!("the drop UI must not read local files");
    }
}

#[test]
fn native_drop_keeps_only_paths_and_requires_the_original_ready_destination() {
    let mut frame = ready_frame();
    let local_path = std::env::current_dir().unwrap().join("fixture.txt");
    let file: egui::DroppedFileHandle = Arc::new(FileDrop(local_path.clone()));
    let upload = DroppedUpload::capture(&[file.clone(), file.clone()], &frame).unwrap();
    assert!(upload.matches(&frame));
    assert_eq!(upload.paths, [local_path]);
    assert_eq!(upload.destination.path, "/remote");
    frame.remote.complete(frame.remote.listing.clone());
    assert!(!upload.matches(&frame));

    let relative: egui::DroppedFileHandle = Arc::new(FileDrop("fixture.txt".into()));
    assert!(DroppedUpload::capture(&[relative], &frame).is_err());
    assert!(DroppedUpload::capture(&vec![file.clone(); MAX_ENTRIES + 1], &frame).is_err());
    frame.remote.available = false;
    assert!(DroppedUpload::capture(&[file], &frame).is_err());
}

#[test]
fn dragging_a_selected_row_between_rendered_panes_queues_the_selection() {
    use super::super::Pane;
    use super::super::directory::Entry;

    let ctx = egui::Context::default();
    let mut frame = ready_frame();
    frame.local.complete(Listing {
        path: "/local".into(),
        entries: ["a.txt", "b.txt"]
            .into_iter()
            .map(|name| Entry {
                name: name.into(),
                path: format!("/local/{name}"),
                directory: false,
                regular_file: true,
                size: 4,
                modified: String::new(),
            })
            .collect::<Vec<_>>()
            .into(),
        ..Listing::default()
    });
    let mut remote = Pane::default();
    let mut local = Pane {
        displayed_path: "/local".into(),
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
                            12,
                            Side::Remote,
                            &frame.remote,
                            &frame.local,
                            true,
                        ),
                        local.show(
                            &mut columns[1],
                            12,
                            Side::Local,
                            &frame.local,
                            &frame.remote,
                            true,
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
    let row = local_rect.left_top() + egui::vec2(12.0, 9.0);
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
