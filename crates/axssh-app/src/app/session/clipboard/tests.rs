use std::borrow::Cow;

use super::*;

fn image() -> arboard::ImageData<'static> {
    arboard::ImageData {
        width: 1,
        height: 1,
        bytes: Cow::Borrowed(&[255, 0, 0, 255]),
    }
}

#[tokio::test]
async fn local_attachment_is_a_png_and_removed_on_session_shutdown() {
    let Paste::LocalImage(file) = prepare_image(image(), true, true).unwrap() else {
        panic!("expected local attachment");
    };
    let path = file.path().to_owned();
    assert!(
        std::fs::read(&path)
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n")
    );
    let clipboard = Clipboard {
        files: vec![file],
        ..Default::default()
    };
    clipboard.shutdown().await;
    assert!(!path.exists());
    assert!(!path.parent().unwrap().exists());
}

#[test]
fn remote_attachment_prepares_png_bytes_and_local_capacity_is_bounded() {
    let Paste::RemoteImage(bytes) = prepare_image(image(), false, false).unwrap() else {
        panic!("expected remote attachment payload");
    };
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(prepare_image(image(), true, false).is_err());
}

#[test]
fn attachment_paths_are_quoted_and_cannot_submit_a_line() {
    assert_eq!(
        attachment_text("/tmp/input.png").as_deref(),
        Some("/tmp/input.png")
    );
    assert_eq!(
        attachment_text("/tmp/a b'c.png").as_deref(),
        Some("'/tmp/a b'\\''c.png'")
    );
    assert!(attachment_text("/tmp/a\ncommand").is_none());
}
