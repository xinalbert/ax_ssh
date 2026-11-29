use super::*;
use alacritty_terminal::term::TermMode;

#[test]
fn private_modes_restore_in_order_across_every_input_split() {
    let input = b"\x1b[?1;25h\x1b[?7l\x1b[?1;7s\x1b[?1l\x1b[?7h\x1b[?25l\
                  \x1b[?1;7r\x1b[?1$p\x1b[?7$p\x1b[?25$p";
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(80, 4, 10);
        let mut replies = terminal.process_with_responses(&input[..split]);
        replies.extend(terminal.process_with_responses(&input[split..]));
        assert_eq!(
            replies,
            [b"\x1b[?1;1$y", b"\x1b[?7;2$y", b"\x1b[?25;2$y".as_slice()]
        );
    }
}

#[test]
fn private_mode_slots_are_independent_and_overwritten_selectively() {
    let mut terminal = TerminalModel::new(80, 4, 10);
    let replies = terminal.process_with_responses(
        b"\x1b[?1;2004h\x1b[?1;2004s\x1b[?1;2004l\x1b[?1s\
          \x1b[?1h\x1b[?2004;1r\x1b[?1$p\x1b[?2004$p\
          \x1b[?2004l\x1b[?2004r\x1b[?2004$p",
    );
    assert_eq!(
        replies,
        [
            b"\x1b[?1;2$y".as_slice(),
            b"\x1b[?2004;1$y",
            b"\x1b[?2004;1$y"
        ]
    );
}

#[test]
fn private_modes_discard_malformed_sequences_and_ignore_never_saved_modes() {
    let mut terminal = TerminalModel::new(80, 4, 10);
    terminal.process(b"\x1b[?1h\x1b[?1s\x1b[?1l");
    for input in [
        b"\x1b[?1;7:2s".as_slice(),
        b"\x1b[?1\x1as",
        b"\x1b[?1\x18s",
        b"\x1b[?s",
        b"\x1b[?0;55555;2026s",
    ] {
        terminal.process(input);
    }
    let over_limit = format!("\x1b[?1;{}s", vec!["7"; 32].join(";"));
    terminal.process(over_limit.as_bytes());
    let replies = terminal.process_with_responses(
        b"\x1b[?1;7:2r\x1b[?1$p\x1b[?7l\x1b[?7;2026;55555;1r\x1b[?1$p\x1b[?7$p",
    );
    assert_eq!(replies, [b"\x1b[?1;2$y", b"\x1b[?1;1$y", b"\x1b[?7;2$y"]);
}

#[test]
fn private_mode_slots_survive_decstr_and_are_cleared_by_ris() {
    let mut terminal = TerminalModel::new(80, 4, 10);
    let replies = terminal.process_with_responses(
        b"\x1b[?1h\x1b[?1s\x1b[!p\x1b[?1$p\x1b[?1r\x1b[?1$p\x1bc\x1b[?1r\x1b[?1$p",
    );
    assert_eq!(replies, [b"\x1b[?1;2$y", b"\x1b[?1;1$y", b"\x1b[?1;2$y"]);
    let mut other = TerminalModel::new(80, 4, 10);
    assert_eq!(
        other.process_with_responses(b"\x1b[?1r\x1b[?1$p"),
        [b"\x1b[?1;2$y"]
    );
}

#[test]
fn private_alternate_aliases_restore_buffer_without_clearing_or_replacing_cursor_slot() {
    let mut terminal = TerminalModel::new(80, 4, 10);
    terminal.process(b"main\x1b7\x1b[?1049s\x1b[?47halt\x1b[?1047r");
    assert!(!terminal.term.mode().contains(TermMode::ALT_SCREEN));
    assert_eq!(terminal.contents(), "main");
    terminal.process(b"\x1b[3;5H\x1b8!");
    assert_eq!(terminal.contents(), "main!");
    terminal.process(b"\x1b[?1049h\x1b[Halt2\x1b[?47s\x1b[?47l\x1b[?1049r");
    assert!(terminal.term.mode().contains(TermMode::ALT_SCREEN));
    assert_eq!(terminal.contents(), "alt2");
}

#[test]
fn private_modes_restore_mouse_groups_through_aliases() {
    let mut terminal = TerminalModel::new(80, 4, 10);
    let responses = terminal.process_with_responses(
        b"\x1b[?1002;1006;1016h\x1b[?1000;1005s\x1b[?1003;1015h\
          \x1b[?1003;1015r\x1b[?1000$p\x1b[?1002$p\x1b[?1003$p\
          \x1b[?1005$p\x1b[?1006$p\x1b[?1015$p\x1b[?1016$p",
    );
    assert_eq!(
        responses,
        [
            b"\x1b[?1000;2$y",
            b"\x1b[?1002;1$y",
            b"\x1b[?1003;2$y",
            b"\x1b[?1005;2$y",
            b"\x1b[?1006;1$y",
            b"\x1b[?1015;2$y",
            b"\x1b[?1016;1$y",
        ]
    );
    terminal.process(b"\x1b[?1002;1006;1016l\x1b[?1002;1006s\x1b[?1000;1015h");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?1000;1016r\x1b[?1000$p\x1b[?1015$p"),
        [b"\x1b[?1000;2$y", b"\x1b[?1015;2$y"]
    );
}

#[test]
fn private_mode_1048_reuses_only_the_active_cursor_slot() {
    let mut terminal = TerminalModel::new(80, 5, 10);
    terminal.process(
        b"\x1b[2;3H\x1b[?1048s\x1b[?47h\x1b[4;5H\x1b[?1048s\
                       \x1b[H\x1b[?1048r",
    );
    let alt = terminal.snapshot();
    assert_eq!((alt.cursor_row, alt.cursor_column), (3, 4));
    terminal.process(b"\x1b[?47l\x1b[H\x1b[?1048r");
    let main = terminal.snapshot();
    assert_eq!((main.cursor_row, main.cursor_column), (1, 2));
}

#[test]
fn private_restore_reapplies_fixed_page_and_origin_side_effects() {
    let mut terminal = TerminalModel::new(40, 5, 10);
    terminal.process(b"\x1b[?3h\x1b[?3;6s\x1b[?3l\x1b[?6h\x1b[3;4Habc");
    let replies = terminal.process_with_responses(b"\x1b[?3;6r\x1b[18t\x1b[6n");
    assert_eq!(replies, [b"\x1b[8;5;132t".as_slice(), b"\x1b[1;1R"]);
    assert_eq!(terminal.contents(), "");
    terminal.process(b"\x1b[2;4r\x1b[?6h\x1b[2;3H\x1b[?6r");
    let snapshot = terminal.snapshot();
    assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (0, 0));
}

#[test]
fn private_mode_restoration_observes_parameter_order_for_deccolm_and_declrmm() {
    let mut terminal = TerminalModel::new(40, 5, 10);
    terminal.process(b"\x1b[?3h\x1b[?69h\x1b[?3;69s");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?69;3r\x1b[?69$p\x1b[?3;69r\x1b[?69$p"),
        [b"\x1b[?69;2$y", b"\x1b[?69;1$y"],
    );
}

#[test]
fn private_modes_save_cursor_blink_and_pending_pixel_encoding() {
    let mut terminal = TerminalModel::new(80, 5, 10);
    terminal.process(b"\x1b[2 q\x1b[?1016h\x1b[?12;1016s\x1b[?12h\x1b[?1015h\x1b[?12;1006r");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?12$p\x1b[?1006$p\x1b[?1015$p\x1b[?1016$p"),
        [
            b"\x1b[?12;2$y".as_slice(),
            b"\x1b[?1006;2$y",
            b"\x1b[?1015;2$y",
            b"\x1b[?1016;1$y"
        ],
    );
    terminal.process(b"\x1b[?1006h");
    assert!(matches!(
        terminal
            .extended_mouse_modes
            .coordinate_encoding(*terminal.term.mode()),
        MouseCoordinateEncoding::SgrPixels
    ));
}
