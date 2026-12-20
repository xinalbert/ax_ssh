//! Terminal model regression tests.

use base64::Engine as _;

use super::*;

mod bidi;
mod protocol_base;
mod protocol_columns;
mod protocol_core;
mod protocol_graphics;
mod protocol_keyboard;
mod protocol_line_size;
mod protocol_margins;
mod protocol_osc_extensions;
mod protocol_private_modes;
mod protocol_protection;
mod protocol_rectangles;
mod protocol_vt52;
mod shell;

#[test]
fn parses_colored_output_and_carriage_return_updates() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b[32mready\x1b[0m\rbusy\r\nnext");
    let snapshot = terminal.snapshot();

    assert_eq!(terminal.contents(), "busyy\nnext");
    assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (1, 4));
    assert_eq!(snapshot.lines[0].runs.len(), 2);
    assert_eq!(snapshot.lines[0].runs[0].text, "busy");
    assert_eq!(snapshot.lines[0].runs[0].column, 0);
    assert_eq!(
        snapshot.lines[0].runs[1].style.foreground,
        TerminalColor::Indexed(2)
    );
}

#[test]
fn utf8_continuations_preserve_following_text_controls_and_replies() {
    for (input, expected, expected_reply) in [
        ("¢A中😀z\x1b[6n", "¢A中😀z", b"\x1b[1;8R".as_slice()),
        ("A\u{009b}\x1b[b\x1b[6n", "A", b"\x1b[1;2R"),
        ("¢A\u{008d}B\x1b[6n", "¢AB", b"\x1b[1;4R"),
    ] {
        let bytes = input.as_bytes();
        for split in 0..=bytes.len() {
            let mut terminal = TerminalModel::new(20, 3, 10);
            let mut replies = terminal.process_with_responses(&bytes[..split]);
            replies.extend(terminal.process_with_responses(&bytes[split..]));
            assert_eq!(terminal.contents(), expected, "{input:?} split {split}");
            assert_eq!(replies, [expected_reply], "{input:?} split {split}");
        }
        let mut terminal = TerminalModel::new(20, 3, 10);
        let replies: Vec<_> = bytes
            .iter()
            .flat_map(|byte| terminal.process_with_responses(std::slice::from_ref(byte)))
            .collect();
        assert_eq!(terminal.contents(), expected, "{input:?} byte by byte");
        assert_eq!(replies, [expected_reply]);
    }
}

#[test]
fn invalid_sgr_colors_consume_their_own_components() {
    for color in [38, 48, 58] {
        for invalid in [
            "2;999;0;7",
            "2;0;999;7",
            "2;0;7;999",
            "5;999",
            "2;999",
            "2;1:2;0;7",
        ] {
            for trailing in ["", ";3"] {
                if invalid == "2;999" && !trailing.is_empty() {
                    continue;
                }
                let sequence = format!("\x1b[{color};{invalid}{trailing}m");
                for split in 0..=sequence.len() {
                    let mut terminal = TerminalModel::new(20, 3, 10);
                    terminal.process(b"\x1b[1;31;44;4;58;5;6mA");
                    let mut expected = terminal.snapshot().lines[0].runs[0].style;
                    expected.italic = !trailing.is_empty();
                    terminal.process(&sequence.as_bytes()[..split]);
                    terminal.process(&sequence.as_bytes()[split..]);
                    terminal.process(b"B");
                    let snapshot = terminal.snapshot();
                    assert_eq!(
                        snapshot.lines[0].runs.last().unwrap().style,
                        expected,
                        "{sequence:?} split {split}",
                    );
                }
            }
        }
    }
}

#[test]
fn synchronized_output_answers_live_queries_before_combined_reset() {
    let reset = b"\x1b[?25;2026l";
    for split in 0..=reset.len() {
        let mut terminal = TerminalModel::new(20, 3, 10);
        assert_eq!(
            terminal.process_with_responses(b"\x1b[?25;2026hABC\x1b[6n\x1b[?2026$p"),
            [b"\x1b[1;4R".as_slice(), b"\x1b[?2026;1$y"],
        );
        assert!(terminal.synchronized_output_remaining().is_some());
        assert_eq!(terminal.contents(), "ABC");
        terminal.process(&reset[..split]);
        terminal.process(&reset[split..]);
        assert!(terminal.synchronized_output_remaining().is_none());
        assert!(!terminal.cursor_visibility_requested());
        assert_eq!(
            terminal.process_with_responses(b"\x1b[?2026$p"),
            [b"\x1b[?2026;2$y"],
        );
    }
}

#[test]
fn captures_standard_title_reset_and_bell_events() {
    let mut terminal = TerminalModel::new(80, 3, 10);
    terminal.process(b"\x1b]0;build\x07\x07");
    assert_eq!(terminal.take_title_update(), Some(Some("build".to_owned())));
    assert!(terminal.take_bell());
    assert!(!terminal.take_bell());

    let mut reset_terminal = TerminalModel::new(80, 3, 10);
    reset_terminal.process(b"\x1b[22t\x1b]2;run\x07\x1b[23t");
    assert_eq!(reset_terminal.take_title_update(), Some(None));
}

#[test]
fn osc52_clipboard_is_disabled_by_default() {
    let mut terminal = TerminalModel::new(80, 3, 10);
    terminal.process(b"\x1b]52;c;SGVsbG8=\x07");

    assert_eq!(terminal.take_clipboard_store(), None);
}

#[test]
fn osc52_clipboard_reads_are_disabled_by_default() {
    let mut terminal = TerminalModel::new(80, 3, 10);
    terminal.process(b"\x1b]52;c;?\x07");

    assert!(terminal.take_clipboard_load().is_none());
}

#[test]
fn osc52_clipboard_accepts_default_reads_but_rejects_selection_reads() {
    let mut terminal = TerminalModel::new_with_osc52_clipboard(80, 3, 10, true);
    terminal.process(b"\x1b]52;p;?\x07\x1b]52;s;?\x07\x1b]52;c;?\x07");

    let formatter = terminal
        .take_clipboard_load()
        .expect("default clipboard read should be pending");
    assert_eq!(formatter("Hello"), "\x1b]52;c;SGVsbG8=\x07");
    assert!(terminal.take_clipboard_load().is_none());
}

#[test]
fn osc52_clipboard_accepts_bounded_default_clipboard_writes_only() {
    let mut terminal = TerminalModel::new_with_osc52_clipboard(80, 3, 10, true);
    terminal.process(b"\x1b]52;p;SGVsbG8=\x07\x1b]52;c;SGVsbG8=\x07");

    assert_eq!(terminal.take_clipboard_store().as_deref(), Some("Hello"));
    assert_eq!(terminal.take_clipboard_store(), None);

    let maximum = "x".repeat(MAX_OSC52_CLIPBOARD_BYTES);
    let encoded = base64::engine::general_purpose::STANDARD.encode(&maximum);
    terminal.process(format!("\x1b]52;c;{encoded}\x1b\\").as_bytes());
    assert_eq!(terminal.take_clipboard_store(), Some(maximum));

    let oversized =
        base64::engine::general_purpose::STANDARD.encode("x".repeat(MAX_OSC52_CLIPBOARD_BYTES + 1));
    let sequence = format!("\x1b]52;c;{oversized}\x07");
    terminal.process(sequence.as_bytes());
    assert_eq!(terminal.take_clipboard_store(), None);
}

#[test]
fn bounds_utf8_title_at_character_boundaries() {
    assert_eq!(bound_utf8("a😀".to_owned(), 2), "a");
    assert_eq!(bound_utf8("你好".to_owned(), 4), "你");
}

#[test]
fn captures_bounded_osc8_web_hyperlink_spans() {
    let mut terminal = TerminalModel::new(80, 3, 10);
    terminal.process(b"\x1b]8;;https://example.test/a\x07link\x1b]8;;\x07");
    let snapshot = terminal.snapshot();
    assert_eq!(
        snapshot.lines[0].runs[0].hyperlink.as_deref(),
        Some("https://example.test/a")
    );
    assert_eq!(
        terminal.hyperlink_at_cell(0, 1),
        Some(("https://example.test/a".to_owned(), 0, 4,))
    );
}

#[test]
fn cursor_visibility_does_not_hold_output_frames() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    assert!(terminal.cursor_visibility_requested());
    terminal.process(b"before");
    terminal.process(b"\x1b[?25l\rafter");

    assert!(terminal.synchronized_output_remaining().is_none());
    assert!(!terminal.cursor_visibility_requested());
    assert!(!terminal.snapshot().cursor_visible);
    assert!(terminal.contents().starts_with("after"));
    terminal.process(b"\x1b[?25h");
    assert!(terminal.cursor_visibility_requested());
}

#[test]
fn synchronized_output_parses_grid_and_protocol_effects_without_replay() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(b"before\x1b[?2026h\x1b[2J\x1b[Hafter\x1b]2;current\x07\x07");
    assert!(terminal.synchronized_output_remaining().is_some());
    assert_eq!(terminal.contents(), "after");
    assert_eq!(terminal.take_title_update(), Some(Some("current".into())));
    assert!(terminal.take_bell());

    terminal.process(b"\x1b[?2026l");
    assert!(terminal.synchronized_output_remaining().is_none());
    assert_eq!(terminal.contents(), "after");
    assert_eq!(terminal.take_title_update(), None);
    assert!(!terminal.take_bell());
}

#[test]
fn synchronized_output_repeated_begin_does_not_extend_the_hold() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(b"\x1b[?2026hfirst");
    let deadline = terminal.processor.sync_timeout().sync_timeout().unwrap();
    terminal.process(b"\x1b[?2026hsecond");
    assert_eq!(
        terminal.processor.sync_timeout().sync_timeout(),
        Some(deadline)
    );
    assert_eq!(terminal.contents(), "firstsecond");
    terminal.process(b"\x1b[?2026l");
    assert!(terminal.synchronized_output_remaining().is_none());

    terminal.process(b"\x1b[?2026hthird");
    assert!(terminal.processor.sync_timeout().sync_timeout().unwrap() >= deadline);
    assert_eq!(terminal.contents(), "firstsecondthird");
    terminal.process(b"\x1bc");
    assert!(terminal.synchronized_output_remaining().is_none());
    assert!(terminal.contents().is_empty());
}

#[test]
fn synchronized_output_capability_reply_survives_every_query_split() {
    let query = b"\x1b[?2026$p";
    for split in 0..=query.len() {
        let mut terminal = TerminalModel::new(20, 3, 10);
        let mut replies = terminal.process_with_responses(&query[..split]);
        replies.extend(terminal.process_with_responses(&query[split..]));
        assert_eq!(replies, vec![b"\x1b[?2026;2$y".to_vec()], "split {split}");
    }
}

#[test]
fn reports_fractional_grid_pixels_after_measured_layout_and_pixel_only_resize() {
    let mut terminal = TerminalModel::new(100, 24, 10);

    assert!(terminal.process_with_responses(b"\x1b[14t").is_empty());
    assert_eq!(
        terminal.set_grid_metrics(
            TerminalGridMetrics::from_physical_cells(100, 24, 9.4, 18.6).unwrap()
        ),
        vec![b"\x1b[4;446;940t".to_vec()]
    );
    let resized = TerminalGridMetrics::from_physical_cells(100, 24, 9.25, 18.75).unwrap();
    assert!(terminal.set_grid_metrics(resized).is_empty());
    assert_eq!(
        terminal.process_with_responses(b"\x1b[14t\x1b[16t\x1b[18t"),
        vec![
            b"\x1b[4;450;925t".to_vec(),
            b"\x1b[6;19;9t".to_vec(),
            b"\x1b[8;24;100t".to_vec()
        ]
    );
}

#[test]
fn reports_text_area_characters_without_waiting_for_layout_metrics() {
    let mut terminal = TerminalModel::new(80, 24, 10);

    assert_eq!(
        terminal.process_with_responses(b"\x1b[18t"),
        vec![b"\x1b[8;24;80t".to_vec()]
    );
}

#[test]
fn reports_cell_pixels_after_measured_layout() {
    let mut terminal = TerminalModel::new(80, 24, 10);

    assert!(terminal.process_with_responses(b"\x1b[1").is_empty());
    assert!(terminal.process_with_responses(b"6t").is_empty());
    assert_eq!(
        terminal
            .set_grid_metrics(TerminalGridMetrics::from_physical_cells(80, 24, 9.4, 18.6).unwrap()),
        vec![b"\x1b[6;19;9t".to_vec()]
    );
    assert_eq!(
        terminal.process_with_responses(b"\x1b[16t"),
        vec![b"\x1b[6;19;9t".to_vec()]
    );
}

#[test]
fn does_not_fabricate_window_or_screen_geometry_queries() {
    let mut terminal = TerminalModel::new(80, 24, 10);

    assert!(
        terminal
            .process_with_responses(b"\x1b[13t\x1b[15t\x1b[19t")
            .is_empty()
    );
}

#[test]
fn reports_the_standard_default_foreground_color() {
    let mut terminal = TerminalModel::new(80, 24, 10);

    assert_eq!(
        terminal.process_with_responses(b"\x1b]10;?\x07"),
        vec![b"\x1b]10;rgb:e5e5/e5e5/e5e5\x07".to_vec()]
    );
}

#[test]
fn color_queries_use_the_configured_palette_until_osc_overrides_them() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    let mut palette = TerminalQueryPalette {
        foreground: TerminalQueryColor {
            red: 1,
            green: 2,
            blue: 3,
        },
        ..TerminalQueryPalette::default()
    };
    palette.ansi[1] = TerminalQueryColor {
        red: 4,
        green: 5,
        blue: 6,
    };
    terminal.set_query_palette(palette);

    assert_eq!(
        terminal.process_with_responses(b"\x1b]10;?\x07\x1b]4;1;?\x07"),
        vec![
            b"\x1b]10;rgb:0101/0202/0303\x07".to_vec(),
            b"\x1b]4;1;rgb:0404/0505/0606\x07".to_vec(),
        ]
    );

    terminal.process(b"\x1b]10;#123456\x07");
    assert_eq!(
        terminal.process_with_responses(b"\x1b]10;?\x07"),
        vec![b"\x1b]10;rgb:1212/3434/5656\x07".to_vec()]
    );
}

#[test]
fn snapshots_apply_terminal_local_osc_colors_to_cells_background_and_cursor() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b]10;#123456\x07\x1b]11;#654321\x07\x1b]12;#abcdef\x07text");
    let snapshot = terminal.snapshot();

    assert_eq!(
        snapshot.lines[0].runs[0].style.foreground,
        TerminalColor::Rgb {
            red: 0x12,
            green: 0x34,
            blue: 0x56,
        }
    );
    assert_eq!(
        snapshot.cursor_color,
        TerminalColor::Rgb {
            red: 0xab,
            green: 0xcd,
            blue: 0xef,
        }
    );
    assert_eq!(
        snapshot.background_color,
        TerminalColor::Rgb {
            red: 0x65,
            green: 0x43,
            blue: 0x21,
        }
    );
}

#[test]
fn snapshots_preserve_cursor_shape_blinking_and_hidden_text_attributes() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b[6 q\x1b[?12h\x1b[4:2;8msecret");
    let snapshot = terminal.snapshot();

    assert_eq!(snapshot.cursor_shape, TerminalCursorShape::Beam);
    assert!(snapshot.cursor_blinking);
    assert_eq!(
        snapshot.lines[0].runs[0].style.underline_style,
        TerminalUnderlineStyle::Double
    );
    assert!(snapshot.lines[0].runs[0].style.hidden);
}

#[test]
fn snapshots_preserve_extended_underline_variants() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b[4:3mA\x1b[4:4mB\x1b[4:5mC");
    let styles = terminal.snapshot().lines[0]
        .runs
        .iter()
        .map(|run| run.style.underline_style)
        .collect::<Vec<_>>();

    assert_eq!(
        styles,
        vec![
            TerminalUnderlineStyle::Curly,
            TerminalUnderlineStyle::Dotted,
            TerminalUnderlineStyle::Dashed,
        ]
    );
}

#[test]
fn snapshots_reuse_undamaged_visible_line_identities() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(b"first\r\nsecond");
    let first = terminal.snapshot();
    let second = terminal.snapshot();

    assert!(
        first
            .lines
            .iter()
            .zip(&second.lines)
            .all(|(first, second)| Arc::ptr_eq(first, second))
    );

    terminal.process(b"\rupdated");
    let updated = terminal.snapshot();
    assert!(Arc::ptr_eq(&second.lines[0], &updated.lines[0]));
    assert!(!Arc::ptr_eq(&second.lines[1], &updated.lines[1]));
    assert!(Arc::ptr_eq(&second.lines[2], &updated.lines[2]));
}

#[test]
fn snapshots_report_only_changed_rows_for_partial_damage() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(b"first\r\nsecond");
    let first = terminal.snapshot();
    assert!(first.full_refresh);
    assert_eq!(first.dirty_rows, vec![0, 1, 2]);

    let idle = terminal.snapshot();
    assert!(!idle.full_refresh);
    assert!(idle.dirty_rows.is_empty());

    terminal.process(b"\x1b[3;1Hthird");
    let changed = terminal.snapshot();
    assert!(!changed.full_refresh);
    assert_eq!(changed.dirty_rows, vec![2]);
}

#[test]
fn snapshots_mark_full_damage_after_viewport_shift() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(b"one\r\ntwo\r\nthree\r\nfour");
    let _ = terminal.snapshot();

    assert!(terminal.scroll(1));
    let history = terminal.snapshot();
    assert!(history.full_refresh);
    assert_eq!(history.dirty_rows.len(), history.lines.len());
}

#[test]
fn snapshots_rebuild_rows_when_the_visible_scrollback_offset_changes() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"one\r\ntwo\r\nthree\r\nfour");
    let live = terminal.snapshot();
    assert_eq!(snapshot_line_text(&live, 0), "two");
    assert_eq!(snapshot_line_text(&live, 2), "four");

    assert!(terminal.scroll(1));
    let history = terminal.snapshot();
    assert_eq!(snapshot_line_text(&history, 0), "one");
    assert_eq!(snapshot_line_text(&history, 2), "three");
    assert!(
        live.lines
            .iter()
            .zip(&history.lines)
            .all(|(live, history)| !Arc::ptr_eq(live, history))
    );
}

#[test]
fn sgr_color_state_persists_until_explicit_reset_across_output_chunks() {
    let mut terminal = TerminalModel::new(80, 3, 10);
    terminal.process(b"\x1b[38;2;230;190;70mcolored");
    terminal.process(b" plain");
    let snapshot = terminal.snapshot();
    let runs = &snapshot.lines[0].runs;
    assert_eq!(runs.len(), 1);
    assert_eq!(
        runs[0].style.foreground,
        TerminalColor::Rgb {
            red: 230,
            green: 190,
            blue: 70,
        }
    );

    terminal.process(b"\x1b[39m reset");
    let snapshot = terminal.snapshot();
    let runs = &snapshot.lines[0].runs;
    assert_eq!(runs[1].style.foreground, TerminalColor::Default);
}

#[test]
fn parses_standard_extended_truecolor_and_attributes() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b[1;3;4;31mred\x1b[22;23;24;38;5;208mindex\x1b[48;2;1;2;3;7mflip");
    let runs = terminal.snapshot().lines[0].runs.clone();

    assert_eq!(runs.len(), 3);
    assert!(runs[0].style.bold);
    assert!(runs[0].style.italic);
    assert!(runs[0].style.underline);
    assert_eq!(runs[0].style.foreground, TerminalColor::Indexed(1));
    assert_eq!(runs[1].style.foreground, TerminalColor::Indexed(208));
    assert!(!runs[1].style.bold);
    assert_eq!(
        runs[2].style.background,
        TerminalColor::Rgb {
            red: 1,
            green: 2,
            blue: 3,
        }
    );
    assert!(runs[2].style.inverse);
}

#[test]
fn snapshots_preserve_the_sgr_underline_color() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b[4:3;58:2::1:2:3munderlined");
    let style = terminal.snapshot().lines[0].runs[0].style;

    assert_eq!(style.underline_style, TerminalUnderlineStyle::Curly);
    assert_eq!(
        style.underline_color,
        Some(TerminalColor::Rgb {
            red: 1,
            green: 2,
            blue: 3,
        })
    );
}

#[test]
fn terminal_protocol_queries_return_bounded_transport_responses() {
    let mut terminal = TerminalModel::new(80, 24, 10);

    assert_eq!(
        terminal.process_with_responses(b"\x1b[c"),
        vec![b"\x1b[?6c".to_vec()]
    );

    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n"),
        vec![b"\x1b[1;1R".to_vec()]
    );

    let repeated_query = b"\x1b[5n".repeat(PROTOCOL_RESPONSE_CAPACITY + 4);
    let responses = terminal.process_with_responses(&repeated_query);
    assert_eq!(responses.len(), PROTOCOL_RESPONSE_CAPACITY);
    assert!(responses.iter().all(|response| response == b"\x1b[0n"));
    assert_eq!(
        terminal.process_with_responses(b"\x1b[5n"),
        vec![b"\x1b[0n".to_vec()]
    );
}

#[test]
fn wide_characters_occupy_two_grid_cells() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process("A中B".as_bytes());
    let snapshot = terminal.snapshot();

    assert_eq!(terminal.contents(), "A中B");
    assert_eq!(snapshot.lines[0].runs.len(), 3);
    assert_eq!(snapshot.lines[0].runs[1].text, "中");
    assert_eq!(snapshot.lines[0].runs[1].column, 1);
    assert_eq!(snapshot.lines[0].runs[1].cells, 2);
    assert_eq!(snapshot.lines[0].runs[2].column, 3);
    assert_eq!(snapshot.cursor_column, 4);
}

#[test]
fn adjacent_wide_characters_keep_two_cell_columns_across_output_chunks() {
    let text = "下载的时候现场生成";
    let bytes = text.as_bytes();

    // Feed the same UTF-8 stream at every byte boundary. A PTY read may split
    // both a Unicode scalar and an ANSI sequence; the terminal parser must
    // retain the stream state and must not invent a spacer cell between CJK
    // characters.
    for split in 0..=bytes.len() {
        let mut terminal = TerminalModel::new(80, 3, 10);
        terminal.process(&bytes[..split]);
        terminal.process(&bytes[split..]);

        let snapshot = terminal.snapshot();
        assert_eq!(terminal.contents(), text, "split {split}");
        let runs = &snapshot.lines[0].runs;
        assert_eq!(runs.len(), text.chars().count(), "split {split}");
        for (index, (run, character)) in runs.iter().zip(text.chars()).enumerate() {
            assert_eq!(
                run.text,
                character.to_string(),
                "split {split}, index {index}"
            );
            assert_eq!(run.column, index * 2, "split {split}, index {index}");
            assert_eq!(run.cells, 2, "split {split}, index {index}");
        }
        assert_eq!(snapshot.cursor_column, text.chars().count() * 2);
    }
}

#[test]
fn tab_indentation_renders_as_spaces_without_changing_copy_or_cell_columns() {
    let mut terminal = TerminalModel::new(80, 3, 10);
    terminal.process(b"\tmodified: src/main.rs");
    let snapshot = terminal.snapshot();

    assert!(
        snapshot.lines[0]
            .runs
            .iter()
            .all(|run| !run.text.contains('\t'))
    );
    assert!(
        snapshot.lines[0].runs[0]
            .text
            .starts_with("        modified: src/main.rs")
    );
    assert_eq!(snapshot.lines[0].runs[0].column, 0);
    assert_eq!(snapshot.lines[0].runs[0].cells, 80);
    assert_eq!(snapshot.cursor_column, 29);
    assert!(terminal.contents().starts_with('\t'));
    assert_eq!(terminal.selection_text(0, 0, 0, 0), "\t");

    terminal.process(b"\r");
    assert_eq!(terminal.snapshot().cursor_text, " ");
}

#[test]
fn cursor_on_a_wide_cell_uses_its_leading_column_and_width() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("中\x1b[1G".as_bytes());
    let leading = terminal.snapshot();
    assert_eq!(leading.cursor_column, 0);
    assert_eq!(leading.cursor_cells, 2);
    assert_eq!(leading.cursor_text, "中");

    terminal.process(b"\x1b[2G");
    let spacer = terminal.snapshot();
    assert_eq!(spacer.cursor_column, 0);
    assert_eq!(spacer.cursor_cells, 2);
    assert_eq!(spacer.cursor_text, "中");
}

#[test]
fn box_drawing_runs_batch_without_crossing_ascii_or_wide_cells() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process("A┌─┐B中C".as_bytes());
    let runs = terminal.snapshot().lines[0].runs.clone();

    assert_eq!(runs.len(), 5);
    assert_eq!(
        runs[..4]
            .iter()
            .map(|run| run.text.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "┌─┐", "B", "中"]
    );
    assert!(runs[4].text.starts_with('C'));
    assert_eq!(
        runs.iter().map(|run| run.column).collect::<Vec<_>>(),
        vec![0, 1, 4, 5, 7]
    );
    assert_eq!(runs[1].cells, 3);
    assert_eq!(runs[3].cells, 2);
}

#[test]
fn visible_row_target_text_preserves_cell_columns_after_wide_characters() {
    let mut terminal = TerminalModel::new(80, 3, 10);
    terminal.process("\u{4e2d} https://example.test".as_bytes());

    assert_eq!(
        terminal.visible_row_text_at_cell(0, 3),
        Some(("\u{4e2d} https://example.test".to_owned(), 2))
    );
    assert_eq!(terminal.visible_row_text_at_cell(0, 1), None);
}

#[test]
fn visible_row_cell_span_maps_target_characters_after_a_wide_prefix() {
    let mut terminal = TerminalModel::new(80, 3, 10);
    terminal.process("中 https://example.test".as_bytes());

    assert_eq!(
        terminal.visible_row_cell_span_for_characters(0, 2, 22),
        Some((3, 23))
    );
}

#[test]
fn terminal_grid_clamps_to_the_small_screen_floor() {
    let mut terminal = TerminalModel::new(1, 1, 10);
    let snapshot = terminal.snapshot();
    assert_eq!(
        (snapshot.max_columns, snapshot.lines.len()),
        (
            usize::from(axssh_core::terminal_dimensions::MIN_TERMINAL_COLUMNS),
            usize::from(axssh_core::terminal_dimensions::MIN_TERMINAL_ROWS),
        )
    );

    terminal.resize(0, 0);
    let snapshot = terminal.snapshot();
    assert_eq!(
        (snapshot.max_columns, snapshot.lines.len()),
        (
            usize::from(axssh_core::terminal_dimensions::MIN_TERMINAL_COLUMNS),
            usize::from(axssh_core::terminal_dimensions::MIN_TERMINAL_ROWS),
        )
    );
}

#[test]
fn growing_a_primary_terminal_without_scrollback_keeps_content_at_the_top() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"one\r\ntwo\r\nthree");
    assert_eq!(terminal.snapshot().cursor_row, 2);

    terminal.resize(10, 5);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cursor_row, 2);
    assert_eq!(snapshot_line_text(&snapshot, 0), "one");
    assert_eq!(snapshot_line_text(&snapshot, 1), "two");
    assert_eq!(snapshot_line_text(&snapshot, 2), "three");
    assert_eq!(snapshot_line_text(&snapshot, 3), "");
    assert_eq!(snapshot_line_text(&snapshot, 4), "");

    terminal.process(b"!");
    assert_eq!(snapshot_line_text(&terminal.snapshot(), 2), "three!");
}

#[test]
fn growing_a_primary_terminal_away_from_the_bottom_keeps_its_cursor_row() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"one\r\ntwo");
    assert_eq!(terminal.snapshot().cursor_row, 1);

    terminal.resize(10, 5);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cursor_row, 1);
    assert_eq!(snapshot_line_text(&snapshot, 0), "one");
    assert_eq!(snapshot_line_text(&snapshot, 1), "two");
}

#[test]
fn growing_an_alternate_terminal_keeps_standard_resize_behavior() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"\x1b[?1049hone\r\ntwo\r\nthree");
    assert_eq!(terminal.snapshot().cursor_row, 2);

    terminal.resize(10, 5);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cursor_row, 2);
    assert_eq!(snapshot_line_text(&snapshot, 0), "one");
    assert_eq!(snapshot_line_text(&snapshot, 2), "three");
}

#[test]
fn growing_a_live_terminal_restores_recent_scrollback_above_the_viewport() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"one\r\ntwo\r\nthree\r\nfour");

    terminal.resize(10, 4);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cursor_row, 3);
    assert_eq!(snapshot_line_text(&snapshot, 0), "one");
    assert_eq!(snapshot_line_text(&snapshot, 1), "two");
    assert_eq!(snapshot_line_text(&snapshot, 3), "four");
}

#[test]
fn repeated_primary_terminal_resizes_do_not_create_top_blank_rows() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"one\r\ntwo\r\nthree");

    terminal.resize(10, 5);
    terminal.resize(10, 3);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cursor_row, 2);
    assert_eq!(snapshot_line_text(&snapshot, 0), "one");
    assert_eq!(snapshot_line_text(&snapshot, 1), "two");
    assert_eq!(snapshot_line_text(&snapshot, 2), "three");

    terminal.resize(10, 5);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cursor_row, 2);
    assert_eq!(snapshot_line_text(&snapshot, 0), "one");
    assert_eq!(snapshot_line_text(&snapshot, 1), "two");
    assert_eq!(snapshot_line_text(&snapshot, 2), "three");
    assert_eq!(snapshot_line_text(&snapshot, 3), "");
    assert_eq!(snapshot_line_text(&snapshot, 4), "");
}

#[test]
fn growing_while_viewing_scrollback_keeps_the_standard_cursor_position() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"one\r\ntwo\r\nthree\r\nfour");
    assert!(terminal.scroll(1));

    terminal.resize(10, 5);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cursor_row, 3);
    assert_eq!(snapshot_line_text(&snapshot, 0), "one");
    assert_eq!(snapshot_line_text(&snapshot, 3), "four");
}

#[test]
fn narrowing_and_widening_a_primary_terminal_reflows_soft_wrapped_content() {
    let mut terminal = TerminalModel::new(20, 5, 20);
    terminal.process(b"\x1b[5;1H0123456789abcdefghij");

    terminal.resize(10, 5);
    let narrow = terminal.snapshot();
    assert_eq!(narrow.cursor_row, 4);
    assert_eq!(snapshot_line_text(&narrow, 3), "0123456789");
    assert_eq!(snapshot_line_text(&narrow, 4), "abcdefghij");

    terminal.resize(20, 5);
    let wide = terminal.snapshot();
    assert_eq!(wide.cursor_row, 4);
    assert_eq!(snapshot_line_text(&wide, 4), "0123456789abcdefghij");
}

#[test]
fn primary_reflow_preserves_hard_breaks_and_wide_characters() {
    let mut terminal = TerminalModel::new(20, 5, 20);
    terminal.process("first中line\r\nsecond中line".as_bytes());

    terminal.resize(10, 5);
    terminal.resize(20, 5);

    assert_eq!(terminal.contents(), "first中line\nsecond中line");
}

#[test]
fn workspace_text_roundtrip_restores_hard_break_columns() {
    let mut terminal = TerminalModel::new(20, 5, 20);
    terminal.process(b"first\r\nsecond");

    let text = terminal.contents();
    let restored = TerminalModel::from_text(&text, 20, 5, 20);

    assert_eq!(text, "first\nsecond");
    assert_eq!(restored.contents(), text);
}

#[test]
fn workspace_text_roundtrip_preserves_a_hard_break_after_a_full_row() {
    let mut terminal = TerminalModel::new(20, 5, 20);
    terminal.process(b"0123456789abcdefghij\r\nsecond");

    let text = terminal.contents();
    assert_eq!(text, "0123456789abcdefghij\nsecond");

    let mut restored = TerminalModel::from_text(&text, 20, 5, 20);
    let snapshot = restored.snapshot();
    assert_eq!(snapshot_line_text(&snapshot, 0), "0123456789abcdefghij");
    assert_eq!(snapshot_line_text(&snapshot, 1), "second");
}

#[test]
fn workspace_restore_reflows_soft_wraps_without_losing_hard_breaks() {
    let mut terminal = TerminalModel::new(20, 5, 20);
    terminal.process(b"0123456789abcdefghijXYZ\r\nsecond");

    let text = terminal.contents();
    let mut restored = TerminalModel::from_text(&text, 10, 5, 20);
    let narrow = restored.snapshot();
    assert_eq!(snapshot_line_text(&narrow, 0), "0123456789");
    assert_eq!(snapshot_line_text(&narrow, 1), "abcdefghij");
    assert_eq!(snapshot_line_text(&narrow, 2), "XYZ");
    assert_eq!(snapshot_line_text(&narrow, 3), "second");

    restored.resize(20, 5);
    let wide = restored.snapshot();
    assert_eq!(snapshot_line_text(&wide, 0), "0123456789abcdefghij");
    assert_eq!(snapshot_line_text(&wide, 1), "XYZ");
    assert_eq!(snapshot_line_text(&wide, 2), "second");
}

#[test]
fn alternate_screen_resize_does_not_reflow_existing_rows() {
    let mut terminal = TerminalModel::new(20, 5, 20);
    terminal.process(b"\x1b[?1049h0123456789abcdefghij");

    terminal.resize(10, 5);
    terminal.resize(20, 5);

    assert_ne!(terminal.contents(), "0123456789abcdefghij");
}

#[test]
fn repeated_resize_preserves_hard_break_columns() {
    let mut terminal = TerminalModel::new(80, 24, 100);
    terminal.process(
        b"2026-08-13 21:33:54\r\n$:\r\nzhushixin@compute-0-0 :\r\n~\r\n2026-08-13 21:33:54\r\n$:\r\nzhushixin@compute-0-0 :\r\n~\r\n",
    );
    for (columns, rows) in [(160, 40), (200, 50), (120, 30), (180, 45), (80, 24)] {
        terminal.resize(columns, rows);
        let snapshot = terminal.snapshot();
        let occupied_columns = snapshot
            .lines
            .iter()
            .filter_map(|line| line.runs.first())
            .map(|run| run.column)
            .collect::<Vec<_>>();
        assert_eq!(occupied_columns, vec![0; 8], "resize {columns}x{rows}");
    }
}

fn snapshot_line_text(snapshot: &TerminalSnapshot, row: usize) -> String {
    let text = snapshot.lines[row]
        .runs
        .iter()
        .map(|run| run.text.as_str())
        .collect::<String>();
    text.trim_end().to_owned()
}

#[test]
fn cursor_visibility_and_cell_text_follow_terminal_state() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"prompt\x1b[2D");
    let snapshot = terminal.snapshot();
    assert!(snapshot.cursor_visible);
    assert_eq!(snapshot.cursor_text, "p");

    terminal.process(b"\x1b[?25l");
    assert!(!terminal.snapshot().cursor_visible);
}

#[test]
fn tracks_application_cursor_mode() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    assert!(!terminal.application_cursor());

    terminal.process(b"\x1b[?1h");
    assert!(terminal.application_cursor());

    terminal.process(b"\x1b[?1l");
    assert!(!terminal.application_cursor());
}

#[test]
fn encodes_sgr_click_release_wheel_drag_and_modifiers() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b[?1000h\x1b[?1006h");
    assert_eq!(
        terminal.encode_mouse_event(TerminalMouseEvent {
            kind: TerminalMouseEventKind::Press,
            button: TerminalMouseButton::Left,
            column: 2,
            row: 3,
            modifiers: TerminalMouseModifiers {
                shift: true,
                alt: false,
                control: true
            },
        }),
        Some(b"\x1b[<20;3;4M".to_vec())
    );
    assert_eq!(
        terminal.encode_mouse_event(TerminalMouseEvent {
            kind: TerminalMouseEventKind::Release,
            button: TerminalMouseButton::Left,
            column: 2,
            row: 3,
            modifiers: TerminalMouseModifiers {
                shift: true,
                alt: true,
                control: true,
            },
        }),
        Some(b"\x1b[<28;3;4m".to_vec())
    );
    assert_eq!(
        terminal.encode_mouse_event(TerminalMouseEvent {
            kind: TerminalMouseEventKind::Press,
            button: TerminalMouseButton::WheelDown,
            column: 0,
            row: 0,
            modifiers: TerminalMouseModifiers::default(),
        }),
        Some(b"\x1b[<65;1;1M".to_vec())
    );
}

#[test]
fn encodes_utf8_mouse_coordinates_beyond_x10_limits() {
    let mut terminal = TerminalModel::new(300, 100, 10);
    terminal.process(b"\x1b[?1000h");
    let event = TerminalMouseEvent {
        kind: TerminalMouseEventKind::Press,
        button: TerminalMouseButton::Right,
        column: 299,
        row: 99,
        modifiers: TerminalMouseModifiers::default(),
    };
    assert_eq!(terminal.encode_mouse_event(event), None);
    terminal.process(b"\x1b[?1005h");
    assert_eq!(
        terminal.encode_mouse_event(event),
        Some(b"\x1b[M\"\xc5\x8c\xc2\x84".to_vec())
    );
}

#[test]
fn mouse_coordinate_encodings_follow_xterm_mutual_exclusion() {
    let mut terminal = TerminalModel::new(300, 100, 10);
    let event = TerminalMouseEvent {
        kind: TerminalMouseEventKind::Press,
        button: TerminalMouseButton::Right,
        column: 299,
        row: 99,
        modifiers: TerminalMouseModifiers::default(),
    };

    terminal.process(b"\x1b[?1000h\x1b[?1005h\x1b[?1006h\x1b[?1006l");
    assert_eq!(terminal.encode_mouse_event(event), None);

    terminal.process(b"\x1b[?1006h\x1b[?1005h");
    assert_eq!(
        terminal.encode_mouse_event(event),
        Some(b"\x1b[M\"\xc5\x8c\xc2\x84".to_vec())
    );
}

#[test]
fn encodes_urxvt_and_sgr_pixel_mouse_coordinates() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b[?1000h\x1b[?1006h");
    let event = TerminalMouseEvent {
        kind: TerminalMouseEventKind::Press,
        button: TerminalMouseButton::Right,
        column: 2,
        row: 3,
        modifiers: TerminalMouseModifiers::default(),
    };
    assert_eq!(
        terminal.encode_mouse_event(event),
        Some(b"\x1b[<2;3;4M".to_vec())
    );

    terminal.process(b"\x1b[?1016h");
    assert!(terminal.mouse_button_reporting_active());
    assert_eq!(
        terminal.encode_mouse_event_with_pixels(event, 30, 40),
        Some(b"\x1b[<2;30;40M".to_vec())
    );
    terminal.process(b"\x1b[?1016l");
    assert!(terminal.mouse_reporting().sgr);
    assert_eq!(
        terminal.encode_mouse_event(event),
        Some(b"\x1b[<2;3;4M".to_vec())
    );

    terminal.process(b"\x1b[?1006l\x1b[?1015h");
    assert!(terminal.mouse_button_reporting_active());
    assert_eq!(
        terminal.encode_mouse_event(event),
        Some(b"\x1b[34;3;4M".to_vec())
    );

    terminal.process(b"\x1b[?1005;1015h\x1b[?1015l");
    assert_eq!(
        terminal.encode_mouse_event(event),
        Some(b"\x1b[M\"#$".to_vec())
    );
}

#[test]
fn sgr_pixel_mode_remains_an_extension_of_sgr_mouse_mode() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    let event = TerminalMouseEvent {
        kind: TerminalMouseEventKind::Press,
        button: TerminalMouseButton::Left,
        column: 1,
        row: 2,
        modifiers: TerminalMouseModifiers::default(),
    };

    terminal.process(b"\x1b[?1000;1016h");
    assert_eq!(
        terminal.encode_mouse_event_with_pixels(event, 30, 40),
        Some(b"\x1b[M \"#".to_vec())
    );

    terminal.process(b"\x1b[?1006h");
    assert_eq!(
        terminal.encode_mouse_event_with_pixels(event, 30, 40),
        Some(b"\x1b[<0;30;40M".to_vec())
    );
}

#[test]
fn clamps_sgr_pixel_mouse_coordinates_to_the_measured_text_area() {
    let mut terminal = TerminalModel::new(100, 24, 10);
    let metrics = TerminalGridMetrics::from_physical_cells(100, 24, 9.4, 18.6).unwrap();
    terminal.set_grid_metrics(metrics);
    terminal.process(b"\x1b[?1000;1006;1016h");
    let event = TerminalMouseEvent {
        kind: TerminalMouseEventKind::Press,
        button: TerminalMouseButton::Left,
        column: 0,
        row: 0,
        modifiers: TerminalMouseModifiers::default(),
    };

    assert_eq!(
        terminal.encode_mouse_event_with_pixels(event, 0, 0),
        Some(b"\x1b[<0;1;1M".to_vec())
    );
    assert_eq!(
        terminal.encode_mouse_event_with_pixels(event, 939, 446),
        Some(b"\x1b[<0;939;446M".to_vec())
    );
    assert_eq!(
        terminal.encode_mouse_event_with_pixels(event, 9_999, 9_999),
        Some(b"\x1b[<0;940;446M".to_vec())
    );
}

#[test]
fn encodes_horizontal_wheel_and_auxiliary_mouse_buttons() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b[?1000h\x1b[?1006h");
    let event = |button| TerminalMouseEvent {
        kind: TerminalMouseEventKind::Press,
        button,
        column: 2,
        row: 3,
        modifiers: TerminalMouseModifiers::default(),
    };

    assert_eq!(
        terminal.encode_mouse_event(event(TerminalMouseButton::WheelLeft)),
        Some(b"\x1b[<66;3;4M".to_vec())
    );
    assert_eq!(
        terminal.encode_mouse_event(event(TerminalMouseButton::WheelRight)),
        Some(b"\x1b[<67;3;4M".to_vec())
    );
    assert_eq!(
        terminal.encode_mouse_event(event(TerminalMouseButton::Auxiliary8)),
        Some(b"\x1b[<128;3;4M".to_vec())
    );
    assert_eq!(
        terminal.encode_mouse_event(event(TerminalMouseButton::Auxiliary11)),
        Some(b"\x1b[<131;3;4M".to_vec())
    );
}

#[test]
fn encodes_focus_reports_only_when_requested() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    assert_eq!(terminal.encode_focus_event(true), None);

    terminal.process(b"\x1b[?1004h");
    assert!(terminal.focus_reporting_active());
    assert_eq!(terminal.encode_focus_event(true), Some(b"\x1b[I".to_vec()));
    assert_eq!(terminal.encode_focus_event(false), Some(b"\x1b[O".to_vec()));

    terminal.process(b"\x1b[?1004l");
    assert!(!terminal.focus_reporting_active());
    assert_eq!(terminal.encode_focus_event(false), None);
}

#[test]
fn mouse_reporting_modes_gate_press_drag_and_motion_independently() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    let press = TerminalMouseEvent {
        kind: TerminalMouseEventKind::Press,
        button: TerminalMouseButton::Left,
        column: 1,
        row: 1,
        modifiers: TerminalMouseModifiers::default(),
    };
    let release = TerminalMouseEvent {
        kind: TerminalMouseEventKind::Release,
        ..press
    };
    let motion = TerminalMouseEvent {
        kind: TerminalMouseEventKind::Motion,
        ..press
    };
    let cell_motion = TerminalMouseEvent {
        button: TerminalMouseButton::None,
        ..motion
    };
    let invalid_release = TerminalMouseEvent {
        button: TerminalMouseButton::None,
        ..release
    };

    terminal.process(b"\x1b[?1000h");
    assert!(terminal.encode_mouse_event(press).is_some());
    assert!(terminal.encode_mouse_event(release).is_some());
    assert!(terminal.encode_mouse_event(invalid_release).is_none());
    assert!(terminal.encode_mouse_event(motion).is_none());
    assert!(terminal.encode_mouse_event(cell_motion).is_none());

    terminal.process(b"\x1b[?1000l\x1b[?1002h");
    assert!(terminal.encode_mouse_event(press).is_some());
    assert!(terminal.encode_mouse_event(release).is_some());
    assert!(terminal.encode_mouse_event(motion).is_some());
    assert!(terminal.encode_mouse_event(cell_motion).is_none());

    terminal.process(b"\x1b[?1002l\x1b[?1003h");
    assert!(terminal.encode_mouse_event(press).is_some());
    assert!(terminal.encode_mouse_event(release).is_some());
    assert!(terminal.encode_mouse_event(motion).is_some());
    assert!(terminal.encode_mouse_event(cell_motion).is_some());
}

#[test]
fn button_and_wheel_reporting_capabilities_are_independent() {
    let mut terminal = TerminalModel::new(80, 24, 10);

    terminal.process(b"\x1b[?1007h");
    assert!(!terminal.mouse_button_reporting_active());
    assert!(!terminal.mouse_wheel_reporting_active());

    terminal.process(b"\x1b[?1049h");
    assert!(!terminal.mouse_button_reporting_active());
    assert!(terminal.mouse_wheel_reporting_active());

    terminal.process(b"\x1b[?1000h");
    assert!(terminal.mouse_button_reporting_active());
    assert!(terminal.mouse_wheel_reporting_active());

    terminal.process(b"\x1b[?1000l\x1b[?1002h");
    assert!(terminal.mouse_button_reporting_active());
    assert!(terminal.mouse_wheel_reporting_active());

    terminal.process(b"\x1b[?1002l\x1b[?1003h");
    assert!(terminal.mouse_button_reporting_active());
    assert!(terminal.mouse_wheel_reporting_active());
}

#[test]
fn mouse_coordinates_follow_wide_character_cell_columns() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process("中A".as_bytes());
    terminal.process(b"\x1b[?1000h\x1b[?1006h");

    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.lines[0].runs[0].column, 0);
    assert_eq!(snapshot.lines[0].runs[0].cells, 2);
    assert_eq!(snapshot.lines[0].runs[1].column, 2);
    assert_eq!(
        terminal.encode_mouse_event(TerminalMouseEvent {
            kind: TerminalMouseEventKind::Press,
            button: TerminalMouseButton::Left,
            column: 2,
            row: 0,
            modifiers: TerminalMouseModifiers::default(),
        }),
        Some(b"\x1b[<0;3;1M".to_vec())
    );
}

#[test]
fn reports_drag_and_motion_only_when_enabled() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    let event = TerminalMouseEvent {
        kind: TerminalMouseEventKind::Motion,
        button: TerminalMouseButton::Left,
        column: 1,
        row: 1,
        modifiers: TerminalMouseModifiers::default(),
    };
    assert_eq!(terminal.encode_mouse_event(event), None);
    terminal.process(b"\x1b[?1002h");
    assert!(terminal.encode_mouse_event(event).is_some());
    terminal.process(b"\x1b[?1002l\x1b[?1003h");
    assert!(terminal.encode_mouse_event(event).is_some());
}

#[test]
fn alternate_screen_scroll_uses_application_cursor_sequences() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"\x1b[?1049h\x1b[?1007h");
    assert_eq!(
        terminal.encode_mouse_event(TerminalMouseEvent {
            kind: TerminalMouseEventKind::Press,
            button: TerminalMouseButton::WheelUp,
            column: 0,
            row: 0,
            modifiers: TerminalMouseModifiers::default(),
        }),
        Some(b"\x1b[A".to_vec())
    );
    terminal.process(b"\x1b[?1h");
    assert_eq!(
        terminal.encode_mouse_event(TerminalMouseEvent {
            kind: TerminalMouseEventKind::Press,
            button: TerminalMouseButton::WheelDown,
            column: 0,
            row: 0,
            modifiers: TerminalMouseModifiers::default(),
        }),
        Some(b"\x1bOB".to_vec())
    );
}

#[test]
fn tmux_copy_mode_wheel_works_without_mouse_reporting_or_alternate_scroll_request() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    let modifiers = TerminalModifiers::default();
    assert_eq!(
        encode_key(
            &TerminalKey::Text("b".to_owned()),
            TerminalModifiers {
                control: true,
                ..modifiers
            },
            terminal.application_cursor()
        ),
        Some(vec![0x02])
    );
    assert_eq!(
        encode_key(
            &TerminalKey::PageUp,
            modifiers,
            terminal.application_cursor()
        ),
        Some(b"\x1b[5~".to_vec())
    );

    // tmux with `mouse off` enters alternate screen and application-cursor
    // mode, but does not request DEC 1000 mouse reporting or DEC 1007.
    terminal.process(b"\x1b[?1049h\x1b[?1h");
    let snapshot = terminal.snapshot();
    assert!(!snapshot.mouse_button_reporting_active);
    assert!(snapshot.mouse_wheel_reporting_active);
    assert_eq!(
        terminal.encode_mouse_event(TerminalMouseEvent {
            kind: TerminalMouseEventKind::Press,
            button: TerminalMouseButton::WheelUp,
            column: 0,
            row: 0,
            modifiers: TerminalMouseModifiers::default(),
        }),
        Some(b"\x1bOA".to_vec())
    );
}

#[test]
fn selection_uses_cell_coordinates_and_ignores_wide_continuations() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process("one\r\nt中ree".as_bytes());

    assert_eq!(terminal.selection_text(0, 1, 1, 2), "ne\nt中");
}

#[test]
fn selection_preserves_hard_breaks_after_a_soft_wrap() {
    let mut terminal = TerminalModel::new(10, 4, 10);
    terminal.process(b"0123456789A\r\n\r\nlast");

    assert_eq!(terminal.selection_text(0, 0, 3, 3), "0123456789A\n\nlast");
}

#[test]
fn selection_does_not_insert_newline_between_soft_wrapped_rows() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"0123456789A");

    assert_eq!(terminal.selection_text(0, 0, 1, 0), "0123456789A");
}

#[test]
fn selection_text_reads_latest_cells_after_output_refresh() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"hello");
    terminal.process(b"\rworld");

    assert_eq!(terminal.selection_text(0, 0, 0, 4), "world");
}

#[test]
fn semantic_selection_uses_terminal_punctuation_boundaries() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(b"foo'bar");

    assert_eq!(
        terminal.semantic_selection_range(0, 1),
        Some(TerminalSelectionRange {
            start_row: 0,
            start_column: 0,
            end_row: 0,
            end_column: 2,
        })
    );
    assert_eq!(
        terminal.semantic_selection_range(0, 5),
        Some(TerminalSelectionRange {
            start_row: 0,
            start_column: 4,
            end_row: 0,
            end_column: 6,
        })
    );
}

#[test]
fn semantic_selection_handles_cjk_cells_and_matching_brackets() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("中中文 (value)".as_bytes());

    assert_eq!(
        terminal.semantic_selection_range(0, 1),
        Some(TerminalSelectionRange {
            start_row: 0,
            start_column: 0,
            end_row: 0,
            end_column: 5,
        })
    );
    assert_eq!(
        terminal.semantic_selection_range(0, 7),
        Some(TerminalSelectionRange {
            start_row: 0,
            start_column: 7,
            end_row: 0,
            end_column: 13,
        })
    );
}

#[test]
fn semantic_selection_is_clipped_to_scrolled_viewport() {
    let mut terminal = TerminalModel::new(10, 2, 10);
    terminal.process(b"abcdefghijKLMNOPQRSTuvwxyz\r\nlast\r\n");
    assert!(terminal.scroll(1));

    let range = terminal
        .semantic_selection_range(0, 1)
        .expect("visible word should have a semantic range");
    assert_eq!(
        range,
        TerminalSelectionRange {
            start_row: 0,
            start_column: 0,
            end_row: 1,
            end_column: 5,
        }
    );
    assert_eq!(
        terminal.selection_text(
            range.start_row,
            range.start_column,
            range.end_row,
            range.end_column,
        ),
        "KLMNOPQRSTuvwxyz"
    );
}

#[test]
fn semantic_selection_preserves_soft_wrapped_words() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"abcdefghijk");

    let range = terminal
        .semantic_selection_range(0, 1)
        .expect("wrapped word should have a semantic range");
    assert_eq!(
        range,
        TerminalSelectionRange {
            start_row: 0,
            start_column: 0,
            end_row: 1,
            end_column: 0,
        }
    );
    assert_eq!(
        terminal.selection_text(
            range.start_row,
            range.start_column,
            range.end_row,
            range.end_column,
        ),
        "abcdefghijk"
    );
}

#[test]
fn line_selection_uses_logical_lines_and_preserves_hard_breaks() {
    let mut terminal = TerminalModel::new(10, 4, 10);
    terminal.process(b"0123456789A\r\nnext");

    assert_eq!(
        terminal.line_selection_range(0, 1),
        Some(TerminalSelectionRange {
            start_row: 0,
            start_column: 0,
            end_row: 1,
            end_column: 9,
        })
    );
    assert_eq!(terminal.selection_text(0, 0, 1, 9), "0123456789A");
    assert_eq!(terminal.selection_text(0, 0, 2, 9), "0123456789A\nnext");
    assert_eq!(
        terminal.line_selection_range(2, 1),
        Some(TerminalSelectionRange {
            start_row: 2,
            start_column: 0,
            end_row: 2,
            end_column: 9,
        })
    );
}

#[test]
fn line_selection_preserves_soft_wrapped_lines() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process(b"abcdefghijk");

    let range = terminal
        .line_selection_range(0, 1)
        .expect("wrapped line should have a line range");
    assert_eq!(
        range,
        TerminalSelectionRange {
            start_row: 0,
            start_column: 0,
            end_row: 1,
            end_column: 9,
        }
    );
    assert_eq!(
        terminal.selection_text(
            range.start_row,
            range.start_column,
            range.end_row,
            range.end_column,
        ),
        "abcdefghijk"
    );
}

#[test]
fn target_context_joins_soft_wraps_but_not_hard_breaks() {
    let mut terminal = TerminalModel::new(16, 4, 10);
    terminal.process(b"https://example.test/very-long/path\r\nnext");

    let hard_break = terminal
        .visible_logical_line_target_context_at_cell(3, 1)
        .expect("hard-break line context");
    assert_eq!(hard_break.rows.len(), 1);

    let mut wrapped = TerminalModel::new(24, 4, 10);
    wrapped.process(b"https://example.test/very-long/path");
    let context = wrapped
        .visible_logical_line_target_context_at_cell(0, 2)
        .expect("soft-wrap context");
    assert_eq!(context.rows.len(), 2);
    assert_eq!(context.rows[0].row, 0);
    assert_eq!(context.rows[1].row, 1);
    assert_eq!(context.rows[0].text, "https://example.test/ver");
    assert_eq!(context.rows[1].text, "y-long/path");

    let continued_context = wrapped
        .visible_logical_line_target_context_at_cell(1, 2)
        .expect("soft-wrap continuation context");
    assert_eq!(continued_context.rows, context.rows);
    assert_eq!(continued_context.clicked_character, 26);
}

#[test]
fn line_selection_is_clipped_to_scrolled_viewport() {
    let mut terminal = TerminalModel::new(10, 2, 10);
    terminal.process(b"abcdefghijKLMNOPQRSTuvwxyz\r\nlast\r\n");
    assert!(terminal.scroll(1));

    assert_eq!(
        terminal.line_selection_range(0, 1),
        Some(TerminalSelectionRange {
            start_row: 0,
            start_column: 0,
            end_row: 1,
            end_column: 9,
        })
    );
}

#[test]
fn scrollback_is_bounded_and_scrollable() {
    let mut terminal = TerminalModel::new(80, 5, 2);
    for index in 0..12 {
        terminal.process(format!("line-{index}\r\n").as_bytes());
    }
    let live = terminal.contents();
    assert!(!live.contains("line-0"));
    assert!(live.contains("line-11"));
    assert!(terminal.scroll(10));
    assert!(terminal.contents().contains("line-8"));
    assert!(!terminal.snapshot().cursor_visible);
    assert!(terminal.scroll_to_bottom());
}

#[test]
fn detached_view_preserves_its_position_while_output_arrives() {
    let mut terminal = TerminalModel::new(20, 3, 20);
    terminal.process(b"one\r\ntwo\r\nthree\r\nfour");
    assert!(terminal.scroll(1));
    let before = terminal.snapshot();
    assert_eq!(before.viewport_mode, TerminalViewportMode::Detached);
    assert!(before.display_offset > 0);
    let before_top = snapshot_line_text(&before, 0);

    terminal.process(b"\r\nfive");
    let after = terminal.snapshot();
    assert_eq!(after.viewport_mode, TerminalViewportMode::Detached);
    assert_eq!(snapshot_line_text(&after, 0), before_top);

    assert!(terminal.scroll_to_bottom());
    assert_eq!(
        terminal.snapshot().viewport_mode,
        TerminalViewportMode::Follow
    );
}

#[test]
fn detached_view_preserves_its_position_across_resize() {
    let mut terminal = TerminalModel::new(20, 3, 20);
    for index in 0..10 {
        terminal.process(format!("line-{index}\r\n").as_bytes());
    }
    assert!(terminal.scroll(2));
    let before = terminal.snapshot();

    assert!(terminal.resize(20, 4));
    let after = terminal.snapshot();
    assert_eq!(after.viewport_mode, TerminalViewportMode::Detached);
    assert_eq!(after.display_offset, before.display_offset);
}

#[test]
fn alternate_screen_resets_local_viewport_state() {
    let mut terminal = TerminalModel::new(20, 3, 20);
    terminal.process(b"one\r\ntwo\r\nthree\r\nfour");
    assert!(terminal.scroll(1));
    assert_eq!(terminal.viewport_mode(), TerminalViewportMode::Detached);

    terminal.process(b"\x1b[?1049h");
    let alternate = terminal.snapshot();
    assert_eq!(
        alternate.viewport_mode,
        TerminalViewportMode::AlternateScreen
    );
    assert_eq!(alternate.display_offset, 0);
    assert!(!terminal.scroll(1));

    terminal.process(b"\x1b[?1049l");
    assert_eq!(
        terminal.snapshot().viewport_mode,
        TerminalViewportMode::Follow
    );
}

#[test]
fn changing_scrollback_preserves_the_visible_grid() {
    let mut terminal = TerminalModel::new(80, 24, 10);
    terminal.process(b"prompt");
    terminal.set_scrollback_lines(20);

    assert_eq!(terminal.contents(), "prompt");
    assert_eq!(terminal.snapshot().cursor_column, 6);
}

#[test]
fn osc52_revocation_clears_both_pending_directions() {
    let mut terminal = TerminalModel::new_with_osc52_clipboard(80, 3, 10, true);
    terminal.process(b"\x1b]52;c;SGVsbG8=\x07\x1b]52;c;?\x07");
    terminal.set_osc52_clipboard_enabled(false);
    assert!(terminal.take_clipboard_load().is_none());
    assert!(terminal.take_clipboard_store().is_none());
    terminal.set_osc52_clipboard_enabled(true);
    assert!(terminal.take_clipboard_load().is_none());
    assert!(terminal.take_clipboard_store().is_none());
}

#[test]
fn osc52_exact_maximum_read_formats_complete_base64_response() {
    use base64::Engine;
    let mut terminal = TerminalModel::new_with_osc52_clipboard(80, 3, 10, true);
    terminal.process(b"\x1b]52;c;?\x07");
    let formatter = terminal.take_clipboard_load().unwrap();
    let text = "x".repeat(super::MAX_OSC52_CLIPBOARD_BYTES);
    let response = formatter(&text);
    assert!(response.len() > 16 * 1024);
    let encoded = response
        .strip_prefix("\x1b]52;c;")
        .unwrap()
        .strip_suffix('\x07')
        .unwrap();
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap(),
        text.as_bytes()
    );
}

#[test]
fn osc52_permission_lease_stays_revoked_after_reenable() {
    let mut terminal = TerminalModel::new_with_osc52_clipboard(80, 3, 10, true);
    let lease = terminal.osc52_permission_generation();
    terminal.set_osc52_clipboard_enabled(false);
    terminal.set_osc52_clipboard_enabled(true);
    assert!(terminal.osc52_clipboard_enabled());
    assert_ne!(terminal.osc52_permission_generation(), lease);
}
