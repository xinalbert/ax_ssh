//! Bytes and visible cell projections for Kitty Graphics, tmux, and Sixel.

use super::*;

const RED_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";

fn kitty(fields: &str, data: &str) -> Vec<u8> {
    format!("\x1b_G{fields};{data}\x1b\\").into_bytes()
}

fn tmux(bytes: &[u8]) -> Vec<u8> {
    let mut result = b"\x1bPtmux;".to_vec();
    for byte in bytes.iter().copied() {
        if byte == 0x1b {
            result.push(byte);
        }
        result.push(byte);
    }
    result.extend_from_slice(b"\x1b\\");
    result
}

#[test]
fn disabled_kitty_ignores_direct_and_tmux_packets_after_reset() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.disable_kitty_graphics();
    terminal.process(b"\x1bc");
    let query = kitty("i=31,s=1,v=1,a=q,t=d,f=24", "AAAA");
    for packet in [query.clone(), tmux(&query)] {
        assert!(terminal.process_with_responses(&packet).is_empty());
    }
    terminal.process(&kitty("a=T,f=100,i=10", RED_PNG));
    terminal.process(b"ok");
    assert!(terminal.snapshot().lines[0].images.is_empty());
    assert_eq!(terminal.contents(), "ok");
}

#[test]
fn query_is_fragment_safe_and_does_not_allocate_a_placement_or_move_the_cursor() {
    let command = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";
    for split in 0..=command.len() {
        let mut terminal = TerminalModel::new(20, 4, 10);
        terminal.process(b"abc");
        let mut replies = terminal.process_with_responses(&command[..split]);
        replies.extend(terminal.process_with_responses(&command[split..]));
        assert_eq!(replies, [b"\x1b_Gi=31;OK\x1b\\".to_vec()]);
        let snapshot = terminal.snapshot();
        assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (0, 3));
        assert!(snapshot.lines[0].images.is_empty());
        assert_eq!(terminal.contents(), "abc");
    }
}

#[test]
fn chunked_png_preserves_text_and_cursor_and_can_move_without_reupload() {
    let mut terminal = TerminalModel::new(20, 5, 10);
    terminal.process(b"existing text\x1b[1;3H");
    let midpoint = 32;
    terminal.process(&kitty(
        "a=T,t=d,f=100,c=2,r=2,i=10,m=1,C=1,q=2",
        &RED_PNG[..midpoint],
    ));
    assert!(terminal.snapshot().lines[0].images.is_empty());
    terminal.process(&kitty("m=0,q=2", &RED_PNG[midpoint..]));
    let snapshot = terminal.snapshot();
    assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (0, 2));
    assert_eq!(terminal.contents(), "existing text");
    assert_eq!(snapshot.lines[0].images[0].column, 2);
    assert_eq!(snapshot.lines[0].images[0].cells, 2);
    assert!(snapshot.lines[0].images[0].above_text);
    assert_eq!(snapshot.lines[1].images[0].tile.row, 1);
    let image = Arc::clone(&snapshot.lines[0].images[0].tile.image);
    assert_eq!(&image.rgba[..4], [255, 0, 0, 255]);

    terminal.process(&kitty("a=d,d=i,i=10,q=2", ""));
    assert!(terminal.snapshot().lines[0].images.is_empty());
    terminal.process(b"\x1b[3;5H");
    terminal.process(&kitty("a=p,i=10,c=2,r=2,C=1,q=2", ""));
    let snapshot = terminal.snapshot();
    assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (2, 4));
    assert_eq!(snapshot.lines[2].images[0].column, 4);
    terminal.process(&kitty("a=d,d=I,i=10,q=2", ""));
    assert!(terminal.snapshot().lines[2].images.is_empty());
    assert_eq!(
        terminal.process_with_responses(&kitty("a=p,i=10", "")),
        [b"\x1b_Gi=10;ENOENT:image not found\x1b\\".to_vec()]
    );
}

#[test]
fn tmux_passthrough_places_by_placeholder_and_inherits_columns() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    let mut packets = kitty(
        "a=T,t=d,f=100,c=3,r=2,i=8388866,U=1,C=1,m=1,q=2",
        &RED_PNG[..32],
    );
    packets.extend(kitty("m=0,q=2", &RED_PNG[32..]));
    for byte in tmux(&packets) {
        terminal.process(&[byte]);
    }
    assert!(terminal.snapshot().lines[0].images.is_empty());
    terminal.process(
        "\x1b[2;4H\x1b[38;2;128;1;2m\u{10eeee}\u{305}\u{10eeee}\u{10eeee}\x1b[39m".as_bytes(),
    );
    terminal.process("\x1b[3;4H\x1b[38;2;128;1;2m\u{10eeee}\u{30d}\u{10eeee}\x1b[39m".as_bytes());
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.lines[1].images[0].column, 3);
    assert_eq!(snapshot.lines[1].images[0].cells, 3);
    assert_eq!(snapshot.lines[2].images[0].tile.row, 1);
    assert!(!terminal.contents().contains('\u{10eeee}'));
    terminal.process(&tmux(&kitty("a=d,d=I,i=8388866,q=2", "")));
    assert!(terminal.snapshot().lines[1].images.is_empty());
    assert!(!terminal.contents().contains('\u{10eeee}'));
}

#[test]
fn tmux_passthrough_drops_non_graphics_commands_and_preserves_following_text() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    let mut packet = kitty("i=31,s=1,v=1,a=q,t=d,f=24", "AAAA");
    packet.extend_from_slice(b"\x1b]2;unsupported passthrough\x07");
    assert!(terminal.process_with_responses(&tmux(&packet)).is_empty());
    assert_eq!(terminal.take_title_update(), None);
    terminal.process(b"after");
    assert_eq!(terminal.contents(), "after");
}

#[test]
fn virtual_placement_ids_and_high_image_id_byte_come_from_placeholder() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(&kitty("a=t,f=24,s=1,v=1,i=16777258,q=2", "AAAA"));
    terminal.process(&kitty("a=p,i=16777258,p=1,U=1,c=1,r=1,q=2", ""));
    terminal.process(&kitty("a=p,i=16777258,p=2,U=1,c=2,r=1,q=2", ""));
    terminal.process("\x1b[38;5;42;58;5;2m\u{10eeee}\u{305}\u{305}\u{30d}\u{10eeee}".as_bytes());
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.lines[0].images[0].cells, 2);
    terminal.process(&kitty("a=d,d=i,i=16777258,p=2,q=2", ""));
    assert!(terminal.snapshot().lines[0].images.is_empty());
}

#[test]
fn cancelled_oversized_and_local_media_commands_cannot_place_graphics() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"\x1b_Ga=T,i=9,s=1,v=1,f=24;AAAA\x18after");
    assert!(terminal.snapshot().lines[0].images.is_empty());
    assert_eq!(terminal.contents(), "after");
    let result =
        terminal.process_with_responses(&kitty("a=T,i=9,t=f,f=100", "L3RtcC9pbWFnZS5wbmc="));
    assert_eq!(
        result,
        [b"\x1b_Gi=9;EINVAL:unsupported transmission medium\x1b\\".to_vec()]
    );

    terminal.process(b"\x1b_Ga=T,f=100,c=1,r=1,C=1,i=10;");
    let oversized = vec![b'A'; 2 * 1024 * 1024 + 1];
    terminal.process(&oversized);
    terminal.process(b"\x1b\\z");
    assert_eq!(terminal.contents(), "afterz");
    assert!(terminal.snapshot().lines[0].images.is_empty());
}

#[test]
fn alternate_screen_reset_and_stream_replacement_discard_graphics_state() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(&kitty("a=T,i=1,c=1,r=1,C=1,f=24,s=1,v=1,q=2", "AAAA"));
    terminal.process(b"\x1b[?1049h");
    assert!(terminal.snapshot().lines[0].images.is_empty());
    terminal.process(&kitty("a=T,i=2,c=1,r=1,C=1,f=24,s=1,v=1,q=2", "AAAA"));
    assert_eq!(terminal.snapshot().lines[0].images.len(), 1);
    terminal.process(b"\x1b[?1049l");
    assert_eq!(terminal.snapshot().lines[0].images.len(), 1);
    terminal.process(b"\x1b[?1049h");
    assert!(terminal.snapshot().lines[0].images.is_empty());
    terminal.process(b"\x1b[?1049l");
    terminal.clear_shell_integration();
    assert!(terminal.snapshot().lines[0].images.is_empty());
    terminal.process(b"\x1bc");
    assert!(terminal.snapshot().lines[0].images.is_empty());
}

#[test]
fn erased_grid_references_release_anonymous_placements_for_later_frames() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    let packet = kitty("a=T,c=1,r=1,C=1,f=24,s=1,v=1,q=2", "AAAA");
    for _ in 0..80 {
        terminal.process(b"\x1b[2J");
        terminal.process(&packet);
        assert_eq!(terminal.snapshot().lines[0].images.len(), 1);
    }
    terminal.process(b"\x1b[2J");
    assert!(terminal.snapshot().lines[0].images.is_empty());
}

#[test]
fn sixel_decodes_transparency_color_planes_and_sixel_bands() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    let bytes = b"\x1b[2;3H\x1bP9;1;0q\"1;1;3;8#1;2;100;0;0#2;2;0;100;0#1!3@$#2?A-$#2@\x1b\\";
    for byte in bytes {
        terminal.process(&[*byte]);
    }
    let snapshot = terminal.snapshot();
    let tile = &snapshot.lines[1].images[0];
    assert_eq!(tile.column, 2);
    let image = &tile.tile.image;
    let bytes = &image.rgba;
    let stride = image.width as usize * 4;
    assert_eq!(&bytes[..12], [255, 0, 0, 255].repeat(3));
    assert_eq!(&bytes[stride..stride + 8], &[0, 0, 0, 0, 0, 255, 0, 255]);
    assert_eq!(&bytes[6 * stride..6 * stride + 4], &[0, 255, 0, 255]);
}

#[test]
fn sixel_fixed_origin_cursor_and_malformed_repeat() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"\x1b[?80h\x1b[3;8H\x1bP9;1;0q\"1;1;1;1@\x1b\\");
    let snap = terminal.snapshot();
    assert_eq!((snap.cursor_row, snap.cursor_column), (2, 7));
    assert_eq!(snap.lines[0].images[0].column, 0);
    terminal.process(b"\x1b[?80l\x1bPq!99999~\x1b\\a");
    let snap = terminal.snapshot();
    assert!(snap.lines[2].images.is_empty());
    assert_eq!((snap.cursor_row, snap.cursor_column), (2, 8));
}

#[test]
fn sixel_scrolls_at_the_bottom_and_erase_removes_covered_tiles() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"\x1b[4;3H\x1bP9;1;0q\"1;1;1;17@\x1b\\");
    let snapshot = terminal.snapshot();
    assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (3, 2));
    assert_eq!(snapshot.lines[2].images[0].tile.row, 0);
    assert_eq!(snapshot.lines[3].images[0].tile.row, 1);
    terminal.process(b"\x1b[X");
    let updated = terminal.snapshot();
    assert_eq!(updated.lines[2].images[0].tile.row, 0);
    assert!(updated.lines[3].images.is_empty());
}

#[test]
fn graphics_updates_the_grid_during_a_synchronized_presentation_hold() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"\x1b[?2026h");
    terminal.process(&kitty("a=T,i=1,c=1,r=1,C=1,f=24,s=1,v=1,q=2", "AAAA"));
    assert!(terminal.synchronized_output_remaining().is_some());
    assert_eq!(terminal.snapshot().lines[0].images.len(), 1);
    terminal.process(b"\x1b[?2026l");
    assert!(terminal.synchronized_output_remaining().is_none());
    assert_eq!(terminal.snapshot().lines[0].images.len(), 1);
}
