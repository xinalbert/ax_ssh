//! Regression samples for terminal OSC extensions through the live VTE parser.

use base64::engine::general_purpose::STANDARD;
use image::ImageEncoder;

use super::*;

#[test]
fn osc_extensions_notifications_distinguish_progress_and_reassemble_kitty_text() {
    let mut model = TerminalModel::new(20, 4, 20);
    model.process(b"\x1b]9;4;1;42\x07");
    assert!(model.shell_progress().is_some());
    assert_eq!(model.take_desktop_notification(), None);

    model.process(b"\x1b]9;Build done\x07");
    assert_eq!(
        model.take_desktop_notification().unwrap().body,
        "Build done"
    );
    model.process(b"\x1b]777;notify;Build;complete; 42\x1b\\");
    let notice = model.take_desktop_notification().unwrap();
    assert_eq!(
        (notice.title.as_str(), notice.body.as_str()),
        ("Build", "complete; 42")
    );

    for byte in b"\x1b]99;i=abc:d=0;Task\x1b\\\x1b]99;i=abc:p=body:e=1;RG9uZQ==\x07" {
        model.process(std::slice::from_ref(byte));
    }
    let notice = model.take_desktop_notification().unwrap();
    assert_eq!(
        (notice.title.as_str(), notice.body.as_str()),
        ("Task", "Done")
    );
    model.process(b"\x1b]99;i=chunk:e=1:d=0;5\x07\x1b]99;i=chunk:e=1;Lit\x07");
    assert_eq!(model.take_desktop_notification().unwrap().title, "中");
    assert_eq!(
        model.process_with_responses(b"\x1b]99;i=query:p=?;\x07"),
        [b"\x1b]99;i=query:p=?;p=title,body:o=always\x1b\\".as_slice()],
    );
    model.process(b"\x1b]99;i=abc:d=0;Old title\x07");
    model.clear_shell_integration();
    model.process(b"\x1b]99;i=abc:p=body;New stream\x07");
    assert!(model.take_desktop_notification().unwrap().title.is_empty());

    model.process(b"\x1b]9;9;other extension\x07\x1b]9;disallowed\x01text\x07");
    assert_eq!(model.take_desktop_notification(), None);
}

#[test]
fn osc_extensions_sized_text_reserves_explicit_width_and_preserves_copy() {
    let mut model = TerminalModel::new(24, 4, 20);
    model.process("A\x1b]66;n=1:d=2:w=1:v=1;BC\x07\x1b]66;w=2;中\x1b\\D".as_bytes());
    assert_eq!(model.contents(), "ABC中D");
    assert_eq!(model.selection_text(0, 1, 0, 1), "BC");
    let snapshot = model.snapshot();
    assert_eq!(snapshot.cursor_column, 5);
    let runs = &snapshot.lines[0].runs;
    assert_eq!((runs[1].text.as_str(), runs[1].cells), ("BC", 1));
    assert_eq!(runs[1].style.text_size & 0xff, 0x21);
    assert_eq!((runs[2].text.as_str(), runs[2].cells), ("中", 2));

    model.process(b"\r\x1b[K\x1b]66;;a;;;;;;;;;;;;;;;;b\x07");
    assert_eq!(model.contents(), "a;;;;;;;;;;;;;;;;b");
    model.process(b"\x1b]66;n=1:d=2;bad\rpayload\x07\x1b]66;s=2;unsupported\x07");
    assert_eq!(model.contents(), "a;;;;;;;;;;;;;;;;b");
}

fn tiny_png() -> String {
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&[255, 0, 0, 255], 1, 1, image::ExtendedColorType::Rgba8)
        .unwrap();
    STANDARD.encode(bytes)
}

#[test]
fn osc_extensions_images_follow_grid_edits_and_scroll() {
    let mut model = TerminalModel::new(20, 4, 20);
    let sequence = format!(
        "\x1b]1337;File=inline=1;width=2;height=2:{}\x07",
        tiny_png()
    );
    for b in sequence.bytes() {
        model.process(&[b]);
    }
    let snapshot = model.snapshot();
    assert_eq!(snapshot.lines[0].images[0].cells, 2);
    assert_eq!(snapshot.lines[1].images[0].tile.row, 1);
    assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (1, 2));

    model.process(b"\x1b[1;1H\x1b[X");
    let snapshot = model.snapshot();
    assert_eq!(snapshot.lines[0].images[0].column, 1);
    assert_eq!(snapshot.lines[0].images[0].tile.column, 1);
    assert_eq!(snapshot.lines[1].images[0].cells, 2);

    model.process(b"\x1b[4;1H\r\n");
    assert_eq!(model.snapshot().lines[0].images[0].tile.row, 1);
    assert!(model.scroll(1));
    assert_eq!(model.snapshot().lines[0].images[0].tile.row, 0);
}

#[test]
fn osc_extensions_inline_multipart_isolation_and_download_ignored() {
    let mut model = TerminalModel::new(20, 4, 20);
    let png = tiny_png();
    let (first, last) = png.split_at(17);
    model.process(format!("\x1b]1337;File=name=dGVzdC5wbmc=:{png}\x07").as_bytes());
    assert!(model.snapshot().lines[0].images.is_empty());
    let packet = format!(
        "\x1b]1337;MultipartFile=inline=1;width=1;height=1\x1b\\\x1b]1337;FilePart={first}\x07"
    );
    let end = format!("\x1b]1337;FilePart={last}\x07\x1b]1337;FileEnd\x07");
    model.process(packet.as_bytes());
    model.clear_shell_integration();
    model.process(end.as_bytes());
    assert!(model.snapshot().lines[0].images.is_empty());
    model.process(packet.as_bytes());
    model.process(end.as_bytes());
    assert_eq!(model.snapshot().lines[0].images.len(), 1);
}

#[test]
fn osc_extensions_file_uses_consent_and_delivers_only_complete_file() {
    let mut model = TerminalModel::new(20, 4, 20);
    assert!(
        model
            .process_with_responses(b"\x1b]5113;ac=send;id=test\x1b\\")
            .is_empty()
    );
    let key = model.file_transfer_offer().unwrap();
    let status = model.decide_file_transfer(key, true).unwrap();
    assert_eq!(status, b"\x1b]5113;ac=status;id=test;st=T0s=\x1b\\");
    let metadata = format!(
        "\x1b]5113;ac=file;id=test;fid=first;n={};sz=5\x07",
        STANDARD.encode("/arbitrary/remote/path/test.txt"),
    );
    assert_eq!(
        model.process_with_responses(metadata.as_bytes()),
        [b"\x1b]5113;ac=status;id=test;st=U1RBUlRFRA==;fid=first\x1b\\".as_slice()],
    );
    model.process(b"\x1b]5113;ac=data;id=wrong;fid=first;d=Zm9v\x07");
    model.process(b"\x1b]5113;ac=data;id=test;fid=first;d=aGU=\x07");
    assert!(model.take_file_transfer_save().is_none());
    model.process(b"\x1b]5113;ac=end_data;id=test;fid=first;d=bGxv\x07");
    let file = model.take_file_transfer_save().unwrap();
    assert_eq!(file.key, key);
    assert_eq!(
        (file.file_name.as_str(), file.contents.as_slice()),
        ("test.txt", b"hello".as_slice())
    );
    model.process(b"\x1b]5113;ac=cancel;id=test\x07");
    assert!(!model.file_transfer_is_saving(key));
    assert!(model.complete_file_transfer(key, "OK", 5).is_none());
}

#[test]
fn osc_extensions_file_rejects_preapproval_and_unsupported_direction() {
    let mut model = TerminalModel::new(20, 4, 20);
    assert_eq!(
        model.process_with_responses(b"\x1b]5113;ac=receive;id=x\x07"),
        [b"\x1b]5113;ac=status;id=x;st=RU5PU1lT\x1b\\".as_slice()],
    );
    model.process(b"\x1b]5113;ac=send;id=x\x07");
    let key = model.file_transfer_offer().unwrap();
    let denied = model.process_with_responses(b"\x1b]5113;ac=finish;id=x\x07");
    assert_eq!(
        denied,
        [b"\x1b]5113;ac=status;id=x;st=RVBFUk0=\x1b\\".as_slice()]
    );
    assert!(model.decide_file_transfer(key, true).is_none());
}

#[test]
fn osc_extensions_mime_clipboard_reassembles_and_revokes_pending_writes() {
    let mut model = TerminalModel::new(20, 4, 20);
    assert_eq!(
        model.process_with_responses(b"\x1b]5522;type=write\x07"),
        [mime_clipboard_status("write", "EPERM").into_bytes()],
    );
    model.set_osc52_clipboard_enabled(true);
    let payload = format!(
        "\x1b]5522;type=write\x07\x1b]5522;type=wdata:mime={0};V\x07\x1b]5522;type=wdata:mime={0};GVzdA==\x07\x1b]5522;type=wdata:mime={1};{2}\x07",
        STANDARD.encode("text/plain"),
        STANDARD.encode("text/html"),
        STANDARD.encode("<b>Test</b>")
    );
    model.process(payload.as_bytes());
    assert!(model.take_mime_clipboard_effect().is_none());
    model.process(b"\x1b]5522;type=wdata\x07");
    let Some(MimeClipboardEffect::Write(write)) = model.take_mime_clipboard_effect() else {
        panic!("missing clipboard write");
    };
    assert_eq!(write.plain.as_deref(), Some("Test"));
    assert_eq!(write.html.as_deref(), Some("<b>Test</b>"));

    model.process(payload.as_bytes());
    model.set_osc52_clipboard_enabled(false);
    model.set_osc52_clipboard_enabled(true);
    model.process(b"\x1b]5522;type=wdata\x07");
    assert!(model.take_mime_clipboard_effect().is_none());

    model.process(
        format!(
            "\x1b]5522;type=read;{}\x07",
            STANDARD.encode("text/plain text/html")
        )
        .as_bytes(),
    );
    let Some(MimeClipboardEffect::Read(read)) = model.take_mime_clipboard_effect() else {
        panic!("missing clipboard read");
    };
    assert!(read.plain && read.html && !read.discover);
    let response = read.response(Some("hello".to_owned()), Some("<b>hello</b>".to_owned()));
    assert!(response.starts_with(&mime_clipboard_status("read", "OK").into_bytes()));
    assert!(response.ends_with(&mime_clipboard_status("read", "DONE").into_bytes()));
}
