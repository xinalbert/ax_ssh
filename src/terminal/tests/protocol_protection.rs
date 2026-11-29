//! Character protection and DEC selective-erase byte regressions.

use super::*;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;

fn row(terminal: &TerminalModel, line: usize) -> String {
    (0..terminal.term.columns())
        .map(|column| terminal.term.grid()[Line(line as i32)][Column(column)].c)
        .collect()
}

fn protected(terminal: &TerminalModel, line: usize, column: usize) -> bool {
    terminal.term.grid()[Line(line as i32)][Column(column)]
        .flags
        .contains(Flags::PROTECTED)
}

#[test]
fn decsca_and_decsel_survive_every_byte_split_and_keep_sgr_independent() {
    let input = b"\x1b[1\"qLOCK\x1b[31mR\x1b[0mS\x1b[2\"qxy\x1b[?2K";
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(12, 3, 10);
        terminal.process(&input[..split]);
        terminal.process(&input[split..]);

        assert_eq!(row(&terminal, 0), "LOCKRS      ", "split {split}");
        assert!(protected(&terminal, 0, 0), "split {split}");
        assert!(protected(&terminal, 0, 5), "split {split}");
        assert!(!protected(&terminal, 0, 7), "split {split}");
    }
}

#[test]
fn decsel_modes_use_cursor_inclusive_ranges_and_preserve_protected_text() {
    let cases = [
        (b"\x1b[1;7H\x1b[?0K".as_slice(), "LOCKab      "),
        (b"\x1b[1;7H\x1b[?1K".as_slice(), "LOCK   defgh"),
        (b"\x1b[?2K".as_slice(), "LOCK        "),
    ];

    for (erase, expected) in cases {
        let mut terminal = TerminalModel::new(12, 3, 10);
        terminal.process(b"\x1b[1\"qLOCK\x1b[2\"qabcdefgh");
        terminal.process(erase);
        assert_eq!(row(&terminal, 0), expected, "{erase:?}");
        assert!(protected(&terminal, 0, 0));
        assert!(!protected(&terminal, 0, 4));
    }
}

#[test]
fn decsed_modes_cover_the_display_outside_scroll_margins() {
    let cases = [
        (
            0,
            b"\x1b[2;3H\x1b[?0J".as_slice(),
            ["TOPLOCK", "MI    LOCK", "      LOCK"],
        ),
        (
            1,
            b"\x1b[2;3H\x1b[?1J".as_slice(),
            ["TOPLOCK", "   DLELOCK", "BOTTOMLOCK"],
        ),
        (
            2,
            b"\x1b[?2J".as_slice(),
            ["TOPLOCK", "      LOCK", "      LOCK"],
        ),
    ];

    for (mode, command, expected) in cases {
        let mut terminal = TerminalModel::new(12, 3, 10);
        terminal.process(
            b"\x1b[1\"qTOPLOCK\x1b[2;1H\x1b[2\"qMIDDLE\x1b[1\"qLOCK\x1b[3;1H\x1b[2\"qBOTTOM\x1b[1\"qLOCK\x1b[2;3r",
        );
        terminal.process(command);
        for (line, expected_text) in expected.into_iter().enumerate() {
            assert_eq!(
                row(&terminal, line).trim_end(),
                expected_text,
                "mode {mode}, line {line}"
            );
        }
        assert!(protected(&terminal, 0, 0));
        assert!(protected(&terminal, 1, 6));
        assert!(protected(&terminal, 2, 6));
    }
}

#[test]
fn ordinary_ed_and_el_still_erase_protected_characters() {
    let mut terminal = TerminalModel::new(10, 2, 10);
    terminal.process(b"\x1b[1\"qLOCK\x1b[2\"qEDIT\x1b[2K");
    assert_eq!(row(&terminal, 0), "          ");

    terminal.process(b"\x1b[1\"qPAGE\x1b[2;1H\x1b[2J");
    assert_eq!(row(&terminal, 0), "          ");
    assert_eq!(row(&terminal, 1), "          ");
}

#[test]
fn decsc_restores_protection_while_decstr_and_ris_reset_the_write_attribute() {
    let mut terminal = TerminalModel::new(12, 3, 10);
    terminal.process(b"\x1b[1\"q\x1b7\x1b[2\"q\x1b8S\x1b[2\"qU\x1b[?2K");
    assert_eq!(row(&terminal, 0), "S           ");
    assert!(protected(&terminal, 0, 0));

    terminal.process(b"\x1b[1;2H\x1b[1\"qP\x1b[!pU\x1b[?2K");
    assert_eq!(row(&terminal, 0), "SP          ");
    assert!(protected(&terminal, 0, 1));

    terminal.process(b"\x1bc\x1b[1\"qR\x1bcS\x1b[?2K");
    assert_eq!(row(&terminal, 0), "            ");
    assert!(!protected(&terminal, 0, 0));
}

#[test]
fn selective_erase_keeps_a_protected_wide_glyph_and_removes_an_unprotected_pair_atomically() {
    let mut terminal = TerminalModel::new(10, 2, 10);
    terminal.process("\x1b[1\"q中\x1b[2\"qX\x1b[?2K".as_bytes());
    assert_eq!(row(&terminal, 0), "中         ");
    assert!(protected(&terminal, 0, 0));
    assert!(protected(&terminal, 0, 1));

    terminal.process("\x1b[2;1H\x1b[2\"q中X\x1b[2;2H\x1b[?0K".as_bytes());
    assert_eq!(row(&terminal, 1), "          ");
    assert!(
        !terminal.term.grid()[Line(1)][Column(0)]
            .flags
            .intersects(Flags::WIDE_CHAR | Flags::WIDE_CHAR_SPACER)
    );
    assert!(
        !terminal.term.grid()[Line(1)][Column(1)]
            .flags
            .intersects(Flags::WIDE_CHAR | Flags::WIDE_CHAR_SPACER)
    );
}

#[test]
fn invalid_and_extra_decsca_parameters_do_not_change_the_current_attribute() {
    let mut terminal = TerminalModel::new(12, 2, 10);
    terminal.process(b"\x1b[1\"qA\x1b[3\"qB\x1b[2;1\"qC\x1b[2\"qD\x1b[?2K");
    assert_eq!(row(&terminal, 0), "ABC         ");
    assert!(protected(&terminal, 0, 0));
    assert!(protected(&terminal, 0, 1));
    assert!(protected(&terminal, 0, 2));
    assert!(!protected(&terminal, 0, 3));

    terminal.process(b"\x1b[?3J\x1b[?3K");
    assert_eq!(row(&terminal, 0), "ABC         ");
}

#[test]
fn protection_survives_insert_delete_and_reflow_including_protected_spaces() {
    let mut terminal = TerminalModel::new(12, 3, 10);
    terminal.process(b"\x1b[1\"qA  \x1b[2\"qB\x1b[1;1H\x1b[2@\x1b[P");
    assert_eq!(row(&terminal, 0).trim_end(), " A  B");
    assert!(protected(&terminal, 0, 1));
    assert!(protected(&terminal, 0, 2));
    assert!(protected(&terminal, 0, 3));
    terminal.resize(10, 3);
    terminal.resize(12, 3);
    assert!(protected(&terminal, 0, 2));
    assert!(protected(&terminal, 0, 3));
    terminal.process(b"\x1b[?2K");
    assert_eq!(row(&terminal, 0).trim_end(), " A");
    assert!(protected(&terminal, 0, 2));
    assert!(protected(&terminal, 0, 3));
}

#[test]
fn double_sized_rows_and_margins_keep_selective_erase_in_physical_bounds() {
    let mut terminal = TerminalModel::new(12, 3, 10);
    terminal.process(b"\x1b#6\x1b[1\"qA\x1b[2\"qBCDEF\x1b[44m\x1b[?2J");
    assert_eq!(row(&terminal, 0).trim_end(), "A");
    assert_eq!(
        terminal.snapshot().lines[0].size,
        TerminalLineSize::DoubleWidth
    );
    assert_eq!(
        terminal.term.grid()[Line(0)][Column(1)].bg,
        alacritty_terminal::vte::ansi::Color::Named(
            alacritty_terminal::vte::ansi::NamedColor::Blue
        )
    );
    terminal
        .process(b"\x1b#5\x1b[?69h\x1b[4;9s\x1b[1;1H\x1b[1\"qP\x1b[2\"qabcdefghij\x1b[1;2H\x1b[?K");
    assert_eq!(row(&terminal, 0).trim_end(), "P");
    assert!(protected(&terminal, 0, 0));
}

#[test]
fn cancelled_and_malformed_protection_and_selective_erase_remain_inert() {
    for bad in [
        b"\x1b[2:0\"q".as_slice(),
        b"\x1b[2;1\"q",
        b"\x1b[65535\"q",
        b"\x1b[2\x18",
        b"\x1b[2\x1a",
    ] {
        let mut terminal = TerminalModel::new(12, 3, 10);
        terminal.process(b"\x1b[1\"qA");
        terminal.process(bad);
        terminal.process(b"B\x1b[?2K");
        assert_eq!(row(&terminal, 0).trim_end(), "AB", "{bad:?}");
    }
    for bad in [
        b"\x1b[?2:0J".as_slice(),
        b"\x1b[?2;1K",
        b"\x1b[?3J",
        b"\x1b[?65535K",
        b"\x1b[?2\x18",
        b"\x1b[?2\x1a",
    ] {
        let mut terminal = TerminalModel::new(12, 3, 10);
        terminal.process(b"AB");
        terminal.process(bad);
        terminal.process(b"C");
        assert_eq!(row(&terminal, 0).trim_end(), "ABC", "{bad:?}");
    }
}

#[test]
fn selective_erase_preserves_protected_style_links_and_reuses_unchanged_rows() {
    let mut terminal = TerminalModel::new(12, 3, 10);
    terminal.process(b"\x1b[1\"q\x1b[31;1m\x1b]8;;https://example.test/protected\x07P\x1b]8;;\x07\x1b[2\"qU\x1b[2;1H\x1b[1\"qSTABLE\x1b[1;1H");
    let before = terminal.snapshot();
    terminal.process(b"\x1b[?2J");
    let after = terminal.snapshot();
    assert_eq!(row(&terminal, 0).trim_end(), "P");
    assert_eq!(terminal.selection_text(0, 0, 0, 11), "P");
    assert_eq!(before.lines[0].runs[0], after.lines[0].runs[0]);
    assert!(std::sync::Arc::ptr_eq(&before.lines[1], &after.lines[1]));
    assert_eq!(terminal.term.history_size(), 0);
}

#[test]
fn selective_erase_includes_pending_wrap_cell_and_keeps_protected_trailing_spaces() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"\x1b[1\"qABCDEFGHI\x1b[2\"qZ\x1b[?K!");
    assert_eq!(row(&terminal, 0), "ABCDEFGHI!");
    assert_eq!(terminal.snapshot().cursor_row, 0);

    let mut spaces = TerminalModel::new(12, 3, 10);
    spaces.process(b"A\x1b[1\"q          \x1b[2\"q");
    let mut visible = TerminalModel::new(12, 3, 10);
    visible.process(b"Axxxxxxxxxx");
    spaces.resize(10, 3);
    visible.resize(10, 3);
    spaces.resize(12, 3);
    visible.resize(12, 3);
    assert_eq!(
        spaces.term.grid().cursor.point,
        visible.term.grid().cursor.point
    );
    let mut kept = 0;
    for line in -(spaces.term.history_size() as i32)..spaces.term.screen_lines() as i32 {
        for column in 0..spaces.term.columns() {
            let blank = &spaces.term.grid()[Line(line)][Column(column)];
            let text = &visible.term.grid()[Line(line)][Column(column)];
            let is_protected = blank.flags.contains(Flags::PROTECTED);
            assert_eq!(is_protected, text.c == 'x', "line {line}, column {column}");
            if is_protected {
                kept += 1;
            } else {
                assert_eq!(blank.c, text.c);
            }
        }
    }
    assert_eq!(kept, 10);
}

#[test]
fn protected_cells_follow_scrollback_and_alternate_buffer_ownership() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"\x1b[1\"qFIRST\r\nSECOND\r\nTHIRD\r\nFOURTH");
    assert_eq!(terminal.term.history_size(), 1);
    assert!(
        terminal.term.grid()[Line(-1)][Column(0)]
            .flags
            .contains(Flags::PROTECTED)
    );

    let mut alternate = TerminalModel::new(10, 2, 10);
    alternate.process(b"\x1b[1\"qMAIN\x1b[?47h\x1b[1;1H\x1b[1\"qALT\x1b[?2K");
    assert!(row(&alternate, 0).starts_with("ALT"));
    alternate.process(b"\x1b[?47l\x1b[1;1H\x1b[?2K");
    assert!(row(&alternate, 0).starts_with("MAIN"));
}
