//! Left/right margins through the actual byte parser and snapshot boundary.

use super::*;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, NamedColor};

fn rows(terminal: &TerminalModel) -> Vec<String> {
    (0..terminal.term.screen_lines())
        .map(|line| {
            (0..terminal.term.columns())
                .map(|column| terminal.term.grid()[Line(line as i32)][Column(column)].c)
                .collect()
        })
        .collect()
}

fn numbered_page() -> TerminalModel {
    let mut terminal = TerminalModel::new(10, 5, 20);
    terminal.process(b"\x1b[1;1H0011111188\x1b[2;1H0022222288\x1b[3;1H0033333388\x1b[4;1H0044444488\x1b[5;1H0055555588\x1b[?69h\x1b[3;8s\x1b[2;4r");
    terminal
}

#[test]
fn margins_and_origin_queries_survive_every_input_split() {
    let input = b"\x1b[?69$p\x1b[?69h\x1b[3;8s\x1b[2;4r\x1b[?6h\x1b[2;2HA\x1b[?69$p\x1b[6n";
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(10, 5, 20);
        let mut replies = terminal.process_with_responses(&input[..split]);
        replies.extend(terminal.process_with_responses(&input[split..]));
        assert_eq!(
            replies,
            [
                b"\x1b[?69;2$y".to_vec(),
                b"\x1b[?69;1$y".to_vec(),
                b"\x1b[2;3R".to_vec()
            ],
            "{split}"
        );
        assert_eq!(rows(&terminal)[2], "   A      ");
        let snapshot = terminal.snapshot();
        assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (2, 4));
    }
}

#[test]
fn margin_defaults_invalid_parameters_and_ansi_save_do_not_collide() {
    let mut terminal = TerminalModel::new(10, 5, 20);
    terminal.process(b"\x1b[3;6H\x1b[s\x1b[H\x1b[2;8s\x1b[u");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        [b"\x1b[3;6R".to_vec()]
    );
    terminal.process(b"\x1b[?69h\x1b[3;8s\x1b[?6h");
    for invalid in [
        b"\x1b[8;3s".as_slice(),
        b"\x1b[3;3s",
        b"\x1b[65535;8s",
        b"\x1b[2;8;9s",
        b"\x1b[2:3;8s",
        b"\x1b[2;9\x18s",
    ] {
        terminal.process(b"\x1b[H");
        terminal.process(invalid);
        terminal.process(b"\x1b[H");
        assert_eq!(
            terminal.process_with_responses(b"\x1b[6n"),
            [b"\x1b[1;1R".to_vec()]
        );
        assert_eq!(terminal.snapshot().cursor_column, 2, "{invalid:?}");
    }
    for default in [b"\x1b[s".as_slice(), b"\x1b[0;0s", b"\x1b[1;65535s"] {
        terminal.process(default);
        terminal.process(b"\x1b[H");
        assert_eq!(terminal.snapshot().cursor_column, 0);
        terminal.process(b"\x1b[3;8s");
    }
    terminal.process(b"\x1b[?69l\x1b[H");
    assert_eq!(terminal.snapshot().cursor_column, 0);
}

#[test]
fn rectangular_scroll_preserves_sides_rows_history_and_background() {
    let mut terminal = numbered_page();
    terminal.process(b"\x1b[44m\x1b[65535S");
    assert_eq!(
        rows(&terminal),
        [
            "0011111188",
            "00      88",
            "00      88",
            "00      88",
            "0055555588"
        ]
    );
    assert_eq!(terminal.term.history_size(), 0);
    assert_eq!(
        terminal.term.grid()[Line(1)][Column(2)].bg,
        Color::Named(NamedColor::Blue)
    );

    let mut terminal = numbered_page();
    terminal.process(b"\x1b[S");
    assert_eq!(
        rows(&terminal),
        [
            "0011111188",
            "0033333388",
            "0044444488",
            "00      88",
            "0055555588"
        ]
    );
    terminal.process(b"\x1b[T");
    assert_eq!(
        rows(&terminal),
        [
            "0011111188",
            "00      88",
            "0033333388",
            "0044444488",
            "0055555588"
        ]
    );
    assert_eq!(terminal.term.history_size(), 0);
}

#[test]
fn margin_wrap_controls_and_index_only_scroll_inside_rectangle() {
    let mut terminal = numbered_page();
    terminal.process(b"\x1b[4;8HXY");
    assert_eq!(rows(&terminal)[3], "00Y     88");
    assert_eq!(rows(&terminal)[2], "0044444X88");
    terminal.process(b"\rZ\x08Q\x1b[999CZ\r\t!");
    assert_eq!(rows(&terminal)[3], "00Q    !88");
    assert_eq!(terminal.term.history_size(), 0);

    let mut terminal = numbered_page();
    let before = rows(&terminal);
    terminal.process(b"\x1b[4;1H\n\x1b[2;10H\x1bM");
    assert_eq!(rows(&terminal), before);
    terminal.process(b"\x1b[4;4H\n");
    assert_eq!(rows(&terminal)[1], "0033333388");
    terminal.process(b"\x1b[2;4H\x1bM");
    assert_eq!(rows(&terminal)[1], "00      88");
    terminal.process(b"\x1b[?7l\x1b[3;8HAB");
    assert_eq!(rows(&terminal)[2], "0033333B88");
}

#[test]
fn margin_character_and_line_edits_protect_surrounding_cells() {
    let mut terminal = numbered_page();
    terminal.process(b"\x1b[3;4H\x1b[2@");
    assert_eq!(rows(&terminal)[2], "003  33388");
    terminal.process(b"\x1b[65535P");
    assert_eq!(rows(&terminal)[2], "003     88");
    terminal.process(b"\x1b[3;1H\x1b[@\x1b[P\x1b[L\x1b[M");
    assert_eq!(rows(&terminal)[2], "003     88");
    terminal.process(b"\x1b[3;4H\x1b[4hAB\x1b[4l");
    assert_eq!(rows(&terminal)[2], "003AB   88");
    terminal.process(b"\x1b[2;4H\x1b[L");
    assert_eq!(rows(&terminal)[1], "00      88");
    assert_eq!(rows(&terminal)[3], "003AB   88");
    terminal.process(b"\x1b[M");
    assert_eq!(rows(&terminal)[1], "0022222288");
    assert_eq!(rows(&terminal)[2], "003AB   88");
    terminal.process(b"\x1b[3;4H\x1b[65535X");
    assert_eq!(rows(&terminal)[2], "003       ");
}

#[test]
fn origin_relative_motion_does_not_apply_offsets_twice() {
    let mut terminal = numbered_page();
    terminal.process(b"\x1b[?6h\x1b[2;2H\x1b[B\x1b[CX\x1b[A\x1b[DY");
    assert_eq!(rows(&terminal)[3], "0044X44488");
    assert_eq!(rows(&terminal)[2], "0033Y33388");
    terminal.process(b"\x1b[1G\x1b[1dZ");
    assert_eq!(rows(&terminal)[1], "00Z2222288");
    terminal.process(b"\x1b[999C\x1b[999B");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        [b"\x1b[3;6R".to_vec()]
    );
    terminal.process(b"\x1b[999D\x1b[999A");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        [b"\x1b[1;1R".to_vec()]
    );
    terminal.process(b"\x1b[999I");
    assert_eq!(terminal.snapshot().cursor_column, 7);
    terminal.process(b"\x1b[999Z");
    assert_eq!(terminal.snapshot().cursor_column, 2);
}

#[test]
fn margins_reset_and_survive_buffer_switches_without_erasing_pages() {
    let mut terminal = numbered_page();
    terminal.process(b"\x1b[?1049h\x1b[?6h\x1b[HX\x1b[?1049l\x1b[?6h\x1b[HY");
    assert_eq!(rows(&terminal)[1], "00Y2222288");
    terminal.process(b"\x1b[!p\x1b[HAB");
    assert_eq!(rows(&terminal)[0], "AB11111188");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?69$p"),
        [b"\x1b[?69;2$y".to_vec()]
    );
    terminal.process(b"\x1b[?69h\x1b[3;8s");
    terminal.resize(12, 5);
    terminal.process(b"\x1b[?6h\x1b[H");
    assert_eq!(terminal.snapshot().cursor_column, 0);
    terminal.process(b"\x1b[3;8s\x1bc\x1b[?6h\x1b[H");
    assert_eq!(terminal.snapshot().cursor_column, 0);
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?69$p"),
        [b"\x1b[?69;2$y".to_vec()]
    );
}

#[test]
fn rectangular_edits_repair_wide_edges_and_keep_copy_and_resize_bounded() {
    let mut terminal = TerminalModel::new(10, 4, 20);
    terminal.process("\x1b[1;2H中\x1b[2;8H界\x1b[?69h\x1b[3;8s\x1b[S".as_bytes());
    for line in 0..4 {
        for column in 0..10 {
            let flags = terminal.term.grid()[Line(line)][Column(column)].flags;
            if flags.contains(Flags::WIDE_CHAR) {
                assert!(column < 9);
                assert!(
                    terminal.term.grid()[Line(line)][Column(column + 1)]
                        .flags
                        .contains(Flags::WIDE_CHAR_SPACER)
                );
            }
            if flags.contains(Flags::WIDE_CHAR_SPACER) {
                assert!(column > 0);
                assert!(
                    terminal.term.grid()[Line(line)][Column(column - 1)]
                        .flags
                        .contains(Flags::WIDE_CHAR)
                );
            }
        }
    }
    terminal.process(b"\x1b[?6h\x1b[Habcdefghi");
    assert_eq!(
        terminal.selection_text(0, 0, 1, 9).trim_end(),
        "  abcdef\n  ghi"
    );
    assert_eq!(terminal.term.history_size(), 0);
    terminal.resize(12, 4);
    assert_eq!(
        terminal.selection_text(0, 0, 1, 11).trim_end(),
        "  abcdef\n  ghi"
    );
}

#[test]
fn wide_character_edits_and_margin_wrap_keep_whole_glyphs() {
    for command in [
        b"\x1b[@".as_slice(),
        b"\x1b[2@",
        b"\x1b[P",
        b"\x1b[2P",
        b"\x1b[X",
        b"\x1b[2X",
        b"\x1b[4hZ\x1b[4l",
    ] {
        for column in 2..=7 {
            let mut terminal = TerminalModel::new(10, 4, 20);
            terminal.process("\x1b[1;1H0中甲乙界8\x1b[?69h\x1b[3;8s".as_bytes());
            terminal.process(format!("\x1b[1;{column}H").as_bytes());
            terminal.process(command);
            for col in 0..10 {
                let flags = terminal.term.grid()[Line(0)][Column(col)].flags;
                if flags.contains(Flags::WIDE_CHAR) {
                    assert!(col < 9);
                    assert!(
                        terminal.term.grid()[Line(0)][Column(col + 1)]
                            .flags
                            .contains(Flags::WIDE_CHAR_SPACER),
                        "{command:?}, {column}, {col}"
                    );
                }
                if flags.contains(Flags::WIDE_CHAR_SPACER) {
                    assert!(col > 0);
                    assert!(
                        terminal.term.grid()[Line(0)][Column(col - 1)]
                            .flags
                            .contains(Flags::WIDE_CHAR)
                    );
                }
            }
        }
    }
    let mut terminal = TerminalModel::new(10, 4, 20);
    terminal.process("\x1b[?69h\x1b[3;8s\x1b[1;8H中\u{301}Z".as_bytes());
    assert_eq!(
        terminal.selection_text(0, 0, 1, 9).trim_end(),
        "\n  中\u{301}Z"
    );
    assert_eq!(terminal.snapshot().cursor_column, 5);
}

#[test]
fn erase_uses_physical_page_and_full_width_scroll_still_reaches_history() {
    let mut terminal = numbered_page();
    terminal.process(b"\x1b[3;4H\x1b[2K");
    assert_eq!(rows(&terminal)[2], "          ");
    terminal.process(b"\x1b[2J");
    assert_eq!(rows(&terminal), ["          "; 5]);
    let history = terminal.term.history_size();
    terminal.process(b"\x1b[?69l\x1b[r\x1b[5;1Hbottom\n");
    assert_eq!(terminal.term.history_size(), history + 1);
    assert_eq!(rows(&terminal)[3], "bottom    ");
    terminal.process(b"\x1b[?69h\x1b[3;8s\x1b[?6h\x1b[H\x1b7\x1b[4;5H\x1b8A");
    assert_eq!(rows(&terminal)[0], "  A       ");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        [b"\x1b[1;2R".to_vec()]
    );
}

#[test]
fn rectangular_scroll_publishes_moved_styles_and_links_with_stable_outer_rows() {
    let mut terminal = numbered_page();
    terminal
        .process(b"\x1b[3;4H\x1b[31;5m\x1b]8;id=m;https://example.com\x1b\\Z\x1b]8;;\x1b\\\x1b[0m");
    let before = terminal.snapshot();
    terminal.process(b"\x1b[S");
    let after = terminal.snapshot();
    assert!(std::sync::Arc::ptr_eq(&before.lines[0], &after.lines[0]));
    assert!(std::sync::Arc::ptr_eq(&before.lines[4], &after.lines[4]));
    assert_eq!(after.dirty_rows, [1, 2, 3]);
    let moved = after.lines[1]
        .runs
        .iter()
        .find(|run| run.text == "Z")
        .unwrap();
    assert_eq!(moved.column, 3);
    assert_eq!(moved.style.foreground, TerminalColor::Indexed(1));
    assert_eq!(moved.style.blink, TerminalBlink::Slow);
    assert_eq!(
        terminal.hyperlink_at_cell(1, 3),
        Some(("https://example.com".to_owned(), 3, 4))
    );
    assert!(terminal.hyperlink_at_cell(2, 3).is_none());
    assert_eq!(terminal.selection_text(1, 3, 1, 3), "Z");
}
