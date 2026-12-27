//! Byte-level compatibility checks through the same parser used for live tabs.

use super::*;

#[test]
fn sgr_21_uses_double_underline_without_canceling_bold() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"\x1b[1;21mA\x1b[24mB\x1b[22mC");
    let snapshot = terminal.snapshot();
    let runs = &snapshot.lines[0].runs;
    assert!(runs[0].style.bold);
    assert_eq!(
        runs[0].style.underline_style,
        TerminalUnderlineStyle::Double
    );
    assert!(runs[1].style.bold);
    assert_eq!(runs[1].style.underline_style, TerminalUnderlineStyle::None);
    assert!(!runs[2].style.bold);
}

#[test]
fn line_feed_new_line_mode_applies_to_lf_vt_and_ff() {
    let mut terminal = TerminalModel::new(20, 6, 10);
    assert_eq!(
        terminal.process_with_responses(b"\x1b[20h\x1b[20$pA\nB\x0bC\x0cD\x1b[20l\x1b[20$p\nE"),
        [b"\x1b[20;1$y", b"\x1b[20;2$y"].map(|reply| reply.to_vec())
    );
    assert_eq!(terminal.contents(), "A\nB\nC\nD\n E");
}

#[test]
fn index_keeps_its_column_and_return_uses_the_negotiated_mode() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    let key = TerminalKey::Return;
    let modifiers = TerminalModifiers::default();
    assert_eq!(
        terminal.encode_input_key(&key, modifiers),
        Some(b"\r".to_vec())
    );

    terminal.process(b"\x1b[20hA\x1bDB\x1bEC");
    assert_eq!(terminal.contents(), "A\n B\nC");
    assert_eq!(
        terminal.encode_input_key(&key, modifiers),
        Some(b"\r\n".to_vec())
    );

    terminal.process(b"\x1b[20l");
    assert_eq!(
        terminal.encode_input_key(&key, modifiers),
        Some(b"\r".to_vec())
    );
}

#[test]
fn extended_mouse_mode_queries_follow_sequence_order() {
    let input = b"\x1b[?1015$p\x1b[?1015h\x1b[?1015$p\x1b[?1006h\x1b[?1015$p\x1b[?1016h\x1b[?1016$p\x1bc\x1b[?1016$p";
    let expected = [
        b"\x1b[?1015;2$y",
        b"\x1b[?1015;1$y",
        b"\x1b[?1015;2$y",
        b"\x1b[?1016;1$y",
        b"\x1b[?1016;2$y",
    ];
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(20, 4, 10);
        let mut replies = terminal.process_with_responses(&input[..split]);
        replies.extend(terminal.process_with_responses(&input[split..]));
        assert_eq!(
            replies,
            expected.map(|reply| reply.to_vec()),
            "split {split}"
        );
    }
}

#[test]
fn osc22_pointer_changes_require_complete_sequences_and_keep_screen_state() {
    use TerminalPointerShape::{Crosshair, Pointer, Text, Wait};

    for sequence in [b"\x1b]22;pointer\x07".as_slice(), b"\x1b]22;=pointer\x1b\\"] {
        for split in 0..sequence.len() {
            let mut terminal = TerminalModel::new(20, 4, 10);
            terminal.process(&sequence[..split]);
            assert_eq!(terminal.snapshot().pointer_shape, Text);
            terminal.process(&sequence[split..]);
            assert_eq!(terminal.snapshot().pointer_shape, Pointer);
        }
    }

    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"\x1b]22;pointer\x07\x1b]22;unknown\x07");
    assert_eq!(terminal.snapshot().pointer_shape, Pointer);
    terminal.process(b"\x1b[?1049h");
    assert_eq!(terminal.snapshot().pointer_shape, Text);
    terminal.process(b"\x1b]22;crosshair\x07");
    assert_eq!(terminal.snapshot().pointer_shape, Crosshair);
    terminal.process(b"\x1b[?1049l");
    assert_eq!(terminal.snapshot().pointer_shape, Pointer);
    terminal.process(b"\x1b[?1049h");
    assert_eq!(terminal.snapshot().pointer_shape, Crosshair);
    terminal.process(b"\x1b]22;\x07");
    assert_eq!(terminal.snapshot().pointer_shape, Text);
    terminal.process(b"\x1bc");
    assert_eq!(terminal.snapshot().pointer_shape, Text);
    terminal.process(b"\x1b]22;wait\x07\x1b]22;poi");
    assert_eq!(terminal.snapshot().pointer_shape, Wait);
    terminal.clear_shell_integration();
    terminal.process(b"nter\x07");
    assert_eq!(terminal.snapshot().pointer_shape, Text);
}

#[test]
fn saved_cursor_is_independent_on_each_screen() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"primary\x1b[?1048h\r\x1b[?1048l!");
    assert_eq!(terminal.viewport_mode(), TerminalViewportMode::Follow);
    assert_eq!(terminal.contents(), "primary!");

    terminal.process(b"\x1b[?1049h\x1b[Halternate\x1b[?1048h\r\x1b[?1048l!");
    assert_eq!(
        terminal.viewport_mode(),
        TerminalViewportMode::AlternateScreen
    );
    assert_eq!(terminal.contents(), "alternate!");
    terminal.process(b"\x1b[?1049l\x1b[?1048l?");
    assert_eq!(terminal.contents(), "primary!?");
}

#[test]
fn legacy_alternate_switches_preserve_content_and_clear_only_on_1047_exit() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(b"primary\x1b[?47h\x1b[Halternate\x1b[?47l");
    assert_eq!(terminal.contents(), "primary");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?47h\x1b[?47$p\x1b[?1047$p"),
        [b"\x1b[?47;1$y".as_slice(), b"\x1b[?1047;1$y"]
    );
    assert_eq!(terminal.contents(), "alternate");
    assert!(!terminal.scroll(1));
    terminal.process(b"\x1b[?47h");
    assert_eq!(
        terminal.contents(),
        "alternate",
        "setting an active mode is idempotent"
    );
    terminal.process(b"\x1b[?1047l\x1b[?1047h");
    assert_eq!(terminal.contents(), "");
    terminal.process(b"\x1b[?47l");
    assert_eq!(terminal.contents(), "primary");
    assert_eq!(
        terminal.snapshot().cursor_column,
        9,
        "47 does not restore a saved cursor"
    );
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?47$p\x1b[?1047$p"),
        [b"\x1b[?47;2$y".as_slice(), b"\x1b[?1047;2$y"]
    );
}

#[test]
fn osc_color_replies_use_query_time_palette_and_matching_terminators() {
    let input = b"\x1b]10;?\x07\x1b]10;#123456\x1b\\\x1b]10;?\x1b\\\x1b]110\x07\x1b]10;?\x07";
    let expected: &[&[u8]] = &[
        b"\x1b]10;rgb:e5e5/e5e5/e5e5\x07",
        b"\x1b]10;rgb:1212/3434/5656\x1b\\",
        b"\x1b]10;rgb:e5e5/e5e5/e5e5\x07",
    ];
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(20, 4, 10);
        let mut replies = terminal.process_with_responses(&input[..split]);
        replies.extend(terminal.process_with_responses(&input[split..]));
        assert_eq!(replies, expected, "split {split}");
    }
}

#[test]
fn cell_size_and_color_queries_share_the_bounded_ordered_queue() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    assert!(
        terminal
            .process_with_responses(b"\x1b[16t\x1b[14t")
            .is_empty()
    );
    let metrics = TerminalGridMetrics::from_physical_cells(20, 4, 9.0, 19.0).unwrap();
    assert_eq!(
        terminal.set_grid_metrics(metrics),
        [b"\x1b[6;19;9t".as_slice(), b"\x1b[4;76;180t"]
    );
    let queries = b"\x1b[16t\x1b]4;1;?\x07".repeat(PROTOCOL_RESPONSE_CAPACITY);
    let replies = terminal.process_with_responses(&queries);
    assert_eq!(replies.len(), PROTOCOL_RESPONSE_CAPACITY);
    let (pairs, remainder) = replies.as_chunks::<2>();
    assert!(remainder.is_empty());
    for [cell, color] in pairs {
        assert_eq!(cell, b"\x1b[6;19;9t");
        assert_eq!(color, b"\x1b]4;1;rgb:cdcd/0000/0000\x07");
    }
}

#[test]
fn canceled_and_oversized_osc_sequences_are_discarded() {
    let mut terminal = TerminalModel::new_with_osc52_clipboard(20, 4, 10, true);
    terminal.process(b"\x1b]2;cancel\x18\x1b]52;c;SGVsbG8=\x1a\x1b]2;abort\x1b[?1015h");
    assert_eq!(terminal.take_title_update(), None);
    assert_eq!(terminal.take_clipboard_store(), None);
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?1015$p"),
        [b"\x1b[?1015;1$y".as_slice()]
    );

    terminal.process(b"\x1b]2;");
    for _ in 0..25 {
        terminal.process(&[b'x'; 4096]);
    }
    terminal.process(b"\x1b");
    terminal.process(b"\\");
    assert_eq!(terminal.take_title_update(), None);
    terminal.process(b"\x1b]2;new\x1b");
    assert_eq!(terminal.take_title_update(), None);
    terminal.process(b"\\");
    assert_eq!(terminal.take_title_update(), Some(Some("new".to_owned())));
}

#[test]
fn osc52_accepts_only_the_default_clipboard_and_complete_payloads() {
    let mut terminal = TerminalModel::new_with_osc52_clipboard(20, 4, 10, true);
    terminal
        .process(b"\x1b]52;cp;?\x07\x1b]52;cp;SGVsbG8=\x07\x1b]52;c;?;extra\x07\x1b]52;c;!\x07");
    assert!(terminal.take_clipboard_load().is_none());
    assert_eq!(terminal.take_clipboard_store(), None);
    terminal.process(b"\x1b]52;;?\x1b\\\x1b]52;c;\x07");
    let formatter = terminal.take_clipboard_load().unwrap();
    assert_eq!(formatter("Hello"), "\x1b]52;c;SGVsbG8=\x1b\\");
    assert_eq!(terminal.take_clipboard_store().as_deref(), Some(""));
}

#[test]
fn hyperlink_hit_spans_use_ids_and_reject_oversized_uris() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process(
        b"\x1b]8;id=first;https://example.test\x07ab\x1b]8;id=second;https://example.test\x07cd",
    );
    assert_eq!(
        terminal.hyperlink_at_cell(0, 1),
        Some(("https://example.test".into(), 0, 2))
    );
    assert_eq!(
        terminal.hyperlink_at_cell(0, 2),
        Some(("https://example.test".into(), 2, 4))
    );
    terminal.process(format!("\x1b]8;;https://example.test/{}\x07e", "x".repeat(2048)).as_bytes());
    assert_eq!(terminal.hyperlink_at_cell(0, 4), None);
}

#[test]
fn emoji_with_text_default_zwj_components_keep_the_tmux_border_column() {
    let text = "👨‍💻 👩‍💻 🧑‍🚀 👨‍👩‍👧‍👦 🏳️‍🌈 🏳️‍⚧️ 🐦‍🔥 🙂‍↔️ 🙂‍↕️";
    for split in 0..=text.len() {
        let mut terminal = TerminalModel::new(80, 3, 10);
        terminal.process(&text.as_bytes()[..split]);
        terminal.snapshot();
        terminal.process(&text.as_bytes()[split..]);
        assert_eq!(terminal.snapshot().cursor_column, 26, "split {split}");
        terminal.process("│".as_bytes());
        assert_eq!(terminal.selection_text(0, 0, 0, 25), text);
        assert_eq!(terminal.selection_text(0, 26, 0, 26), "│");
    }
}

#[test]
fn unicode_graphemes_share_grid_cells_across_every_byte_split() {
    let text = "A👩\u{200d}💻👋🏽🇨🇳🇺🇸1\u{fe0f}\u{20e3}♥\u{fe0f}♥\u{fe0e}Z";
    let expected = [
        "👩\u{200d}💻",
        "👋🏽",
        "🇨🇳",
        "🇺🇸",
        "1\u{fe0f}\u{20e3}",
        "♥\u{fe0f}",
    ];
    for split in 0..=text.len() {
        let mut terminal = TerminalModel::new(20, 3, 10);
        terminal.process(&text.as_bytes()[..split]);
        terminal.snapshot();
        terminal.process(&text.as_bytes()[split..]);
        let snapshot = terminal.snapshot();
        for (index, grapheme) in expected.iter().enumerate() {
            let column = 1 + index * 2;
            let run = snapshot.lines[0]
                .runs
                .iter()
                .find(|run| run.column == column)
                .unwrap();
            assert_eq!(
                (run.text.as_str(), run.cells),
                (*grapheme, 2),
                "split {split}"
            );
            assert_eq!(terminal.selection_text(0, column, 0, column + 1), *grapheme);
            assert_eq!(
                terminal.selection_text(0, column + 1, 0, column + 1),
                *grapheme
            );
        }
        assert_eq!(snapshot.cursor_column, 15, "split {split}");
        assert_eq!(terminal.contents(), text, "split {split}");
        assert_eq!(
            terminal.process_with_responses(b"\x1b[6n"),
            [b"\x1b[1;16R".to_vec()]
        );
    }
}

#[test]
fn unicode_graphemes_keep_pending_wrap_when_they_already_occupy_two_cells() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process("12345678👩\u{200d}".as_bytes());
    terminal.snapshot();
    terminal.process("💻".as_bytes());
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        [b"\x1b[1;10R".to_vec()]
    );
    assert_eq!(terminal.selection_text(0, 8, 0, 9), "👩\u{200d}💻");
    terminal.process(b"X");
    assert_eq!(terminal.contents(), "12345678👩\u{200d}💻X");
    assert_eq!(terminal.snapshot().cursor_row, 1);
}

#[test]
fn unicode_graphemes_wrap_growth_across_every_input_split() {
    let text = "123456789♥\u{fe0f}\u{301}";
    for split in 0..=text.len() {
        let mut terminal = TerminalModel::new(10, 3, 10);
        terminal.process("\x1b[2;1H中D\x1b[1;1H".as_bytes());
        terminal.process(&text.as_bytes()[..split]);
        terminal.snapshot();
        terminal.process(&text.as_bytes()[split..]);

        let frame = terminal.snapshot();
        assert_eq!(
            (frame.cursor_row, frame.cursor_column),
            (1, 2),
            "split {split}"
        );
        assert_eq!(terminal.selection_text(0, 9, 0, 9), "");
        assert_eq!(terminal.selection_text(1, 1, 1, 1), "♥\u{fe0f}\u{301}");
        assert_eq!(terminal.contents(), format!("{text}D"), "split {split}");
        assert_eq!(
            terminal.process_with_responses(b"\x1b[6n"),
            [b"\x1b[2;3R".to_vec()]
        );
    }
}

#[test]
fn unicode_graphemes_wrap_growth_through_scrollback_and_reflow() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process("top\r\nmiddle\r\n1234567891\u{fe0f}\u{20e3}".as_bytes());
    assert_eq!(terminal.contents(), "middle\n1234567891\u{fe0f}\u{20e3}");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        [b"\x1b[3;3R".to_vec()]
    );
    assert!(terminal.scroll(1));
    assert_eq!(terminal.contents(), "top\nmiddle\n123456789");
    assert!(terminal.scroll(-1));
    terminal.resize(12, 3);
    terminal.process(b"X");
    assert!(terminal.contents().ends_with("1234567891\u{fe0f}\u{20e3}X"));
}

#[test]
fn unicode_graphemes_wrap_growth_in_insert_mode_with_margins_and_style() {
    let mut terminal = TerminalModel::new(12, 3, 10);
    terminal.process(
        b"AAabcdefZZZZ\r\nBB012345YYYY\x1b[?69h\x1b[3;8s\x1b[1;8H\x1b[4h\x1b[31m\x1b[1\"q",
    );
    terminal.process(b"\x1b]8;;https://example.test/emoji\x07");
    terminal.process("♥\u{fe0f}".as_bytes());

    assert_eq!(terminal.contents(), "AAabcde ZZZZ\nBB♥\u{fe0f}0123YYYY");
    let snapshot = terminal.snapshot();
    let glyph = snapshot.lines[1]
        .runs
        .iter()
        .find(|run| run.column == 2)
        .unwrap();
    assert_eq!(
        (glyph.cells, glyph.style.foreground),
        (2, TerminalColor::Indexed(1))
    );
    assert_eq!(
        terminal.hyperlink_at_cell(1, 2),
        Some(("https://example.test/emoji".into(), 2, 4))
    );
    terminal.process(b"\x1b[2;4H\x1b[?1K");
    assert_eq!(terminal.selection_text(1, 2, 1, 3), "♥\u{fe0f}");
}

#[test]
fn unicode_graphemes_wrap_growth_in_the_alternate_screen_onto_a_sized_row() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"primary\x1b[?1049h\x1b[2;1H\x1b#6\x1b[1;1H");
    terminal.process("123456789♥\u{fe0f}X".as_bytes());
    assert_eq!(terminal.contents(), "123456789\n♥\u{fe0f}X");
    assert_eq!(terminal.selection_text(1, 1, 1, 1), "♥\u{fe0f}");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        [b"\x1b[2;4R".to_vec()]
    );
    terminal.process(b"\x1b[?1049l");
    assert_eq!(terminal.contents(), "primary");
}

#[test]
fn unicode_graphemes_keep_growth_at_the_edge_when_wrap_cannot_advance() {
    for (prefix, row) in [(b"\x1b[?7l".as_slice(), 0), (b"\x1b[1;2r\x1b[3;1H", 2)] {
        let mut terminal = TerminalModel::new(10, 3, 10);
        terminal.process(prefix);
        terminal.process("123456789♥\u{fe0f}".as_bytes());
        let frame = terminal.snapshot();
        assert_eq!((frame.cursor_row, frame.cursor_column), (row, 9));
        assert_eq!(frame.lines[row].runs.last().unwrap().cells, 1);
        assert_eq!(terminal.selection_text(row, 9, row, 9), "♥\u{fe0f}");
    }
}

#[test]
fn unicode_graphemes_keep_their_width_when_a_selector_requests_contraction() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process("♈\u{fe0e}X".as_bytes());

    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.lines[0].runs[0].text, "♈\u{fe0e}");
    assert_eq!(snapshot.lines[0].runs[0].cells, 2);
    assert_eq!(snapshot.cursor_column, 3);
    assert_eq!(terminal.contents(), "♈\u{fe0e}X");
    assert_eq!(terminal.selection_text(0, 0, 0, 0), "♈\u{fe0e}");
    assert_eq!(terminal.selection_text(0, 1, 0, 1), "♈\u{fe0e}");
}

#[test]
fn repeat_preceding_character_ignores_zero_width_suffixes_and_resets_at_controls() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("e\u{301}\x1b[2b".as_bytes());
    assert_eq!(terminal.contents(), "e\u{301}ee");
    assert_eq!(terminal.snapshot().cursor_column, 3);

    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("A\x1b[31m\x1b[2b".as_bytes());
    assert_eq!(terminal.contents(), "A");

    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("A\x07\x1b[2b".as_bytes());
    assert_eq!(terminal.contents(), "A");

    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("👩\u{200d}💻\x1b[2b".as_bytes());
    assert_eq!(terminal.contents(), "👩\u{200d}💻💻💻");
}

#[test]
fn unicode_graphemes_stop_at_control_and_grid_boundaries() {
    for control in ["\x1b[31m", "\x1b_ignore\x1b\\", "\x07", "\x1b[1;3H"] {
        let mut terminal = TerminalModel::new(20, 3, 10);
        terminal.process(format!("👩\u{200d}{control}💻").as_bytes());
        assert_eq!(terminal.snapshot().cursor_column, 4, "{control:?}");
    }

    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("👩\u{200d}".as_bytes());
    terminal.resize(18, 3);
    terminal.process("💻".as_bytes());
    assert_eq!(terminal.snapshot().cursor_column, 4);

    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("👩\u{200d}\x1b[?1049h💻".as_bytes());
    assert_eq!(terminal.contents(), "  💻");
    terminal.process("\x1b[?1049l👋🏽".as_bytes());
    assert_eq!(terminal.contents(), "👩\u{200d}👋🏽");
    assert_eq!(terminal.snapshot().cursor_column, 4);
}

#[test]
fn unicode_graphemes_bound_cell_suffixes_and_resume_printing() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(format!("e{}X", "\u{301}".repeat(200)).as_bytes());
    assert_eq!(
        terminal.selection_text(0, 0, 0, 0),
        format!("e{}", "\u{301}".repeat(63))
    );
    assert_eq!(terminal.selection_text(0, 1, 0, 1), "X");
    assert_eq!(terminal.snapshot().cursor_column, 2);
}

#[test]
fn unicode_graphemes_grow_in_insert_mode_and_erase_as_one_glyph() {
    let mut terminal = TerminalModel::new(12, 3, 10);
    terminal.process(b"ABCD\x1b[1;2H\x1b[4h\x1b[31m\x1b[1\"q");
    terminal.process("♥".as_bytes());
    terminal.snapshot();
    terminal.process("\u{fe0f}".as_bytes());
    assert_eq!(terminal.contents(), "A♥\u{fe0f}BCD");
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cursor_column, 3);
    assert_eq!(
        snapshot.lines[0].runs[1].style.foreground,
        TerminalColor::Indexed(1)
    );

    terminal.process(b"\x1b[1;3H\x1b[?1K");
    assert_eq!(terminal.selection_text(0, 2, 0, 2), "♥\u{fe0f}");
    terminal.process(b"\x1b[X");
    assert_eq!(terminal.contents(), "   BCD");
}

#[test]
fn unicode_graphemes_grow_within_margins_and_double_width_rows() {
    let mut terminal = TerminalModel::new(12, 3, 10);
    terminal.process(b"abcdefghOUT!\x1b[?69h\x1b[3;8s\x1b[1;7H");
    terminal.process("♥\u{fe0f}".as_bytes());
    assert_eq!(terminal.contents(), "abcdef♥\u{fe0f}OUT!");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        [b"\x1b[1;8R".to_vec()]
    );

    let mut terminal = TerminalModel::new(12, 3, 10);
    terminal.process("\x1b#61234♥\u{fe0f}".as_bytes());
    assert_eq!(terminal.contents(), "1234♥\u{fe0f}");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        [b"\x1b[1;6R".to_vec()]
    );
    terminal.process(b"X");
    assert_eq!(terminal.contents(), "1234♥\u{fe0f}\nX");
}

#[test]
fn unicode_sequences_preserve_grid_columns_and_source_text_through_reflow() {
    let samples = [
        ("A", 1),
        ("中\u{301}", 2),
        ("👩\u{200d}💻", 2),
        ("♥\u{fe0e}", 1),
        ("♥\u{fe0f}", 2),
        ("👋🏽", 2),
        ("🇨🇳", 2),
        ("1\u{fe0f}\u{20e3}", 2),
        ("·", 1),
        ("الع", 3),
        ("कि", 2),
        ("Z", 1),
    ];
    let mut terminal = TerminalModel::new(40, 4, 10);
    terminal.process(b"\x1b[4;1H");
    let mut text = String::new();
    let mut column = 0;
    for (sample, width) in samples {
        text.push_str(sample);
        for byte in sample.as_bytes() {
            terminal.process(std::slice::from_ref(byte));
        }
        column += width;
        assert_eq!(terminal.snapshot().cursor_column, column, "{sample:?}");
    }
    assert_eq!(terminal.selection_text(3, 0, 3, column - 1), text);

    for columns in [10, 11] {
        terminal.resize(columns, 4);
        let narrow = terminal.snapshot();
        let first_row = narrow
            .lines
            .iter()
            .position(|line| {
                line.runs
                    .first()
                    .is_some_and(|run| run.text.starts_with('A'))
            })
            .unwrap();
        assert!(narrow.cursor_row > first_row);
        let pending_wrap = terminal.term.grid().cursor.input_needs_wrap;
        assert_eq!(pending_wrap, columns == 11, "{columns} columns");
        let last_column = narrow.cursor_column - usize::from(!pending_wrap);
        assert_eq!(
            terminal.selection_text(first_row, 0, narrow.cursor_row, last_column),
            text,
            "{columns} columns"
        );
        terminal.resize(40, 4);
        let wide = terminal.snapshot();
        assert_eq!(wide.cursor_column, column, "{columns} columns");
        assert_eq!(
            terminal.selection_text(wide.cursor_row, 0, wide.cursor_row, column - 1),
            text,
            "{columns} columns"
        );
    }
}

#[test]
fn reflow_keeps_the_cursor_after_text_when_a_wide_cell_wraps() {
    let text = "123456789中Z";
    for (columns, narrow_cursor) in [(10, 3), (11, 1)] {
        let mut terminal = TerminalModel::new(40, 4, 10);
        terminal.process(b"\x1b[4;1H");
        terminal.process(text.as_bytes());
        assert_eq!(terminal.snapshot().cursor_column, 12);

        terminal.resize(columns, 4);
        let actual_narrow_cursor = terminal.snapshot().cursor_column;
        terminal.resize(40, 4);
        let wide = terminal.snapshot();
        assert_eq!(
            terminal.selection_text(wide.cursor_row, 0, wide.cursor_row, 11),
            text
        );
        terminal.process(b"!");
        assert_eq!(
            (
                actual_narrow_cursor,
                wide.cursor_column,
                terminal.contents().lines().last()
            ),
            (narrow_cursor, 12, Some("123456789中Z!")),
            "{columns} columns"
        );
    }
}

#[test]
fn reflow_keeps_the_write_position_at_a_full_row_after_a_wide_wrap() {
    let text = "123456789中12345678";
    let mut terminal = TerminalModel::new(40, 4, 10);
    terminal.process(b"\x1b[4;1H");
    terminal.process(text.as_bytes());
    terminal.resize(10, 4);
    let narrow = terminal.snapshot();
    assert_eq!(narrow.cursor_column, 9);
    assert!(terminal.term.grid().cursor.input_needs_wrap);

    terminal.process(b"!");
    assert_eq!(
        terminal.contents().lines().last(),
        Some("123456789中12345678!")
    );
    terminal.resize(40, 4);
    assert_eq!(terminal.snapshot().cursor_column, 20);
}

#[test]
fn reflow_counts_each_wide_wrap_after_scrolling_into_history() {
    let text = "123456789中1234567文Z";
    let mut terminal = TerminalModel::new(40, 3, 10);
    terminal.process(b"first\r\nsecond\r\n");
    terminal.process(text.as_bytes());
    terminal.resize(10, 3);
    assert_eq!(terminal.snapshot().cursor_column, 3);
    assert!(
        terminal.scroll(1),
        "reflow should leave history above the viewport"
    );
    terminal.scroll_to_bottom();

    terminal.resize(40, 3);
    let wide = terminal.snapshot();
    assert_eq!(wide.cursor_column, 21);
    assert_eq!(
        terminal.selection_text(wide.cursor_row, 0, wide.cursor_row, 20),
        text
    );
    terminal.process(b"!");
    assert_eq!(terminal.contents(), "first\nsecond\n123456789中1234567文Z!");
}

#[test]
fn deleting_a_cell_with_a_combining_mark_keeps_neighbor_cells_intact() {
    let mut terminal = TerminalModel::new(20, 4, 10);
    terminal.process("Ae\u{301}中B".as_bytes());
    assert_eq!(terminal.selection_text(0, 1, 0, 1), "e\u{301}");
    terminal.process(b"\x1b[1;2H\x1b[P");
    assert_eq!(terminal.selection_text(0, 0, 0, 3), "A中B");
    assert_eq!(terminal.snapshot().cursor_column, 1);
}
