use std::path::PathBuf;

use axssh_transport::sftp::SftpEntry;

use super::*;
use crate::file_icons::FileIconKey;

fn page(id: Option<u64>, path: &str, name: &str, append: bool) -> SftpBrowserEvent {
    SftpBrowserEvent::DirectoryPage {
        request_id: id,
        path: path.into(),
        entries: vec![SftpEntry {
            name: name.into(),
            path: format!("{path}/{name}"),
            is_dir: false,
            is_symlink: false,
            size: 1024,
            modified: None,
        }],
        append,
        has_more: true,
        truncated: false,
    }
}

#[test]
fn open_sftp_worker_applies_updated_filters_and_finishes_silently() {
    use super::super::transfers::Destination;

    let mut frame = Frame::default();
    frame.local.complete(Listing {
        path: "/local".into(),
        ..Listing::default()
    });
    browser_event(&mut frame.remote, page(None, "/remote", "cache.tmp", false));
    let request = || Request::Selection {
        from: Side::Remote,
        source_revision: frame.remote.revision,
        sources: vec!["/remote/cache.tmp".into()],
        destination: Destination::capture(&frame.local).unwrap(),
    };
    let (published, filters) = watch::channel(Arc::<[String]>::from([]));
    let policy = SftpTransferPolicy::normalized(2, 0);

    let mut first = None;
    start_batch(&mut first, request(), &frame, &filters, policy).unwrap();
    published.send_replace(vec!["*.tmp".into()].into());

    let mut next = None;
    start_batch(&mut next, request(), &frame, &filters, policy).unwrap();
    assert_eq!(first.unwrap().view().row_count(), 1);
    assert!(next.as_ref().unwrap().ready_to_finish());
    frame.transfer_message = Some("Earlier transfer error".into());
    finish_batch(&mut next, &mut frame, &mut DirectoryRefresh::default());
    assert!(next.is_none());
    assert!(frame.transfer_message.is_none());
    assert!(frame.history.rows().is_empty());
    assert_eq!(frame.remote.listing.entries[0].name, "cache.tmp");
}

#[test]
fn navigation_and_paging_apply_only_the_matching_response() {
    let mut directory = Directory::default();
    browser_event(&mut directory, page(None, "/remote", "first", false));
    assert_eq!(
        directory.request(Side::Remote, Navigate::More, 4),
        Some(("/remote".into(), true))
    );
    browser_event(&mut directory, page(Some(3), "/remote", "stale", true));
    assert_eq!(directory.listing.entries.len(), 1);
    assert!(directory.pending.is_some());
    browser_event(&mut directory, page(Some(4), "/remote", "second", true));
    assert_eq!(directory.listing.entries.len(), 2);
    assert!(directory.pending.is_none());

    directory.request(Side::Remote, Navigate::Open("/next".into()), 5);
    browser_event(&mut directory, page(Some(5), "/next", "file", false));
    assert_eq!(
        directory.request(Side::Remote, Navigate::Back, 6),
        Some(("/remote".into(), false))
    );
    browser_event(
        &mut directory,
        SftpBrowserEvent::Failed {
            request_id: Some(6),
            message: "Server denied access".into(),
        },
    );
    assert_eq!(directory.listing.path, "/next");
    assert!(directory.can_go_back());
    assert!(!directory.can_go_forward());

    directory.request(Side::Remote, Navigate::Back, 7);
    browser_event(&mut directory, page(Some(7), "/remote", "first", false));
    assert_eq!(
        directory.request(Side::Remote, Navigate::Forward, 8),
        Some(("/next".into(), false))
    );

    browser_event(&mut directory, SftpBrowserEvent::Closed);
    assert!(!directory.available);
    assert!(directory.pending.is_none());
    browser_event(&mut directory, page(None, "/remote", "first", false));
    assert!(directory.available);
    assert_eq!(directory.listing.path, "/remote");
}

#[test]
fn terminal_file_location_waits_for_its_parent_and_later_page() {
    let mut frame = Frame::default();
    let position = SourcePosition {
        line: 42,
        column: Some(7),
    };
    let mut source = None;
    let mut location = Some(Location::Path(FileTarget {
        path: "/remote/report.txt".into(),
        position: Some(position),
    }));
    assert!(Location::next(&mut location, &mut frame, 1, &mut source).is_none());
    browser_event(&mut frame.remote, page(None, "/home", "first", false));
    let action = Location::next(&mut location, &mut frame, 1, &mut source).unwrap();
    assert_eq!(
        frame.remote.request(Side::Remote, action, 1),
        Some(("/remote".into(), false))
    );
    browser_event(
        &mut frame.remote,
        page(Some(99), "/elsewhere", "report.txt", false),
    );
    assert!(Location::next(&mut location, &mut frame, 2, &mut source).is_none());
    browser_event(
        &mut frame.remote,
        page(Some(1), "/remote", "something.txt", false),
    );
    let action = Location::next(&mut location, &mut frame, 2, &mut source).unwrap();
    assert_eq!(
        frame.remote.request(Side::Remote, action, 2),
        Some(("/remote".into(), true))
    );
    browser_event(
        &mut frame.remote,
        page(Some(2), "/remote", "report.txt", true),
    );
    assert!(Location::next(&mut location, &mut frame, 3, &mut source).is_none());
    assert!(location.is_none());
    assert_eq!(frame.located_file, Some((3, "/remote/report.txt".into())));
    assert_eq!(source, Some(("/remote/report.txt".into(), position)));
}

#[test]
fn terminal_directory_location_enters_the_remote_directory() {
    let mut frame = Frame::default();
    browser_event(&mut frame.remote, page(None, "/home", "first", false));
    let mut location = Some(Location::Path(FileTarget {
        path: "/remote/results".into(),
        position: None,
    }));
    let parent = Location::next(&mut location, &mut frame, 1, &mut None).unwrap();
    frame.remote.request(Side::Remote, parent, 1).unwrap();
    let mut result = page(Some(1), "/remote", "results", false);
    if let SftpBrowserEvent::DirectoryPage { entries, .. } = &mut result {
        entries[0].is_dir = true;
    }
    browser_event(&mut frame.remote, result);
    let action = Location::next(&mut location, &mut frame, 2, &mut None).unwrap();
    assert_eq!(
        frame.remote.request(Side::Remote, action, 2),
        Some(("/remote/results".into(), false))
    );
    assert!(location.is_none());
    assert!(frame.located_file.is_none());
}

#[test]
fn listing_preserves_real_paths_for_directory_navigation_and_file_transfer() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("z directory")).unwrap();
    std::fs::write(temp.path().join("a file.txt"), "fixture").unwrap();
    let listing = read_local(temp.path().to_str().unwrap()).unwrap();

    let directory = &listing.entries[0];
    assert_eq!(directory.name, "z directory");
    assert!(directory.directory);
    assert_eq!(directory.icon_key(), FileIconKey::Folder);
    let file = &listing.entries[1];
    assert_eq!(file.name, "a file.txt");
    assert!(file.regular_file);
    assert_eq!(file.icon_key(), FileIconKey::Extension("txt".into()));
    assert_eq!(file.size, 7);
    assert_eq!(
        PathBuf::from(&file.path),
        temp.path().canonicalize().unwrap().join("a file.txt")
    );
    assert!(read_local(&file.path).is_err());
}

#[cfg(unix)]
#[test]
fn local_listing_uses_the_link_icon_for_a_symlink_to_a_directory() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("folder")).unwrap();
    std::os::unix::fs::symlink("folder", temp.path().join("link.PDF")).unwrap();
    let listing = read_local(temp.path().to_str().unwrap()).unwrap();
    let link = listing
        .entries
        .iter()
        .find(|entry| entry.name == "link.PDF")
        .unwrap();

    assert_eq!(link.icon_key(), FileIconKey::Symlink);
    assert!(!link.transferable());
}

#[test]
fn remote_listing_preserves_type_hints_for_file_icons() {
    let mut directory = Directory::default();
    let mut event = page(None, "/remote", "report.PDF", false);
    let SftpBrowserEvent::DirectoryPage { entries, .. } = &mut event else {
        panic!("expected a directory page");
    };
    entries.extend([
        SftpEntry {
            name: "folder.txt".into(),
            path: "/remote/folder.txt".into(),
            is_dir: true,
            is_symlink: false,
            size: 0,
            modified: None,
        },
        SftpEntry {
            name: "shortcut.txt".into(),
            path: "/remote/shortcut.txt".into(),
            is_dir: false,
            is_symlink: true,
            size: 0,
            modified: None,
        },
    ]);
    browser_event(&mut directory, event);
    let key = |name| {
        directory
            .listing
            .entries
            .iter()
            .find(|entry| entry.name == name)
            .unwrap()
            .icon_key()
    };

    assert_eq!(key("folder.txt"), FileIconKey::Folder);
    assert_eq!(key("shortcut.txt"), FileIconKey::Symlink);
    assert_eq!(key("report.PDF"), FileIconKey::Extension("pdf".into()));
}

#[test]
fn new_folder_uses_the_captured_directory_and_rejects_stale_targets() {
    let mut directory = Directory::default();
    browser_event(&mut directory, page(None, "/G:/work", "first", false));
    let destination = Destination::capture(&directory).unwrap();
    assert_eq!(
        folder_path(&directory, &destination, " 项目资料 ").unwrap(),
        "/G:/work/项目资料"
    );
    assert!(folder_path(&directory, &destination, "../elsewhere").is_err());

    assert!(directory.request(Side::Remote, Navigate::Up, 1).is_some());
    assert!(folder_path(&directory, &destination, "new").is_err());
    browser_event(&mut directory, page(Some(1), "/G:", "work", false));
    assert!(folder_path(&directory, &destination, "new").is_err());

    browser_event(&mut directory, page(None, "/G:/work", "first", false));
    assert!(folder_path(&directory, &destination, "new").is_err());
}

#[tokio::test(start_paused = true)]
async fn destination_refresh_coalesces_and_waits_for_a_pending_read() {
    let mut directory = Directory::default();
    let listing = Listing {
        path: "/target".into(),
        ..Listing::default()
    };
    directory.complete(listing.clone());
    let mut refresh = DirectoryRefresh::default();
    let now = Instant::now();
    refresh.queue(&directory, &listing.path, DOWNLOAD_REFRESH_DELAY);
    tokio::time::advance(Duration::from_millis(100)).await;
    refresh.queue(&directory, &listing.path, DOWNLOAD_REFRESH_DELAY);
    assert_eq!(refresh.deadline().unwrap(), now + DOWNLOAD_REFRESH_DELAY);

    assert!(
        directory
            .request(Side::Local, Navigate::Refresh, 1)
            .is_some()
    );
    wait_for_refresh(refresh.deadline()).await;
    assert!(!refresh.take_due(&directory, Instant::now()));
    directory.complete(listing.clone());
    assert!(refresh.take_due(&directory, Instant::now()));
    assert!(!refresh.take_due(&directory, Instant::now()));

    refresh.queue(&directory, &listing.path, Duration::ZERO);
    refresh.queue(&directory, "/unrelated", Duration::ZERO);
    assert!(refresh.take_due(&directory, Instant::now()));

    assert!(
        directory
            .request(Side::Local, Navigate::Open("/next".into()), 2)
            .is_some()
    );
    refresh.queue(&directory, &listing.path, Duration::ZERO);
    refresh.queue(&directory, "/next", Duration::ZERO);
    refresh.queue(&directory, "/unrelated", Duration::ZERO);
    assert!(!refresh.take_due(&directory, Instant::now()));
    directory.complete(Listing {
        path: "/next".into(),
        ..Listing::default()
    });
    assert!(refresh.take_due(&directory, Instant::now()));
    assert!(refresh.deadline().is_none());
}
