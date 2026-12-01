//! P0 byte scenarios: observable cells, attributes, cursor and ordered replies.

use super::*;
use alacritty_terminal::grid::Dimensions;

fn row_text(terminal: &mut TerminalModel, row: usize) -> String {
    terminal
        .selection_text(row, 0, row, terminal.size().columns() as usize - 1)
        .trim_end()
        .to_owned()
}

#[test]
fn c0_controls_and_both_line_drawing_charsets_survive_every_split() {
    let input = b"\0A\x7fB\x08C\x09D\rE\nF\x1b[3;1H\x1b(0lqk\x1b(B\x1b)0\x0ex\x0fZ\x07";
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(12, 4, 10);
        terminal.process(&input[..split]);
        terminal.process(&input[split..]);
        assert_eq!(row_text(&mut terminal, 0), "EC\t     D", "{split}");
        assert_eq!(row_text(&mut terminal, 1), " F", "{split}");
        assert_eq!(row_text(&mut terminal, 2), "┌─┐│Z", "{split}");
        assert!(terminal.take_bell());
        assert!(!terminal.take_bell());
    }
}

#[test]
fn cancelled_and_unknown_sequences_leave_the_next_command_usable() {
    for cancel in [0x18, 0x1a] {
        let input = [b"\x1b[31".as_slice(), &[cancel], b"mA\x1b[999zB\x1b[32mC"].concat();
        for split in 0..=input.len() {
            let mut terminal = TerminalModel::new(20, 3, 10);
            terminal.process(&input[..split]);
            terminal.process(&input[split..]);
            assert_eq!(terminal.contents(), "mABC");
            let snapshot = terminal.snapshot();
            assert_eq!(
                snapshot.lines[0].runs[0].style.foreground,
                TerminalColor::Default
            );
            assert_eq!(
                snapshot.lines[0].runs[1].style.foreground,
                TerminalColor::Indexed(2)
            );
        }
    }
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(format!("\x1b[{}mA\x1b[31mB", "1;".repeat(100)).as_bytes());
    let snapshot = terminal.snapshot();
    assert!(!snapshot.lines[0].runs[0].style.bold);
    assert_eq!(
        snapshot.lines[0].runs[1].style.foreground,
        TerminalColor::Indexed(1)
    );
}

#[test]
fn escape_save_restore_keeps_attributes_charset_and_position() {
    let mut terminal = TerminalModel::new(12, 4, 10);
    terminal.process(b"\x1b[31;1m\x1b(0\x1b[2;3H\x1b7\x1b[0m\x1b(B\x1b[4;8H\x1b8q");
    let snapshot = terminal.snapshot();
    let run = snapshot.lines[1]
        .runs
        .iter()
        .find(|run| run.text == "─")
        .unwrap();
    assert_eq!(run.column, 2);
    assert!(run.style.bold);
    assert_eq!(run.style.foreground, TerminalColor::Indexed(1));
    assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (1, 3));
}

#[test]
fn saved_cursor_restores_origin_wrap_and_active_charset() {
    let mut terminal = TerminalModel::new(12, 5, 10);
    terminal.process(b"\x1b[2;4r\x1b[?6h\x1b[?7l\x1b)0\x0e\x1b[2;3H\x1b7\x1b[?6l\x1b[?7h\x0f\x1b8");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?6$p\x1b[?7$p\x1b[6n"),
        [b"\x1b[?6;1$y".as_slice(), b"\x1b[?7;2$y", b"\x1b[2;3R"]
    );
    terminal.process(b"q");
    assert_eq!(row_text(&mut terminal, 2), "  ─");
}

#[test]
fn csi_editing_defaults_and_zero_parameters_preserve_cells() {
    let cases: &[(&[u8], &str)] = &[
        (b"\x1b[@", "ab cdef"),
        (b"\x1b[0@", "ab cdef"),
        (b"\x1b[2@", "ab  cdef"),
        (b"\x1b[P", "abdef"),
        (b"\x1b[0P", "abdef"),
        (b"\x1b[2P", "abef"),
        (b"\x1b[X", "ab def"),
        (b"\x1b[2X", "ab  ef"),
        (b"\x1b[K", "ab"),
        (b"\x1b[1K", "   def"),
        (b"\x1b[2K", ""),
        (b"\x1b[65535P", "ab"),
    ];
    for (command, expected) in cases {
        let mut terminal = TerminalModel::new(12, 4, 10);
        terminal.process(b"abcdef\x1b[1;3H");
        terminal.process(command);
        assert_eq!(row_text(&mut terminal, 0), *expected, "{command:?}");
        assert_eq!(terminal.snapshot().cursor_column, 2);
    }
}

#[test]
fn origin_mode_cursor_queries_match_the_next_written_cell() {
    let mut terminal = TerminalModel::new(12, 5, 10);
    let replies = terminal.process_with_responses(
        b"\x1b[2;4r\x1b[?6h\x1b[0;0H\x1b[6nA\x1b[65535;65535H\x1b[6nB\x1b[?6l\x1b[H\x1b[6n",
    );
    assert_eq!(
        replies,
        [b"\x1b[1;1R".as_slice(), b"\x1b[3;12R", b"\x1b[1;1R"]
    );
    assert_eq!(row_text(&mut terminal, 1), "A");
    assert_eq!(row_text(&mut terminal, 3), "           B");
    assert_eq!(
        (
            terminal.snapshot().cursor_row,
            terminal.snapshot().cursor_column
        ),
        (0, 0)
    );
}

#[test]
fn region_scroll_and_line_edits_leave_outside_rows_and_history_intact() {
    for (command, expected) in [
        ("\x1b[S", ["top", "two", "three", "", "bottom"]),
        ("\x1b[T", ["top", "", "one", "two", "bottom"]),
        ("\x1b[2;1H\x1b[L", ["top", "", "one", "two", "bottom"]),
        ("\x1b[2;1H\x1b[M", ["top", "two", "three", "", "bottom"]),
        ("\x1b[4;1H\x1bD", ["top", "two", "three", "", "bottom"]),
        ("\x1b[2;1H\x1bM", ["top", "", "one", "two", "bottom"]),
    ] {
        let mut terminal = TerminalModel::new(12, 5, 10);
        terminal.process(b"top\r\none\r\ntwo\r\nthree\r\nbottom\x1b[2;4r");
        terminal.process(command.as_bytes());
        for (row, expected) in expected.into_iter().enumerate() {
            assert_eq!(
                row_text(&mut terminal, row),
                expected,
                "{command:?}, row {row}"
            );
        }
        assert!(
            !terminal.scroll(1),
            "a partial region must not create history"
        );
    }
}

#[test]
fn all_sixteen_foreground_background_indices_and_resets_are_distinct() {
    let mut terminal = TerminalModel::new(20, 17, 10);
    for background in 0..16 {
        terminal.process(format!("\x1b[{};1H", background + 1).as_bytes());
        for foreground in 0..16 {
            let fg = if foreground < 8 {
                30 + foreground
            } else {
                90 + foreground - 8
            };
            let bg = if background < 8 {
                40 + background
            } else {
                100 + background - 8
            };
            terminal.process(format!("\x1b[{fg};{bg}mX").as_bytes());
        }
    }
    terminal.process(b"\x1b[17;1H\x1b[39;49mA\x1b[1;2;3;4;7;8;9mB\x1b[0mC");
    let snapshot = terminal.snapshot();
    let (palette_lines, style_lines) = snapshot.lines.split_at(16);
    for (background, line) in palette_lines.iter().enumerate() {
        for (foreground, run) in line.runs[..16].iter().enumerate() {
            assert_eq!(run.column, foreground);
            assert_eq!(
                run.style.foreground,
                TerminalColor::Indexed(foreground as u8)
            );
            assert_eq!(
                run.style.background,
                TerminalColor::Indexed(background as u8)
            );
        }
    }
    let runs = &style_lines[0].runs;
    assert_eq!(runs[0].style, TerminalStyle::default());
    assert!(runs[1].style.bold && runs[1].style.dim && runs[1].style.italic);
    assert!(runs[1].style.underline && runs[1].style.inverse && runs[1].style.hidden);
    assert!(runs[1].style.strikethrough);
    assert_eq!(runs[2].style, TerminalStyle::default());
}

#[test]
fn malformed_utf8_recovers_without_executing_encoded_c1_controls() {
    let input = b"A\xc0\xafB\xed\xa0\x80C\xf4\x90\x80\x80D\xe2E\xc2\x9bZ";
    let mut whole = TerminalModel::new(80, 3, 10);
    whole.process(input);
    // The selected parser drops unimplemented C1 bytes, including stray
    // continuations in 0x80..=0x9f. Other invalid subsequences emit U+FFFD.
    // U+009B decoded from valid UTF-8 never becomes a second CSI introducer.
    let visible = "A��B��C�D�EZ";
    assert_eq!(whole.contents(), visible);
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(80, 3, 10);
        terminal.process(&input[..split]);
        terminal.process(&input[split..]);
        assert_eq!(terminal.contents(), visible, "split {split}");
    }
    let mut terminal = TerminalModel::new(80, 3, 10);
    for byte in input {
        terminal.process(std::slice::from_ref(byte));
    }
    assert_eq!(terminal.contents(), visible);
}

#[test]
fn text_blink_attributes_restore_and_reset_without_changing_columns_or_copy() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("\x1b[5;4m中\x1b7\x1b[6mA\x1b[25mB\x1b[0mC".as_bytes());
    let snapshot = terminal.snapshot();
    let runs = &snapshot.lines[0].runs;
    assert_eq!(
        (runs[0].text.as_str(), runs[0].cells, runs[0].style.blink),
        ("中", 2, TerminalBlink::Slow)
    );
    assert_eq!(runs[1].style.blink, TerminalBlink::Rapid);
    assert_eq!(runs[2].style.blink, TerminalBlink::None);
    assert!(runs[2].style.underline, "25 only cancels blinking");
    assert_eq!(runs[3].style, TerminalStyle::default());
    assert_eq!(snapshot.cursor_column, 5);
    assert_eq!(terminal.selection_text(0, 0, 0, 4), "中ABC");
    terminal.process(b"\x1b8X");
    let snapshot = terminal.snapshot();
    let restored = snapshot.lines[0]
        .runs
        .iter()
        .find(|run| run.text.contains('X'))
        .unwrap();
    assert_eq!(restored.style.blink, TerminalBlink::Slow);
    assert!(restored.style.underline);
    terminal.process(b"\x1bcZ");
    assert_eq!(
        terminal.snapshot().lines[0].runs[0].style.blink,
        TerminalBlink::None
    );
}

#[test]
fn legacy_buffers_keep_saved_slots_across_resize_and_1049_restores_modes() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"primary\x1b[?1048h\x1b[?47h\x1b[Halt\x1b[?1048h\x1b[?47l");
    terminal.resize(30, 4);
    terminal.process(b"\x1b[?1048l!");
    assert_eq!(row_text(&mut terminal, 0), "primary!");
    terminal.process(b"\x1b[?47h\x1b[?1048l?");
    assert_eq!(row_text(&mut terminal, 0), "alt?");
    terminal.process(b"\x1b[?1047l\x1b[?1049h\x1b[?7l\x1b[?6h\x1b[31m\x1b[?1049l");
    assert_eq!(terminal.viewport_mode(), TerminalViewportMode::Follow);
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?7$p\x1b[?6$p"),
        [b"\x1b[?7;1$y".as_slice(), b"\x1b[?6;2$y"]
    );
    terminal.process(b"Z");
    assert_eq!(row_text(&mut terminal, 0), "primZry!");
    assert_eq!(
        terminal.snapshot().lines[0].runs[0].style.foreground,
        TerminalColor::Default
    );
    terminal.process(b"\x1bc\x1b[?47h");
    assert_eq!(terminal.contents(), "");
}

#[test]
fn screen_erase_and_insert_mode_keep_the_cursor_and_current_background() {
    for (command, expected) in [
        (b"\x1b[J".as_slice(), ["one", "t", ""]),
        (b"\x1b[1J".as_slice(), ["", "  o", "three"]),
        (b"\x1b[2J".as_slice(), ["", "", ""]),
    ] {
        let mut terminal = TerminalModel::new(12, 3, 10);
        terminal.process(b"one\r\ntwo\r\nthree\x1b[2;2H\x1b[44m");
        terminal.process(command);
        for (row, expected) in expected.into_iter().enumerate() {
            assert_eq!(row_text(&mut terminal, row), expected);
        }
        let snapshot = terminal.snapshot();
        assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (1, 1));
        let erased = snapshot.lines[1]
            .runs
            .iter()
            .find(|run| run.column <= 1 && run.column + run.cells > 1)
            .unwrap();
        assert_eq!(erased.style.background, TerminalColor::Indexed(4));
    }
    let mut terminal = TerminalModel::new(12, 3, 10);
    terminal.process(b"abcdef\x1b[1;3H\x1b[4hXY\x1b[4lZ");
    assert_eq!(row_text(&mut terminal, 0), "abXYZdef");
}

#[test]
fn screen_reverse_mode_projects_existing_cells_without_mutating_page_data() {
    let input = b"\x1b[2;3Hplain\x1b[31;44mcolor\x1b[7minverse\x1b[0m\x1b[?5h\x1b[?5$p";
    let palette = TerminalQueryPalette::default();
    let rgb = |color: TerminalQueryColor| TerminalColor::Rgb {
        red: color.red,
        green: color.green,
        blue: color.blue,
    };
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(40, 4, 10);
        terminal.process(b"\x1b[2;3Hplain\x1b[31;44mcolor\x1b[7minverse\x1b[0m");
        let before_grid = terminal.term.grid().clone();
        let before = terminal.snapshot();
        terminal.process(b"\x1bc");
        let mut replies = terminal.process_with_responses(&input[..split]);
        replies.extend(terminal.process_with_responses(&input[split..]));
        assert_eq!(replies, [b"\x1b[?5;1$y"], "split {split}");
        let reversed = terminal.snapshot();
        assert_eq!(terminal.term.grid(), &before_grid);
        assert_eq!(reversed.foreground_color, rgb(palette.background));
        assert_eq!(reversed.background_color, rgb(palette.foreground));
        assert_eq!(reversed.cursor_color, rgb(palette.background));
        assert_eq!(
            (reversed.cursor_row, reversed.cursor_column),
            (before.cursor_row, before.cursor_column)
        );
        assert_eq!(terminal.selection_text(1, 0, 1, 23), "  plaincolorinverse");
        terminal.process(b"\x1b[?5h\x1b[?5l");
        assert_eq!(terminal.snapshot().lines[1].runs, before.lines[1].runs);
        assert_eq!(
            terminal.process_with_responses(b"\x1b[?5$p"),
            [b"\x1b[?5;2$y"]
        );
    }
}

#[test]
fn soft_reset_restores_selected_modes_without_erasing_the_screen() {
    let setup = b"history\r\none\r\ntwo\r\nthree\x1b[2;3r\x1b[?6;1;25h\x1b[?25l\x1b[?7l\x1b=\x1b[4;20h\x1b[31;44;1;4;5m\x1b)0\x0e\x1b[2;3H\x1b7\x1b[5 q";
    let reset = b"\x1b[!p";
    for split in 0..=reset.len() {
        let mut terminal = TerminalModel::new(20, 3, 10);
        terminal.process(setup);
        let text = terminal.contents();
        let position = terminal.term.grid().cursor.point;
        let before_cells = terminal.term.grid().clone();
        terminal.process(&reset[..split]);
        terminal.process(&reset[split..]);
        assert_eq!(terminal.contents(), text);
        assert_eq!(terminal.term.grid().cursor.point, position);
        assert_eq!(
            terminal.term.grid().history_size(),
            before_cells.history_size()
        );
        assert_eq!(terminal.term.grid().cursor.template, Default::default());
        let replies = terminal
            .process_with_responses(b"\x1b[?1$p\x1b[?6$p\x1b[?7$p\x1b[?25$p\x1b[4$p\x1b[20$p");
        assert_eq!(
            replies,
            [
                b"\x1b[?1;2$y".as_slice(),
                b"\x1b[?6;2$y",
                b"\x1b[?7;1$y",
                b"\x1b[?25;1$y",
                b"\x1b[4;2$y",
                b"\x1b[20;1$y"
            ]
        );
        assert!(
            !terminal
                .term
                .mode()
                .contains(alacritty_terminal::term::TermMode::APP_KEYPAD)
        );
        assert_eq!(terminal.snapshot().cursor_shape, TerminalCursorShape::Block);
        terminal.process(b"q");
        assert!(
            terminal.contents().contains('q'),
            "soft reset must restore ASCII G0"
        );
        terminal.process(b"\x1b8");
        assert_eq!(
            (
                terminal.snapshot().cursor_row,
                terminal.snapshot().cursor_column
            ),
            (0, 0)
        );
    }
}

#[test]
fn soft_reset_keeps_alternate_content_tabs_palette_title_and_transport_negotiation() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"primary\x1b[?1049h\x1b[Halternate\x1b[3g\x1b[1;6H\x1bH\x1b[2;3r\x1b[?1000;1004;1006;1016;2004;5h\x1b]2;retained\x07\x1b]10;#123456\x07\x1b[!p");
    assert_eq!(
        terminal.viewport_mode(),
        TerminalViewportMode::AlternateScreen
    );
    assert_eq!(terminal.contents(), "alternate");
    assert_eq!(
        terminal.take_title_update(),
        Some(Some("retained".to_owned()))
    );
    assert_eq!(
        terminal.process_with_responses(b"\x1b]10;?\x07"),
        [b"\x1b]10;rgb:1212/3434/5656\x07"]
    );
    assert_eq!(
        terminal.encode_paste("text"),
        Some(b"\x1b[200~text\x1b[201~".to_vec())
    );
    assert_eq!(terminal.encode_focus_event(true), Some(b"\x1b[I".to_vec()));
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?1016$p"),
        [b"\x1b[?1016;1$y"]
    );
    assert!(terminal.mouse_button_reporting_active());
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?5$p"),
        [b"\x1b[?5;1$y"]
    );
    terminal.process(b"\x1b[H\t");
    assert_eq!(
        terminal.snapshot().cursor_column,
        5,
        "soft reset preserves custom tab stops"
    );
    terminal.process(b"\x1b[?1049l");
    assert_eq!(terminal.contents(), "primary");

    // The full-height margins restored by DECSTR include the last row.
    terminal.process(
        b"\x1b[1;1Htop\x1b[2;1Hone\x1b[3;1Htwo\x1b[4;1Hbottom\x1b[2;3r\x1b[!p\x1b[4;1H\x1bD",
    );
    assert_eq!(row_text(&mut terminal, 0), "one");
    assert_eq!(row_text(&mut terminal, 1), "two");
    assert_eq!(row_text(&mut terminal, 2), "bottom");
    assert_eq!(row_text(&mut terminal, 3), "");
}

#[test]
fn malformed_soft_reset_stays_inert_and_ris_clears_reverse_mode() {
    for sequence in [
        b"\x1b[!\x18p".as_slice(),
        b"\x1b[!\x1ap",
        b"\x1b[2!p",
        b"\x1b[0;0!p",
    ] {
        let mut terminal = TerminalModel::new(20, 4, 10);
        terminal.process(b"\x1b[?1h\x1b[31m");
        terminal.process(sequence);
        assert!(terminal.application_cursor());
        terminal.process(b"X");
        assert_eq!(
            terminal.snapshot().lines[0].runs[0].style.foreground,
            TerminalColor::Indexed(1)
        );
    }
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"primary\x1b[?5h\x1b[?1049h\x1b[!p");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?5$p"),
        [b"\x1b[?5;1$y"]
    );
    terminal.process(b"\x1bc");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?5$p"),
        [b"\x1b[?5;2$y"]
    );
    assert_eq!(terminal.viewport_mode(), TerminalViewportMode::Follow);
    assert_eq!(terminal.contents(), "");
}

#[test]
fn reverse_projection_preserves_scrollback_and_restores_colors_across_buffer_switches() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(b"first\r\nsecond\r\nthird\r\nfourth");
    assert!(terminal.scroll(1));
    let before = terminal.snapshot();
    let copy = terminal.selection_text(0, 0, 2, 19);
    terminal.process(b"\x1b[?5h");
    let reversed = terminal.snapshot();
    assert_eq!(reversed.display_offset, before.display_offset);
    assert_eq!(terminal.selection_text(0, 0, 2, 19), copy);
    terminal.process(b"\x1b[?5h");
    let repeated = terminal.snapshot();
    assert_eq!(repeated.lines, reversed.lines);
    assert!(repeated.dirty_rows.is_empty());
    terminal.scroll_to_bottom();
    terminal.process(b"\x1b[?1049h\x1b[Halt\x1b[!p\x1b[?1049l");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?5$p"),
        [b"\x1b[?5;1$y"]
    );
    terminal.process(b"\x1b[?5l");
    assert!(terminal.scroll(1));
    let restored = terminal.snapshot();
    assert_eq!(restored.lines[0].runs, before.lines[0].runs);
    assert_eq!(terminal.selection_text(0, 0, 2, 19), copy);
}
