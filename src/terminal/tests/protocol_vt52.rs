use super::*;

#[test]
fn vt52_switches_addressing_and_identity_at_every_split() {
    let bytes = b"\x1b[?2l\x1bY!#A\x1bZ\x1b<\x1b[6n";
    for split in 0..=bytes.len() {
        let mut term = TerminalModel::new(12, 5, 10);
        let mut replies = term.process_with_responses(&bytes[..split]);
        replies.extend(term.process_with_responses(&bytes[split..]));
        assert_eq!(replies, [b"\x1b/Z".as_slice(), b"\x1b[2;5R"]);
        assert_eq!(term.contents(), "\n   A");
    }
}

#[test]
fn vt52_relatives_erase_and_graphics_use_the_screen() {
    let mut term = TerminalModel::new(12, 5, 10);
    term.process(b"ABCDE\r\nsecond\r\nthird\x1b[?2l\x1bH\x1bC\x1bC\x1bK\x1bB\x1bD\x1bJ");
    assert_eq!(term.contents(), "AB\ns");
    term.process(b"\x1bH\x1bI\x1bFq\x1bGq\x1bB\x1bA\x1bDY");
    assert_eq!(term.contents(), "─Y\nAB\ns");
}

#[test]
fn vt52_ignores_out_of_range_axes_and_recovers_from_cancelled_addresses() {
    let mut term = TerminalModel::new(12, 5, 10);
    term.process(b"\x1b[3;4H\x1b[?2l\x1bY~!A\x1bY!~B\x1bY$\x18C\x1bY$\x1bHD");
    assert_eq!(term.contents(), "D\n  BC\n A");
    assert_eq!(
        term.process_with_responses(b"\x1b[6n\x1b]0;x\x07\x1bZ"),
        [b"\x1b/Z"]
    );
    assert_eq!(term.take_title_update(), None);
}

#[test]
fn vt52_temporarily_replaces_ansi_modes_and_key_protocol() {
    let mut term = TerminalModel::new(12, 5, 10);
    let mods = TerminalModifiers::default();
    term.process(b"\x1b[?1;1000;1004;2004h\x1b[20h\x1b[31m\x1b)0\x0e\x1b[?2lq");
    assert_eq!(
        term.encode_input_key(&TerminalKey::Up, mods),
        Some(b"\x1bA".to_vec())
    );
    assert_eq!(
        term.encode_input_key(&TerminalKey::Function(4), mods),
        Some(b"\x1bS".to_vec())
    );
    assert_eq!(
        term.encode_input_key(&TerminalKey::Return, mods),
        Some(b"\r".to_vec())
    );
    assert_eq!(term.encode_paste("text"), Some(b"text".to_vec()));
    assert!(term.encode_focus_event(true).is_none());
    assert!(!term.mouse_wheel_reporting_active());
    term.process(b"\x1b<q");
    assert_eq!(term.contents(), "q─");
    assert_eq!(
        term.encode_input_key(&TerminalKey::Up, mods),
        Some(b"\x1bOA".to_vec())
    );
    assert_eq!(
        term.encode_input_key(&TerminalKey::Return, mods),
        Some(b"\r\n".to_vec())
    );
    assert!(term.encode_focus_event(true).is_some());
    assert!(term.mouse_wheel_reporting_active());
    assert_eq!(
        term.snapshot().lines[0].runs[1].style.foreground,
        TerminalColor::Indexed(1)
    );
}

#[test]
fn vt52_switches_during_sync_replay_and_can_hard_reset() {
    let end = b"\x1b[?2026l";
    for split in 0..=end.len() {
        let mut term = TerminalModel::new(12, 5, 10);
        assert!(
            term.process_with_responses(b"\x1b[?2026h\x1b[?2l\x1bY!#X\x1bZ")
                .is_empty()
        );
        let mut replies = term.process_with_responses(&end[..split]);
        replies.extend(term.process_with_responses(&end[split..]));
        assert_eq!(replies, [b"\x1b/Z"]);
        assert_eq!(term.contents(), "\n   X");
        assert_eq!(
            term.process_with_responses(b"\x1bc\x1b[?2$p\x1b[6n"),
            [b"\x1b[?2;1$y".as_slice(), b"\x1b[1;1R"]
        );
        assert_eq!(term.contents(), "");
    }
}

#[test]
fn vt52_resize_keeps_screen_and_resets_saved_margins() {
    let mut term = TerminalModel::new(12, 5, 10);
    term.process(b"\x1b[?69h\x1b[3;10s\x1b[2;4r\x1b[?6h\x1b[?2l\x1bHtext");
    term.resize(9, 4);
    assert_eq!(
        term.process_with_responses(b"\x1b<\x1b[H\x1b[?69$p\x1b[6n"),
        [b"\x1b[?69;1$y".as_slice(), b"\x1b[1;1R"]
    );
    assert_eq!(term.contents(), "text");
}

#[test]
fn vt52_rejects_malformed_entry_and_ignores_high_bytes_only_in_legacy_mode() {
    let mut term = TerminalModel::new(12, 5, 10);
    let mut bytes = b"\x1b[?2:1l".to_vec();
    bytes.extend("中".as_bytes());
    bytes.extend(b"\x1b[?2l\x9b\xc2\xa1Z\x1b<");
    bytes.extend("文".as_bytes());
    term.process(&bytes);
    assert_eq!(term.contents(), "中Z文");
}
