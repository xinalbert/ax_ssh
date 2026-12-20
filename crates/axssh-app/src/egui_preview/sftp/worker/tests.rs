use std::path::PathBuf;

use axssh_transport::sftp::SftpEntry;

use super::*;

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
fn listing_preserves_real_paths_for_directory_navigation_and_file_transfer() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("z directory")).unwrap();
    std::fs::write(temp.path().join("a file.txt"), "fixture").unwrap();
    let listing = read_local(temp.path().to_str().unwrap()).unwrap();

    let directory = &listing.entries[0];
    assert_eq!(directory.name, "z directory");
    assert!(directory.directory);
    let file = &listing.entries[1];
    assert_eq!(file.name, "a file.txt");
    assert!(file.regular_file);
    assert_eq!(file.size, 7);
    assert_eq!(
        PathBuf::from(&file.path),
        temp.path().canonicalize().unwrap().join("a file.txt")
    );
    assert!(read_local(&file.path).is_err());
}
