use super::*;
use crate::app::sftp::directory::Listing;

#[test]
fn short_transfer_panel_scrolls_the_last_task_fully_into_view() {
    use eframe::egui::{self, Event, Rect, pos2, vec2};

    use crate::app::sftp::{transfer_panel, widgets::region, worker::Frame};

    let ctx = egui::Context::default();
    crate::app::configure_style(&ctx, &Default::default());
    let bounds = Rect::from_min_size(pos2(0.0, 0.0), vec2(620.0, 120.0));
    let mut batch = Batch::new(Side::Remote, "/local".into(), Vec::new(), 16);
    for index in 0..16 {
        batch.rows.push(Row::new(
            Uuid::new_v4(),
            format!("task-{index:02}"),
            "/local".into(),
            false,
            1,
            None,
        ));
    }
    let frame = Frame {
        batch: Some(batch.view()),
        ..Default::default()
    };
    let mut time = 0.0;
    let mut filter = transfer_panel::Filter::Active;
    let mut render = |events| {
        time += 1.0 / 60.0;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                let mut panel = region(ui, bounds, "transfer-panel-test");
                transfer_panel::show(&mut panel, &frame, &mut filter, &Default::default());
            },
        );
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .find_map(|shape| match shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "task-15" => Some((
                    shape.clip_rect,
                    text.galley.rect.translate(text.pos.to_vec2()),
                )),
                _ => None,
            })
    };
    assert!(render(vec![]).is_none());
    render(vec![Event::PointerMoved(pos2(180.0, 90.0))]);
    for _ in 0..12 {
        render(vec![Event::MouseWheel {
            source: egui::MouseWheelSource::Unknown,
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -160.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        }]);
    }
    let (clip, text) = render(vec![]).expect("last task was drawn after scrolling");
    assert!(clip.contains_rect(text), "{text:?} exceeds {clip:?}");
}

#[test]
fn conflict_dialog_routes_choices_to_the_displayed_file() {
    use eframe::egui::{self, accesskit};

    use crate::app::sftp::{conflict, worker};

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::app::configure_style(&ctx, &Default::default());
    let mut batch = Batch::new(Side::Remote, "/local".into(), Vec::new(), 2);
    let id = Uuid::new_v4();
    let mut row = Row::new(
        id,
        "report.txt".into(),
        "/local/report.txt".into(),
        false,
        1,
        None,
    );
    row.conflict = true;
    batch.rows.push(row);
    let frame = worker::Frame {
        batch: Some(batch.view()),
        ..Default::default()
    };
    let mut prompt = conflict::Prompt::default();
    let mut render = |events| {
        let mut intent = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(520.0, 360.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let pending = prompt.pending(&frame).unwrap();
                intent = prompt.show(ui.ctx(), 1, pending, None, egui::Color32::BLACK);
            },
        );
        output.textures_delta.clear();
        (intent, output.platform_output.accesskit_update.unwrap())
    };
    render(vec![]);
    let (intent, tree) = render(vec![]);
    assert!(intent.is_none());
    let widget = |label| {
        tree.nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap()
    };
    let (overwrite_id, overwrite) = widget("Overwrite");
    let overwrite = overwrite.bounds().unwrap();
    let skip = widget("Skip").1.bounds().unwrap();
    let keep = widget("Keep both").1.bounds().unwrap();
    assert!(skip.x1 <= keep.x0 && keep.x1 <= overwrite.x0);
    assert!((skip.y0 - overwrite.y0).abs() < 1.0);
    let click = |target_node| {
        egui::Event::AccessKitActionRequest(accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node,
            data: None,
        })
    };
    let (apply_id, apply) = widget("Apply to this batch");
    assert!(apply.bounds().unwrap().y1 < skip.y0);
    assert!(render(vec![click(*apply_id)]).0.is_none());
    assert!(matches!(
        render(vec![click(*overwrite_id)]).0,
        Some(worker::Intent::Resolve { id: target, choice: SftpConflictChoice::Overwrite, apply_to_batch: true })
            if target == id
    ));
    let escape = |repeat| egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat,
        modifiers: egui::Modifiers::NONE,
    };
    assert!(matches!(
        render(vec![escape(false)]).0,
        Some(worker::Intent::Resolve { id: target, choice: SftpConflictChoice::Skip, apply_to_batch: false })
            if target == id
    ));
    assert!(render(vec![escape(true)]).0.is_none());
}

fn folder(path: &str, entries: Vec<Entry>) -> Directory {
    let mut directory = Directory::default();
    directory.complete(Listing {
        path: path.into(),
        entries: Arc::new(entries),
        ..Listing::default()
    });
    directory
}

fn entry(path: &str, directory: bool) -> Entry {
    Entry {
        name: path.rsplit('/').next().unwrap().into(),
        path: path.into(),
        directory,
        symlink: false,
        regular_file: !directory,
        size: 1,
        modified: String::new(),
    }
}

#[test]
fn batch_revalidates_the_selection_and_destination_and_deduplicates_entries() {
    let local = folder("/local", Vec::new());
    let remote = folder(
        "/remote",
        vec![
            entry("/remote/folder", true),
            entry("/remote/file", false),
            entry("/remote/file", false),
            entry("/remote/.DS_Store", false),
        ],
    );
    let request = |revision, target: &str| Request::Selection {
        from: Side::Remote,
        source_revision: revision,
        sources: vec![
            "/remote/folder".into(),
            "/remote/file".into(),
            "/remote/.DS_Store".into(),
        ],
        destination: Destination::capture(&folder(target, Vec::new())).unwrap(),
    };
    assert!(Batch::start(request(0, "/local"), &local, &remote, &[], 2).is_err());
    assert!(
        Batch::start(
            request(remote.revision, "/elsewhere"),
            &local,
            &remote,
            &[],
            2
        )
        .is_err()
    );
    let batch = Batch::start(
        request(remote.revision, "/local"),
        &local,
        &remote,
        &[".DS_Store".into()],
        2,
    )
    .unwrap();
    let view = batch.view();
    assert_eq!(view.row_count(), 2);
    assert!(view.row_at(0).unwrap().directory);
    assert!(view.row_at(1).is_some());
    assert!(view.row_at(2).is_none());
}

#[tokio::test]
async fn recursive_download_keeps_the_batch_until_the_final_root_summary() {
    let local = folder("/local", Vec::new());
    let remote = folder("/remote", vec![entry("/remote/folder", true)]);
    let mut batch = Batch::start(
        Request::Selection {
            from: Side::Remote,
            source_revision: remote.revision,
            sources: vec!["/remote/folder".into()],
            destination: Destination::capture(&local).unwrap(),
        },
        &local,
        &remote,
        &[],
        1,
    )
    .unwrap();
    assert!(matches!(batch.next().await, Input::Download));
    let root = batch.downloads[0].row.clone();
    let root_id = root.id;
    batch.next_download += 1;
    batch.rows.push(root);
    let child = Uuid::new_v4();
    let queue = SftpTransferEvent::Queued {
        transfer_id: child,
        root_transfer_id: Some(root_id),
        remote_path: "/remote/folder/nested.txt".into(),
        local_path: Some("/local/folder/nested.txt".into()),
        upload: false,
        name: "nested.txt".into(),
        total_bytes: 4,
    };
    let mut history = History::default();
    assert!(batch.event(queue, &mut history));
    assert_eq!(batch.rows[1].target, "/local/folder/nested.txt");
    assert!(!batch.event(
        SftpTransferEvent::Cancelled {
            transfer_id: Uuid::new_v4()
        },
        &mut history
    ));
    assert!(batch.event(
        SftpTransferEvent::Completed {
            transfer_id: child,
            local_path: "/local/folder/nested.txt".into(),
            total_bytes: 4,
        },
        &mut history
    ));
    assert_eq!(history.rows()[0].name, "nested.txt");
    assert!(matches!(history.rows()[0].result, Outcome::Success));
    assert!(!batch.ready_to_finish());
    assert!(batch.event(
        SftpTransferEvent::DiscoveryFinished {
            transfer_id: root_id,
            discovered_files: 1,
            skipped_entries: 0,
            filtered_entries: 1,
            skipped_files: 0,
            failed_files: 0,
            cancelled: false,
            message: None,
        },
        &mut history
    ));
    assert!(batch.ready_to_finish());
    assert_eq!(history.rows().len(), 1);
    assert!(batch.finish().is_none());
}

#[test]
fn directory_scan_failure_is_retained_in_transfer_history() {
    let mut batch = Batch::new(Side::Remote, "/local".into(), Vec::new(), 1);
    let id = Uuid::new_v4();
    batch.rows.push(Row::new(
        id,
        "folder".into(),
        "/local/folder".into(),
        true,
        0,
        None,
    ));
    let mut history = History::default();
    let error = "cannot read remote download directory";
    assert!(batch.event(
        SftpTransferEvent::DiscoveryFinished {
            transfer_id: id,
            discovered_files: 2,
            skipped_entries: 1,
            filtered_entries: 1,
            skipped_files: 0,
            failed_files: 0,
            cancelled: false,
            message: Some(error.into()),
        },
        &mut history,
    ));
    assert!(batch.ready_to_finish());
    assert_eq!(history.rows()[0].name, "folder");
    assert!(matches!(&history.rows()[0].result, Outcome::Failed(issue) if issue == error));
}

#[tokio::test]
async fn download_history_records_the_published_keep_both_filename() {
    let local = folder("/local", Vec::new());
    let remote = folder("/remote", vec![entry("/remote/document.txt", false)]);
    let mut batch = Batch::start(
        Request::Selection {
            from: Side::Remote,
            source_revision: remote.revision,
            sources: vec!["/remote/document.txt".into()],
            destination: Destination::capture(&local).unwrap(),
        },
        &local,
        &remote,
        &[],
        1,
    )
    .unwrap();
    let queued = batch.view();
    assert_eq!(queued.row_at(0).unwrap().name, "document.txt");
    assert!(matches!(batch.next().await, Input::Download));
    let row = batch.downloads[0].row.clone();
    let transfer_id = row.id;
    batch.next_download += 1;
    batch.rows.push(row);
    assert_eq!(batch.view().row_count(), 1);
    assert_eq!(
        batch.view().row_at(0).unwrap().id,
        queued.row_at(0).unwrap().id
    );
    let path = "/local/document (1).txt";
    let mut history = History::default();

    assert!(batch.event(
        SftpTransferEvent::Completed {
            transfer_id,
            local_path: path.into(),
            total_bytes: 1,
        },
        &mut history
    ));
    assert!(batch.ready_to_finish());
    assert_eq!(history.rows()[0].name, "document (1).txt");
    assert_eq!(history.rows()[0].target, path);
    assert!(matches!(history.rows()[0].result, Outcome::Success));

    assert!(batch.finish().is_none());
}

#[tokio::test]
async fn nested_upload_uses_the_shared_scan_and_releases_backpressure_on_cancel() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("folder");
    let nested = root.join("subdir");
    std::fs::create_dir_all(&nested).unwrap();
    for index in 0..40 {
        std::fs::write(nested.join(format!("file-{index}.txt")), "fixture").unwrap();
    }
    let root_text = root.to_str().unwrap();
    let local = folder(temp.path().to_str().unwrap(), vec![entry(root_text, true)]);
    let remote = folder("/remote", Vec::new());
    let mut batch = Batch::start(
        Request::Selection {
            from: Side::Local,
            source_revision: local.revision,
            sources: vec![root_text.into()],
            destination: Destination::capture(&remote).unwrap(),
        },
        &local,
        &remote,
        &[],
        2,
    )
    .unwrap();
    let Input::Upload(file) = batch.next().await else {
        panic!("expected an uploaded file in the discovered subtree");
    };
    assert!(file.remote_path.starts_with("/remote/folder/subdir/file-"));
    assert_eq!(
        file.remote_directories,
        ["/remote/folder", "/remote/folder/subdir"]
    );
    batch.stop_feed();
    tokio::time::timeout(std::time::Duration::from_secs(5), batch.join())
        .await
        .unwrap();
}

#[tokio::test]
async fn dropped_files_outside_the_local_pane_use_the_existing_upload_batch() {
    let temp = tempfile::tempdir().unwrap();
    let dropped = temp.path().join("document.txt");
    std::fs::write(&dropped, b"content").unwrap();
    let local = Directory::default();
    let mut remote = folder("/remote", Vec::new());
    let destination = Destination::capture(&remote).unwrap();
    let mut batch = Batch::start(
        Request::DroppedUpload {
            paths: vec![dropped.clone()],
            destination: destination.clone(),
        },
        &local,
        &remote,
        &[],
        2,
    )
    .unwrap();
    let Input::Upload(file) = batch.next().await else {
        panic!("expected the explicitly dropped file in the upload batch");
    };
    assert_eq!(file.remote_path, "/remote/document.txt");
    assert_eq!(file.local_path, dropped);
    batch.stop_feed();
    batch.join().await;

    remote.complete(remote.listing.clone());
    assert!(
        Batch::start(
            Request::DroppedUpload {
                paths: vec![dropped],
                destination,
            },
            &local,
            &remote,
            &[],
            2,
        )
        .is_err()
    );
}

#[test]
fn transfer_history_is_bounded_and_publishes_owned_snapshots() {
    let mut history = History::default();
    let row = |index: usize| {
        Row::new(
            Uuid::nil(),
            format!("file-{index}"),
            "/target".into(),
            false,
            10,
            None,
        )
    };
    history.push(row(0), Outcome::Failed("fixture failure".into()));
    let first = history.clone();
    for index in 1..=HISTORY_LIMIT {
        history.push(row(index), Outcome::Success);
    }
    assert_eq!(history.rows().len(), HISTORY_LIMIT);
    assert_eq!(history.rows().back().unwrap().name, "file-1");
    assert!(
        matches!(&first.rows()[0].result, Outcome::Failed(error) if error == "fixture failure")
    );
    history.clear();
    assert!(history.rows().is_empty());
    assert_eq!(first.rows()[0].name, "file-0");
}
