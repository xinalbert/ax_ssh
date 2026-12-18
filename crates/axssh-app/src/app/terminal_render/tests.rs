use std::sync::Arc;

use slint::Model as _;

use super::*;

#[test]
fn terminal_symbols_choose_text_fonts_but_explicit_emoji_keeps_its_presentation() {
    for (text, role) in [
        ("⏺", FontRole::Symbol),
        ("⏺\u{fe0e}", FontRole::Symbol),
        ("🖥\u{fe0e}", FontRole::Symbol),
        ("⏺\u{fe0f}", FontRole::Emoji),
        ("✈\u{fe0f}", FontRole::Emoji),
        ("ℹ", FontRole::Symbol),
        ("ℹ\u{fe0e}", FontRole::Symbol),
        ("ℹ\u{fe0f}", FontRole::Emoji),
        ("ⓘ", FontRole::Symbol),
        ("◼", FontRole::Symbol),
        ("◻", FontRole::Symbol),
        ("◾", FontRole::Emoji),
        ("◽", FontRole::Emoji),
        ("◾\u{fe0e}", FontRole::Symbol),
        ("◽\u{fe0e}", FontRole::Symbol),
        ("◼\u{fe0f}", FontRole::Emoji),
        ("◻\u{fe0f}", FontRole::Emoji),
        ("⏳", FontRole::Emoji),
        ("⌛", FontRole::Emoji),
        ("🚫", FontRole::Emoji),
        ("🖥", FontRole::Symbol),
        ("😀", FontRole::Emoji),
        ("⌚", FontRole::Emoji),
        ("✅", FontRole::Emoji),
        ("⚡", FontRole::Emoji),
        ("✅\u{fe0e}", FontRole::Symbol),
        ("1\u{fe0f}\u{20e3}", FontRole::Emoji),
        ("👩\u{200d}💻", FontRole::Emoji),
        ("👩🏽\u{200d}💻", FontRole::Emoji),
        ("👍🏽", FontRole::Emoji),
        ("🇨🇳", FontRole::Emoji),
        ("e\u{301}", FontRole::Primary),
        ("中\u{301}", FontRole::Primary),
    ] {
        let mut terminal = ax_ssh::terminal::TerminalModel::new(80, 3, 10);
        terminal.process(text.as_bytes());
        let source = terminal.snapshot();
        let column = source.cursor_column;
        let rendered = render_terminal(source, settings());
        let run = &rendered.lines[0].runs[0];
        assert_eq!(run.font_role, role, "{text:?}");
        assert_eq!(
            run.text, text,
            "presentation must keep each composition together"
        );
        assert!(
            terminal.contents().starts_with(text),
            "rendering must not rewrite source Unicode"
        );
        assert_eq!(terminal.snapshot().cursor_column, column);
        if text.chars().count() > 1 && run.geometry.is_empty() {
            assert!(!run.fixed_spacing);
        }
    }
}

#[test]
fn geometric_circles_keep_their_fill_and_direction_in_the_terminal_grid() {
    use i_slint_core::graphics::PathData;

    // Probe inside each quadrant clockwise from upper left, then test the
    // center, the gap around the bullseye, and the upper ring.
    let symbols = [
        ('●', "#######"),
        ('○', "......#"),
        ('◉', "#####.#"),
        ('◎', "####..#"),
        ('◌', "......#"),
        ('◍', "....#.#"),
        ('◯', "......."),
        ('◐', "#..#..#"),
        ('◑', ".##.###"),
        ('◒', "..#####"),
        ('◓', "##....#"),
        ('◔', ".#....#"),
        ('◕', ".######"),
    ];
    let text = symbols
        .iter()
        .map(|(symbol, _)| symbol.to_string())
        .collect::<Vec<_>>()
        .join(" ")
        + " ◴ ◵ ◶ ◷";
    let mut terminal = ax_ssh::terminal::TerminalModel::new(80, 3, 10);
    terminal.process(format!("\x1b[38;2;30;210;80m{text}").as_bytes());
    let column = terminal.snapshot().cursor_column;
    assert_eq!(column, text.chars().count());
    assert_eq!(terminal.selection_text(0, 0, 0, column - 1), text);

    let rendered = render_terminal(terminal.snapshot(), settings());
    let runs = &rendered.lines[0].runs;
    for (index, run) in runs.iter().enumerate() {
        assert_eq!((run.column, run.cells), (2 * index, 1));
        assert_eq!(run.foreground, RgbColor::new(30, 210, 80));
        let events = PathData::Commands(run.geometry.symbol.as_str().into())
            .iter()
            .unwrap();
        if let Some(&(symbol, expected)) = symbols.get(index) {
            assert_eq!(run.text, symbol.to_string());
            assert!(!run.geometry.symbol_stroke);
            let filled = |x, y| {
                let mut winding = 0;
                for edge in events.iter().filter(|event| event.is_edge()) {
                    let (from, to) = (edge.from(), edge.to());
                    if (from.y > y) != (to.y > y)
                        && from.x + (to.x - from.x) * (y - from.y) / (to.y - from.y) > x
                    {
                        winding += if to.y > from.y { 1 } else { -1 };
                    }
                }
                winding != 0
            };
            let actual: String = [
                (54.0, 50.0),
                (74.0, 50.0),
                (74.0, 78.0),
                (54.0, 78.0),
                (65.0, 65.0),
                (96.0, 65.0),
                (64.0, 18.0),
            ]
            .into_iter()
            .map(|(x, y)| if filled(x, y) { '#' } else { '.' })
            .collect();
            assert_eq!(actual, expected, "{symbol}");
        } else {
            let (symbol, x, y) = [
                ('◴', 8.0, 8.0),
                ('◵', 8.0, 120.0),
                ('◶', 120.0, 120.0),
                ('◷', 120.0, 8.0),
            ][index - symbols.len()];
            assert_eq!(run.text, symbol.to_string());
            assert!(run.geometry.symbol_stroke, "{symbol}");
            let spokes = events
                .iter()
                .filter(|event| event.is_edge())
                .map(|event| (event.from(), event.to()))
                .filter(|(from, to)| {
                    (from.x, from.y) == (64.0, 64.0) || (to.x, to.y) == (64.0, 64.0)
                })
                .map(|(from, to)| ((from.x, from.y), (to.x, to.y)))
                .collect::<Vec<_>>();
            assert_eq!(
                spokes,
                [((x, 64.0), (64.0, 64.0)), ((64.0, 64.0), (64.0, y))],
                "{symbol}"
            );
        }
    }
    assert_eq!(runs.len(), symbols.len() + 4);
}

#[test]
fn braille_patterns_keep_their_source_cells_and_colors_as_cell_geometry() {
    let text = ('\u{2800}'..='\u{28ff}').collect::<String>();
    let mut terminal = ax_ssh::terminal::TerminalModel::new(260, 3, 10);
    terminal.process(format!("\x1b[38;2;30;210;80m{text}\x1b[0mA").as_bytes());
    let source = terminal.snapshot();
    let cursor = source.cursor_column;
    let copied = terminal.selection_text(0, 0, 0, cursor);
    let rendered = render_terminal(source, settings());
    let runs = &rendered.lines[0].runs;
    let mut column = 0;
    let mut symbols = String::new();
    for run in runs.iter().take_while(|run| run.column < 256) {
        assert_eq!(run.font_role, FontRole::Symbol, "{:?}", run.text);
        assert_eq!((run.column, run.cells), (column, 1));
        assert_eq!(run.foreground, RgbColor::new(30, 210, 80));
        assert!(!run.geometry.symbol.is_empty());
        assert!(run.geometry.symbol_braille);
        assert_eq!(
            run.geometry.symbol.matches(" Z ").count(),
            (run.text.chars().next().unwrap() as u32 - 0x2800).count_ones() as usize
        );
        if run.text == "⣿" {
            for y in [24, 72, 120, 168] {
                for left in [24, 68] {
                    assert!(
                        run.geometry
                            .symbol
                            .contains(&format!("M {left} {y} a 18 18 0 1 1 36 0"))
                    );
                }
            }
        }
        symbols.push_str(&run.text);
        column += run.cells;
    }
    assert_eq!(symbols, text);
    assert_eq!(column, 256);
    let following = runs.iter().find(|run| run.column == column).unwrap();
    assert_eq!(following.font_role, FontRole::Primary);
    assert_eq!(cursor, 257);
    assert_eq!(terminal.snapshot().cursor_column, cursor);
    assert_eq!(copied, format!("{text}A"));
    assert_eq!(terminal.selection_text(0, 0, 0, cursor), copied);
}

#[test]
fn terminal_arrows_use_cell_geometry_without_crossing_style_or_combining_boundaries() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(80, 3, 10);
    terminal.process("←↑→\x1b[31m↓\x1b[0me\u{301}中↔\u{fe0f}⤴\u{fe0e}".as_bytes());
    let before = terminal.snapshot();
    let expected_column = before.cursor_column;
    let rendered = render_terminal(before, settings());
    let runs = &rendered.lines[0].runs;
    for (column, arrow) in ["←", "↑", "→"].into_iter().enumerate() {
        assert_eq!(runs[column].text, arrow);
        assert_eq!((runs[column].column, runs[column].cells), (column, 1));
        assert!(runs[column].fixed_spacing);
        assert!(!runs[column].geometry.symbol.is_empty());
    }
    assert_eq!(runs[3].text, "↓");
    assert_eq!(runs[3].column, 3);
    assert!(runs[3].geometry.symbol.starts_with("M 64 16 V 112 "));
    assert_ne!(runs[3].foreground, runs[2].foreground);
    assert_eq!(runs[4].text, "e\u{301}");
    assert!(!runs[4].fixed_spacing);
    assert_eq!(runs[5].text, "中");
    assert_eq!(runs[5].cells, 2);
    assert_eq!(runs[6].font_role, FontRole::Emoji);
    assert_eq!(runs[6].cells, 2);
    assert!(runs[6].geometry.symbol.is_empty());
    assert_eq!(runs[7].text, "⤴\u{fe0e}");
    assert_eq!((runs[7].column, runs[7].cells), (9, 1));
    assert!(runs[7].geometry.symbol_stroke);
    assert!(!runs[7].geometry.symbol.is_empty());
    assert_eq!(terminal.snapshot().cursor_column, expected_column);
}

#[test]
fn bent_arrows_and_key_modifiers_keep_their_ansi_cells_as_stroked_geometry() {
    let symbols = "⌘⌃←↑→↓↰↱↲↳↴↵⎿";
    let mut terminal = ax_ssh::terminal::TerminalModel::new(80, 3, 10);
    terminal.process(format!("\x1b[38;2;30;210;80m{symbols}\x1b[0m\x1b[1;1H").as_bytes());
    let selected = terminal.selection_text(0, 0, 0, symbols.chars().count() - 1);
    let rendered = render_terminal(terminal.snapshot(), settings());
    let runs = &rendered.lines[0].runs;

    for (column, (symbol, run)) in symbols.chars().zip(runs).enumerate() {
        assert_eq!(run.text, symbol.to_string());
        assert_eq!((run.column, run.cells), (column, 1));
        assert_eq!(run.foreground, RgbColor::new(30, 210, 80));
        assert!(!run.geometry.symbol.is_empty(), "{symbol}");
        assert!(run.geometry.symbol_stroke, "{symbol}");
        assert!(run.geometry.light.is_empty(), "{symbol}");
    }
    assert_eq!(selected, symbols);
    assert_eq!(terminal.snapshot().cursor_column, 0);
}

#[test]
fn keyboard_symbols_keep_cells_colors_and_explicit_presentation() {
    let symbols = "⌘⌃⌥⇧⇪↵⏎⌤↩⇥⇤↹⎋⌫⌦␣⎵↖↘⇞⇟⏏⏻⏼⏽⌨";
    let cells = symbols.chars().count();
    let mut terminal = ax_ssh::terminal::TerminalModel::new(80, 3, 10);
    terminal
        .process(format!("\x1b[38;2;30;210;80m{symbols}\r\n⌨\u{fe0e}\x1b[0m⌨\u{fe0f}A").as_bytes());
    let rendered = render_terminal(terminal.snapshot(), settings());
    let mut column = 0;
    for run in &rendered.lines[0].runs {
        assert_eq!(run.column, column);
        assert_eq!(run.cells, run.text.chars().count());
        assert_eq!(run.foreground, RgbColor::new(30, 210, 80));
        column += run.cells;
    }
    assert_eq!(column, cells);
    assert_eq!(terminal.selection_text(0, 0, 0, cells - 1), symbols);
    for symbol in [
        "⌘", "⌥", "⇧", "⇪", "↵", "⏎", "⌤", "⎋", "⌫", "⌦", "␣", "⎵", "⌨",
    ] {
        let run = rendered.lines[0]
            .runs
            .iter()
            .find(|run| run.text == symbol)
            .unwrap();
        assert!(!run.geometry.symbol.is_empty(), "{symbol}");
        assert_eq!(run.geometry.symbol_stroke, !matches!(symbol, "⏎" | "⌨"));
    }
    let [text, emoji, next, ..] = rendered.lines[1].runs.as_slice() else {
        panic!("expected the text keyboard, emoji keyboard, and following character");
    };
    assert_eq!((text.column, text.cells), (0, 1));
    assert_eq!(text.text, "⌨\u{fe0e}");
    assert!(!text.geometry.symbol.is_empty());
    assert_eq!((emoji.column, emoji.cells), (1, 2));
    assert_eq!(emoji.text, "⌨\u{fe0f}");
    assert_eq!(emoji.font_role, FontRole::Emoji);
    assert!(emoji.geometry.is_empty());
    assert_eq!((next.text.trim_end(), next.column), ("A", 3));
    assert_eq!(terminal.selection_text(1, 0, 1, 3), "⌨\u{fe0e}⌨\u{fe0f}A");
}

#[test]
fn arabic_shaping_keeps_joining_across_foreground_color_spans() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    let source_text = "سلام";
    terminal.process("\x1b[1;31mس\x1b[1;32mلا\x1b[1;34mم".as_bytes());
    let source = terminal.snapshot();
    assert_eq!(source.lines[0].visual_to_logical, [3, 2, 1, 0]);
    assert_eq!(source.cursor_column, 4);
    assert_eq!(terminal.selection_text(0, 0, 0, 3), source_text);
    assert_eq!(terminal.contents(), source_text);

    let rendered = render_terminal(source, settings());
    let line = &rendered.lines[0];
    assert_eq!(line.shaped_runs.len(), 1);
    let shaped = &line.shaped_runs[0];
    assert_eq!(shaped.text, source_text);
    assert_eq!((shaped.column, shaped.cells), (0, 4));
    assert!(shaped.bold);
    assert!(shaped.markup.starts_with("**<font color=\"#"));
    assert!(shaped.markup.ends_with("</font>**"));
    assert_eq!(shaped.markup.matches("<font color=").count(), 3);
    assert!(slint::StyledText::from_markdown(&shaped.markup).is_ok());

    assert_eq!(line.runs.len(), 3);
    assert_ne!(line.runs[0].foreground, line.runs[1].foreground);
    assert_ne!(line.runs[1].foreground, line.runs[2].foreground);
    assert_ne!(line.runs[0].foreground, line.runs[2].foreground);

    for (style, marker) in [("3;", "*"), ("1;3;", "***")] {
        let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
        let input = format!("\x1b[{style}31mس\x1b[{style}32mلا\x1b[{style}34mم");
        terminal.process(input.as_bytes());
        let rendered = render_terminal(terminal.snapshot(), settings());
        let shaped = &rendered.lines[0].shaped_runs[0];
        assert!(
            shaped
                .markup
                .starts_with(&format!("{marker}<font color=\"#"))
        );
        assert!(shaped.markup.ends_with(&format!("</font>{marker}")));
        assert!(slint::StyledText::from_markdown(&shaped.markup).is_ok());
    }
}

#[test]
fn complex_script_shaping_does_not_cross_font_style_boundaries() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    terminal.process("\x1b[31mس\x1b[3;32mلا\x1b[23;31mم".as_bytes());
    let source = terminal.snapshot();
    let rendered = render_terminal(source, settings());

    assert!(rendered.lines[0].shaped_runs.is_empty());

    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    terminal.process("\x1b[31mक\x1b[3;32mर्\x1b[23;31mम".as_bytes());
    let source = terminal.snapshot();
    let rendered = render_terminal(source, settings());

    assert!(rendered.lines[0].shaped_runs.is_empty());
}

#[test]
fn devanagari_shaping_keeps_logical_order_across_color_runs() {
    let text = "कर्म";
    for (prefix, logical_start) in [("", 0), ("א ", 2)] {
        let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
        terminal.process(format!("{prefix}\x1b[31mक\x1b[32mर्\x1b[34mम").as_bytes());
        let snapshot = terminal.snapshot();
        let line = &snapshot.lines[0];
        assert_eq!(snapshot.cursor_column, logical_start + 3);
        if prefix.is_empty() {
            assert!(line.visual_to_logical.is_empty());
        } else {
            assert_eq!(line.visual_to_logical, [2, 3, 4, 1, 0]);
        }
        assert_eq!(
            terminal.selection_text(0, logical_start, 0, logical_start + 2),
            text
        );

        let rendered = render_terminal(snapshot, settings());
        let shaped = &rendered.lines[0].shaped_runs;
        assert_eq!(shaped.len(), 1);
        assert_eq!(shaped[0].text, text);
        assert_eq!((shaped[0].column, shaped[0].cells), (0, 3));
        assert_eq!(shaped[0].markup.matches("<font color=").count(), 3);
        assert!(slint::StyledText::from_markdown(&shaped[0].markup).is_ok());
    }
}

#[test]
fn bengali_shaping_keeps_logical_order_across_color_runs() {
    let text = "কর্ম";
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    terminal.process("\x1b[31mক\x1b[32mর্\x1b[34mম".as_bytes());
    let snapshot = terminal.snapshot();
    let source_runs = &snapshot.lines[0].runs;
    assert_eq!(source_runs.len(), 3);
    assert_eq!(
        source_runs
            .iter()
            .map(|run| run.text.as_str())
            .collect::<String>(),
        text
    );
    assert_eq!(terminal.contents(), text);
    assert_eq!(terminal.selection_text(0, 0, 0, 2), text);

    let rendered = render_terminal(snapshot, settings());
    let shaped = &rendered.lines[0].shaped_runs;
    assert_eq!(shaped.len(), 1);
    assert_eq!(shaped[0].text, text);
    assert_eq!((shaped[0].column, shaped[0].cells), (0, 3));
    assert_eq!(shaped[0].markup.matches("<font color=").count(), 3);
    assert!(slint::StyledText::from_markdown(&shaped[0].markup).is_ok());
}

#[test]
fn gurmukhi_shaping_keeps_logical_order_across_color_runs() {
    let text = "ਕ੍ਰਮ";
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    terminal.process("\x1b[31mਕ੍\x1b[32mਰ\x1b[34mਮ".as_bytes());
    let snapshot = terminal.snapshot();
    assert_eq!(terminal.contents(), text);
    assert_eq!(terminal.selection_text(0, 0, 0, 2), text);
    assert_eq!(snapshot.lines[0].runs.len(), 3);

    let rendered = render_terminal(snapshot, settings());
    let shaped = &rendered.lines[0].shaped_runs;
    assert_eq!(shaped.len(), 1);
    assert_eq!(shaped[0].text, text);
    assert_eq!((shaped[0].column, shaped[0].cells), (0, 3));
}

#[test]
fn gujarati_shaping_keeps_logical_order_across_color_runs() {
    let text = "કર્મ";
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    terminal.process("\x1b[31mક\x1b[32mર્\x1b[34mમ".as_bytes());
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cursor_column, 3);
    assert_eq!(snapshot.lines[0].runs.len(), 3);
    assert_eq!(terminal.contents(), text);
    assert_eq!(terminal.selection_text(0, 0, 0, 2), text);

    let rendered = render_terminal(snapshot, settings());
    let shaped = &rendered.lines[0].shaped_runs;
    assert_eq!(shaped.len(), 1);
    assert_eq!(shaped[0].text, text);
    assert_eq!((shaped[0].column, shaped[0].cells), (0, 3));
}

#[test]
fn indic_conjuncts_keep_grid_cells_and_shaping_context_across_color_runs() {
    for (conjunct, consonant, virama) in [("क्क", "क", "्"), ("ক্ক", "ক", "্"), ("ક્ક", "ક", "્")]
    {
        for split in 0..=conjunct.len() {
            let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
            terminal.process(&conjunct.as_bytes()[..split]);
            terminal.snapshot();
            terminal.process(&conjunct.as_bytes()[split..]);

            let snapshot = terminal.snapshot();
            assert_eq!(terminal.contents(), conjunct, "{conjunct:?} split {split}");
            assert_eq!(snapshot.cursor_column, 2, "{conjunct:?} split {split}");
            assert_eq!(
                terminal.selection_text(0, 0, 0, 0),
                conjunct,
                "{conjunct:?} split {split}"
            );
            assert_eq!(
                terminal.selection_text(0, 1, 0, 1),
                conjunct,
                "{conjunct:?} split {split}"
            );

            let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
            terminal.process(
                format!("\x1b[31m{consonant}\x1b[32m{virama}\x1b[34m{consonant}").as_bytes(),
            );
            assert_eq!(terminal.contents(), conjunct);
            assert_eq!(terminal.snapshot().cursor_column, 2);
            assert_eq!(terminal.selection_text(0, 0, 0, 1), conjunct);

            let rendered = render_terminal(terminal.snapshot(), settings());
            let shaped = &rendered.lines[0].shaped_runs;
            assert_eq!(shaped.len(), 1, "{conjunct:?}");
            assert_eq!(shaped[0].text, conjunct);
            assert_eq!((shaped[0].column, shaped[0].cells), (0, 2));
            assert!(slint::StyledText::from_markdown(&shaped[0].markup).is_ok());
        }
    }
}

#[test]
fn shaping_groups_respect_the_resolved_terminal_direction() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(10, 70, 10);
    terminal.process("س\x1b[31mل\x1b[32mا".as_bytes());
    terminal.process("x".repeat(640).as_bytes());
    let snapshot = terminal.snapshot();
    assert!(snapshot.lines[0].visual_to_logical.is_empty());
    assert!(
        render_terminal(snapshot, settings()).lines[0]
            .shaped_runs
            .is_empty()
    );

    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    terminal.process("\u{202e}क\x1b[31mर्\x1b[32mम\u{202c}".as_bytes());
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.lines[0].visual_to_logical, [2, 1, 0]);
    assert!(
        render_terminal(snapshot, settings()).lines[0]
            .shaped_runs
            .is_empty()
    );
}

#[test]
fn shortcut_modifiers_use_the_shortcut_font_without_moving_or_rewriting_the_letter() {
    for (modifier, letter) in [("⌘", "S"), ("⌃", "g"), ("⌃", "t")] {
        let mut terminal = ax_ssh::terminal::TerminalModel::new(80, 3, 10);
        let text = format!("按 \x1b[35;1m{modifier}{letter}\x1b[0m 保存后");
        terminal.process(text.as_bytes());
        let snapshot = terminal.snapshot();
        assert_eq!(snapshot.cursor_column, 12);
        let rendered = render_terminal(snapshot, settings());
        let runs = &rendered.lines[0].runs;
        let symbol = runs.iter().find(|run| run.text == modifier).unwrap();
        let key = runs.iter().find(|run| run.text == letter).unwrap();
        assert_eq!((symbol.column, symbol.cells), (3, 1));
        assert_eq!((key.column, key.cells), (4, 1));
        assert_eq!(symbol.font_role, FontRole::Shortcut);
        assert_eq!(key.font_role, FontRole::Primary);
        assert!(!symbol.geometry.symbol.is_empty());
        assert!(key.geometry.is_empty());
        assert_eq!(symbol.foreground, key.foreground);
        assert_eq!(
            terminal.selection_text(0, 3, 0, 4),
            format!("{modifier}{letter}")
        );
        assert_eq!(terminal.contents(), format!("按 {modifier}{letter} 保存后"));
    }
}

#[test]
fn mixed_latin_han_and_zwj_emoji_keep_cell_positions_through_reflow() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    let text = "AAA中\u{301}👩\u{200d}💻B文C";
    terminal.process(format!("\x1b[3;1H{text}").as_bytes());
    terminal.resize(10, 3);

    let narrow = terminal.snapshot();
    assert_eq!((narrow.cursor_row, narrow.cursor_column), (2, 1));
    let rendered = render_terminal(narrow, settings());
    let positions = rendered.lines[1]
        .runs
        .iter()
        .map(|run| (run.text.as_str(), run.column, run.cells))
        .collect::<Vec<_>>();
    assert_eq!(
        positions,
        [
            ("AAA", 0, 3),
            ("中\u{301}", 3, 2),
            ("👩\u{200d}💻", 5, 2),
            ("B", 7, 1),
            ("文", 8, 2),
        ]
    );
    assert_eq!(rendered.lines[2].runs[0].text.trim_end(), "C");
    assert_eq!(rendered.lines[2].runs[0].column, 0);
    assert_eq!(terminal.selection_text(1, 0, 2, 0), text);

    terminal.resize(20, 3);
    let wide = terminal.snapshot();
    assert_eq!((wide.cursor_row, wide.cursor_column), (2, 11));
    assert_eq!(terminal.selection_text(2, 0, 2, 10), text);
}

#[test]
fn emoji_rendering_preserves_grid_boundaries_across_same_style_controls() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    terminal.process("👩\u{200d}\x1b[0m💻\x07🇨\x07🇳".as_bytes());
    let rendered = render_terminal(terminal.snapshot(), settings());
    let emoji: Vec<_> = rendered.lines[0]
        .runs
        .iter()
        .filter(|run| run.font_role == FontRole::Emoji)
        .map(|run| (run.text.as_str(), run.column, run.cells))
        .collect();
    assert_eq!(
        emoji,
        [("👩\u{200d}", 0, 2), ("💻", 2, 2), ("🇨", 4, 1), ("🇳", 5, 1)]
    );
}

#[test]
fn legacy_computing_symbols_keep_single_cells_and_original_text() {
    let rows = [
        ("六分块", "🬀 🬁 🬂 🬃 🬄 🬅 🬆 🬇 🬈 🬉"),
        ("斜线块", "🭀 🭁 🭂 🭃 🭄 🭅 🭆 🭇"),
        ("细分块", "🭰 🭱 🭲 🭳 🭴 🭵 🭶 🭷"),
        ("其他图形", "🮀 🮁 🮂 🮃 🮄 🮅 🮆 🮇"),
        ("七段数字", "🯰 🯱 🯲 🯳 🯴 🯵 🯶 🯷 🯸 🯹"),
    ];
    let mut terminal = ax_ssh::terminal::TerminalModel::new(40, 8, 10);
    for (label, symbols) in rows {
        terminal.process(format!("{label}  \x1b[38;2;30;210;80m{symbols}\x1b[0m\r\n").as_bytes());
    }
    terminal.process("🬀🬁\x1b[31m🬂\x1b[0m\r\n\x1b[7m<0001fb00>\x1b[27m".as_bytes());
    let rendered = render_terminal(terminal.snapshot(), settings());

    for (line, (label, symbols)) in rows.into_iter().enumerate() {
        let start_column = label.chars().count() * 2 + 2;
        let symbol_count = symbols.chars().count();
        assert_eq!(
            terminal.selection_text(line, 0, line, start_column + symbol_count - 1),
            format!("{label}  {symbols}")
        );
        let runs = &rendered.lines[line].runs;
        let mut symbol_runs = runs.iter().filter(|run| run.font_role == FontRole::Symbol);
        for (index, symbol) in symbols.split(' ').enumerate() {
            let run = symbol_runs.next().unwrap();
            assert_eq!(run.text, symbol);
            assert_eq!((run.column, run.cells), (start_column + index * 2, 1));
            assert_eq!(run.foreground, RgbColor::new(30, 210, 80));
            assert!(run.fixed_spacing);
        }
        assert!(symbol_runs.next().is_none());
    }
    let contiguous = &rendered.lines[5].runs;
    assert_eq!(
        (contiguous[0].text.as_str(), contiguous[0].cells),
        ("🬀🬁", 2)
    );
    assert_eq!(contiguous[1].text, "🬂");
    assert_ne!(contiguous[0].foreground, contiguous[1].foreground);

    let shell_echo = &rendered.lines[6].runs[0];
    assert_eq!(shell_echo.text, "<0001fb00>");
    assert_eq!(shell_echo.font_role, FontRole::Primary);
    assert_eq!(shell_echo.cells, 10);
}

#[test]
fn text_symbol_fallback_keeps_program_colors_and_original_characters() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(80, 3, 10);
    let text = "↳⎿↳✳✻·✻✽✻✶·";
    terminal.process(format!("{text}\x1b[38;2;225;40;60m⏺\x1b[38;2;30;210;80m⏺\x1b[0m").as_bytes());
    let before = terminal.snapshot();
    let cursor = before.cursor_column;
    let copied = terminal.selection_text(0, 0, 0, cursor);
    let rendered = render_terminal(before, settings());
    let runs = &rendered.lines[0].runs;
    let circles = runs
        .iter()
        .filter(|run| run.text == "⏺")
        .collect::<Vec<_>>();
    assert_eq!(circles.len(), 2);
    assert_eq!(circles[0].foreground, RgbColor::new(225, 40, 60));
    assert_eq!(circles[1].foreground, RgbColor::new(30, 210, 80));
    assert!(circles.iter().all(|run| !run.geometry.symbol.is_empty()));
    assert!(
        runs.iter()
            .filter(|run| matches!(run.text.as_str(), "↳" | "⎿"))
            .all(|run| !run.geometry.symbol.is_empty())
    );
    assert!(
        runs.iter()
            .filter(|run| !matches!(run.text.as_str(), "⏺" | "↳" | "⎿"))
            .all(|run| run.geometry.is_empty())
    );
    let joined = runs.iter().map(|run| run.text.as_str()).collect::<String>();
    assert_eq!(joined.trim_end(), format!("{text}⏺⏺"));
    assert_eq!(terminal.snapshot().cursor_column, cursor);
    assert_eq!(terminal.selection_text(0, 0, 0, cursor), copied);
}

#[test]
fn hermes_mirror_output_survives_wrapping_and_arbitrary_input_chunks() {
    let text = "  \x1b[38;2;230;190;70m⎿\x1b[0m  for: NotoSansCJK, NotoSerifCJK, SourceSans3, SourceSerif4, STIX — all from raw.githubusercontent.com.\r\n\
                Other domestic mirrors for these exact files:\r\n\
                  ⎿  - jsdelivr alternative: fastly.jsdelivr.net\r\n\
                  ↳ 中文 Thought for 4s\r\n\
                P- npmmirror binaries: no.\r\n\
                \x1b[?2026h\x1b[20;1H\x1b[2KTry a batch of candidates against STIX-LICENSE.txt\x1b[?2026l";
    for columns in [40, 80, 120] {
        let mut whole = ax_ssh::terminal::TerminalModel::new(columns, 24, 10);
        whole.process(text.as_bytes());
        let expected = whole.snapshot();
        let expected_cursor = (expected.cursor_row, expected.cursor_column);
        let expected_render = render_terminal(expected, settings());
        let expected_copy = whole.selection_text(0, 0, 23, columns);
        assert!(expected_copy.contains("⎿"));
        assert!(expected_copy.contains("P- npmmirror"));
        assert!(expected_copy.contains("中文 Thought for 4s"));
        for chunk_size in [1, 2, 3, 7, 31] {
            let mut chunked = ax_ssh::terminal::TerminalModel::new(columns, 24, 10);
            for chunk in text.as_bytes().chunks(chunk_size) {
                chunked.process(chunk);
            }
            let actual = chunked.snapshot();
            assert_eq!(
                (actual.cursor_row, actual.cursor_column),
                expected_cursor,
                "columns={columns}, chunk_size={chunk_size}"
            );
            assert_eq!(chunked.selection_text(0, 0, 23, columns), expected_copy);
            let rendered = render_terminal(actual, settings());
            assert_eq!(rendered.lines.len(), expected_render.lines.len());
            for (actual, expected) in rendered.lines.iter().zip(&expected_render.lines) {
                assert_eq!(actual.runs.len(), expected.runs.len());
                for (actual, expected) in actual.runs.iter().zip(&expected.runs) {
                    assert_eq!(actual.text, expected.text);
                    assert_eq!(actual.column, expected.column);
                    assert_eq!(actual.cells, expected.cells);
                    assert_eq!(actual.foreground, expected.foreground);
                    assert_eq!(actual.font_role, expected.font_role);
                    assert_eq!(actual.fixed_spacing, expected.fixed_spacing);
                }
                assert_eq!(actual.backgrounds, expected.backgrounds);
            }
            let prefix = rendered.lines[0]
                .runs
                .iter()
                .find(|run| run.text == "⎿")
                .unwrap();
            assert_eq!((prefix.column, prefix.cells), (2, 1));
            assert_eq!(prefix.foreground, RgbColor::new(230, 190, 70));
        }
    }
}

#[test]
fn terminal_geometry_preserves_text_colors_and_protocol_cell_positions() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(80, 3, 10);
    let text = "┌─┬┐\r\n│▁█▉░▒▓▖\u{e0b0}\u{e0b1}中";
    terminal.process(text.as_bytes());
    let copy = terminal.selection_text(0, 0, 1, 12);
    let before = terminal.snapshot();
    let position = (before.cursor_row, before.cursor_column);
    let rendered = render_terminal(before, settings());
    assert!(!rendered.lines[0].runs[0].geometry.light.is_empty());
    assert_eq!(rendered.lines[0].runs[0].text, "┌─┬┐");
    assert!(
        rendered.lines[1]
            .runs
            .iter()
            .any(|run| run.text.contains('\u{e0b0}') && !run.geometry.fill.is_empty())
    );
    let han = rendered.lines[1]
        .runs
        .iter()
        .find(|run| run.text == "中")
        .unwrap();
    assert_eq!((han.column, han.cells), (10, 2));
    assert!(han.geometry.is_empty());
    assert_eq!(terminal.selection_text(0, 0, 1, 12), copy);
    let after = terminal.snapshot();
    assert_eq!((after.cursor_row, after.cursor_column), position);

    terminal.process("\r\x1b[2K\x1b[31;7m█\x1b[0m".as_bytes());
    let rendered = render_terminal(terminal.snapshot(), settings());
    let run = &rendered.lines[1].runs[0];
    assert!(!run.geometry.fill.is_empty());
    assert_eq!(run.foreground, settings().default_background);
    assert_ne!(run.background, settings().default_background);
}

#[test]
fn solid_box_junctions_keep_each_edge_weight_in_ansi_runs() {
    let junctions: String = ('┌'..='╋').collect();
    let mut terminal = ax_ssh::terminal::TerminalModel::new(80, 3, 10);
    terminal.process(format!("{junctions}\r\n\x1b[31m┝\x1b[32m┿\x1b[0m").as_bytes());
    let rendered = render_terminal(terminal.snapshot(), settings());
    let runs = &rendered.lines[0].runs;
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].text, junctions);
    assert_eq!(runs[0].cells, junctions.chars().count());

    let runs = &rendered.lines[1].runs;
    assert_eq!(runs[0].geometry.light, "M 64 64 L 64 0 M 64 64 L 64 128 ");
    assert_eq!(runs[0].geometry.heavy, "M 64 64 L 128 64 ");
    assert_eq!(runs[1].geometry.light, runs[0].geometry.light);
    assert_eq!(runs[1].geometry.heavy, "M 64 64 L 0 64 M 64 64 L 128 64 ");
    assert_ne!(runs[0].foreground, runs[1].foreground);
    assert_eq!(terminal.selection_text(1, 0, 1, 1), "┝┿");
}

#[test]
fn box_samples_use_grid_paths_and_keep_their_source_columns() {
    let panels = [
        [
            "┌──────┬──────┐  ┏━━━━━━┳━━━━━━┓",
            "│      │      │  ┃      ┃      ┃",
            "├──────┼──────┤  ┣━━━━━━╋━━━━━━┫",
            "└──────┴──────┘  ┗━━━━━━┻━━━━━━┛",
        ],
        [
            "╔══════╦══════╗  ╭──────┬──────╮",
            "║      ║      ║  │      │      │",
            "╠══════╬══════╣  ├──────┼──────┤",
            "╚══════╩══════╝  ╰──────┴──────╯",
        ],
        [
            "╒══════╤══════╕  ┌┄┄┄┄┄┄┬┄┄┄┄┄┄┐",
            "│      │      │  ┆      ┆      ┆",
            "├──────┼──────┤  ├┄┄┄┄┄┄┼┄┄┄┄┄┄┤",
            "╘══════╧══════╛  └┄┄┄┄┄┄┴┄┄┄┄┄┄┘",
        ],
        [
            "┏━━━━━━┯━━━━━━┓  ╔══════╤══════╗",
            "┃      │      ┃  ║      │      ║",
            "┠──────┼──────┨  ╟──────┼──────╢",
            "┗━━━━━━┷━━━━━━┛  ╚══════╧══════╝",
        ],
    ];
    for rows in panels {
        let mut terminal = ax_ssh::terminal::TerminalModel::new(48, 5, 10);
        let source = rows.join("\r\n");
        terminal.process(format!("\x1b[38;2;30;210;80m{source}").as_bytes());
        let rendered = render_terminal(terminal.snapshot(), settings());
        for (index, row) in rows.into_iter().enumerate() {
            assert_eq!(terminal.selection_text(index, 0, index, 31), row);
            let runs = &rendered.lines[index].runs;
            for run in runs.iter().filter(|run| !run.text.is_ascii()) {
                assert!(
                    !run.geometry.light.is_empty() || !run.geometry.heavy.is_empty(),
                    "{}",
                    run.text
                );
                assert_eq!(run.cells, run.text.chars().count());
                assert_eq!(run.foreground, RgbColor::new(30, 210, 80));
                assert_eq!(
                    run.text,
                    row.chars()
                        .skip(run.column)
                        .take(run.cells)
                        .collect::<String>()
                );
            }
            assert_eq!(
                runs.iter()
                    .filter(|run| !run.text.is_ascii())
                    .map(|run| run.cells)
                    .sum::<usize>(),
                row.chars().filter(|ch| !ch.is_ascii()).count()
            );
        }
    }
}

#[test]
fn double_box_junctions_keep_two_rails_and_dashes_keep_their_own_gaps() {
    let path = |character| {
        let mut paths = geometry::GlyphPaths::default();
        assert!(paths.append(character, 0), "{character}");
        paths
    };
    assert_eq!(path('═').light, "M 0 56 L 128 56 M 128 72 L 0 72 ");
    assert_eq!(path('║').light, "M 48 128 L 48 0 M 80 0 L 80 128 ");
    assert_eq!(
        path('╔').light,
        "M 48 128 L 48 56 L 128 56 M 128 72 L 80 72 L 80 128 "
    );
    assert!(path('╟').light.contains("M 128 64 L 80 64"));
    assert!(path('╤').light.contains("M 64 128 L 64 72"));
    assert_eq!(path('╬').light.matches("M ").count(), 4);
    assert_eq!(path('╭').light, "M 64 128 V 96 Q 64 64 96 64 H 128 ");
    for (light, heavy, count) in [
        ('╌', '╍', 2),
        ('╎', '╏', 2),
        ('┄', '┅', 3),
        ('┆', '┇', 3),
        ('┈', '┉', 4),
        ('┊', '┋', 4),
    ] {
        assert_eq!(path(light).light.matches("M ").count(), count);
        assert_eq!(path(heavy).heavy.matches("M ").count(), count);
    }
    assert_eq!(
        path('┄').light,
        "M 14 64 L 28 64 M 56 64 L 71 64 M 99 64 L 114 64 "
    );
}

#[test]
fn geometry_uses_exact_eighths_and_keeps_unimplemented_glyphs_on_the_font_path() {
    let mut paths = geometry::GlyphPaths::default();
    assert!(paths.append('▁', 0));
    assert!(paths.fill.contains("M 0 112 h 128 v 16"));
    let mut paths = geometry::GlyphPaths::default();
    assert!(paths.append('▉', 1));
    assert!(paths.fill.contains("M 128 0 h 112 v 128"));
    let mut paths = geometry::GlyphPaths::default();
    assert!(paths.append('┌', 0));
    assert!(paths.light.contains("L 128 64"));
    assert!(paths.light.contains("L 64 128"));
    assert!(!paths.append('╱', 1));
    assert!(!paths.append('中', 1));
    assert!(!paths.append('😀', 1));
}

fn snapshot(style: TerminalStyle) -> TerminalSnapshot {
    TerminalSnapshot {
        fixed_columns: None,
        lines: vec![Arc::new(TerminalStyledLine {
            revision: 1,
            size: Default::default(),
            runs: vec![TerminalStyledRun {
                text: "x".into(),
                column: 0,
                cells: 1,
                style,
                hyperlink: None,
            }],
            ..Default::default()
        })],
        dirty_rows: vec![0],
        full_refresh: true,
        max_columns: 1,
        cursor_row: 0,
        cursor_column: 1,
        cursor_cells: 1,
        cursor_visible: true,
        cursor_shape: ax_ssh::terminal::TerminalCursorShape::Block,
        cursor_blinking: false,
        foreground_color: TerminalColor::Default,
        background_color: TerminalColor::Default,
        cursor_color: TerminalColor::Default,
        cursor_text: " ".into(),
        display_offset: 0,
        viewport_mode: ax_ssh::terminal::TerminalViewportMode::Follow,
        pointer_shape: ax_ssh::terminal::TerminalPointerShape::Text,
        mouse_reporting: Default::default(),
        mouse_button_reporting_active: false,
        mouse_wheel_reporting_active: false,
        bell_revision: 0,
    }
}

fn settings() -> TerminalRenderSettings {
    TerminalRenderSettings {
        color_scheme: TerminalColorScheme::Dark,
        default_foreground: RgbColor::new(204, 204, 204),
        default_background: RgbColor::new(30, 30, 30),
        selection_background: RgbColor::new(38, 79, 120),
        text_brightness: 1.0,
        bright_bold_text: true,
        semantic_highlighting: false,
        semantic_colors: SemanticColorOverrides::default(),
    }
}

fn semantic_settings() -> TerminalRenderSettings {
    TerminalRenderSettings {
        semantic_highlighting: true,
        ..settings()
    }
}

#[test]
fn inverse_space_cursors_survive_parsing_and_rendering_with_the_native_cursor_hidden() {
    for (prefix, column) in [("", 0), ("dfa1", 4), ("中文", 4)] {
        let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
        terminal.process(format!("\x1b[?25l{prefix}\x1b[7m \x1b[27m").as_bytes());
        let source = terminal.snapshot();
        assert!(!source.cursor_visible);
        let rendered = render_terminal(source, settings());
        assert_eq!(
            rendered.lines[0].backgrounds,
            vec![RenderedTerminalBackgroundRun {
                column,
                cells: 1,
                background: settings().default_foreground,
            }],
            "the inverse space after {prefix:?} must remain a visible block"
        );

        terminal.process(b"\r\x1b[2K\x1b[7mX\x1b[27m");
        let occupied = render_terminal(terminal.snapshot(), settings());
        assert_eq!(occupied.lines[0].backgrounds[0].column, 0);
        terminal.process(b"\r\x1b[2K\x1b[7m \x1b[27m");
        let blank = terminal.snapshot();
        assert!(blank.dirty_rows.contains(&0));
        assert_eq!(
            render_terminal(blank, settings()).lines[0].backgrounds,
            occupied.lines[0].backgrounds,
            "moving from an inverse letter to an inverse space keeps its background"
        );

        terminal.process(b"\r\x1b[2K");
        let cleared = render_terminal(terminal.snapshot(), settings());
        assert!(cleared.lines[0].backgrounds.is_empty());
        assert!(
            cleared.lines[0].runs.is_empty(),
            "plain blank rows stay compact"
        );
    }
}

#[test]
fn terminal_local_default_background_overrides_the_theme_surface() {
    let mut source = snapshot(TerminalStyle::default());
    source.background_color = TerminalColor::Rgb {
        red: 0x65,
        green: 0x43,
        blue: 0x21,
    };

    let rendered = render_terminal(source, settings());
    assert_eq!(rendered.background, RgbColor::new(0x65, 0x43, 0x21));
}

#[test]
fn sgr_underline_color_overrides_the_text_foreground_for_decorations() {
    let rendered = render_terminal(
        snapshot(TerminalStyle {
            underline: true,
            underline_style: TerminalUnderlineStyle::Curly,
            underline_color: Some(TerminalColor::Rgb {
                red: 1,
                green: 2,
                blue: 3,
            }),
            ..TerminalStyle::default()
        }),
        settings(),
    );

    assert_eq!(
        rendered.lines[0].decorations[0].foreground,
        RgbColor::new(1, 2, 3)
    );
}

fn snapshot_line(runs: Vec<TerminalStyledRun>) -> TerminalSnapshot {
    TerminalSnapshot {
        fixed_columns: None,
        lines: vec![Arc::new(TerminalStyledLine {
            revision: 1,
            size: Default::default(),
            runs,
            ..Default::default()
        })],
        dirty_rows: vec![0],
        full_refresh: true,
        max_columns: 128,
        cursor_row: 0,
        cursor_column: 0,
        cursor_cells: 1,
        cursor_visible: false,
        cursor_shape: ax_ssh::terminal::TerminalCursorShape::Block,
        cursor_blinking: false,
        foreground_color: TerminalColor::Default,
        background_color: TerminalColor::Default,
        cursor_color: TerminalColor::Default,
        cursor_text: String::new(),
        display_offset: 0,
        viewport_mode: ax_ssh::terminal::TerminalViewportMode::Follow,
        pointer_shape: ax_ssh::terminal::TerminalPointerShape::Text,
        mouse_reporting: Default::default(),
        mouse_button_reporting_active: false,
        mouse_wheel_reporting_active: false,
        bell_revision: 0,
    }
}

#[test]
fn non_ascii_runs_preserve_terminal_cell_spans() {
    let rendered = render_terminal(
        snapshot_line(vec![
            TerminalStyledRun {
                text: "中".into(),
                column: 0,
                cells: 2,
                style: TerminalStyle::default(),
                hyperlink: None,
            },
            TerminalStyledRun {
                text: "┌".into(),
                column: 2,
                cells: 1,
                style: TerminalStyle::default(),
                hyperlink: None,
            },
            plain_run("A", 3),
        ]),
        settings(),
    );
    let runs = &rendered.lines[0].runs;

    assert_eq!(
        runs.iter()
            .map(|run| (run.text.as_str(), run.column, run.cells))
            .collect::<Vec<_>>(),
        vec![("中", 0, 2), ("┌", 2, 1), ("A", 3, 1)],
    );
}

#[test]
fn compact_spans_omit_default_backgrounds_and_merge_adjacent_decorations() {
    let default_background = settings().default_background;
    let accent_background = RgbColor::new(80, 30, 20);
    let foreground = settings().default_foreground;
    let run = |column, background, underline, strikethrough| RenderedTerminalRun {
        text_size: 0,
        text: "x".into(),
        hyperlink: None,
        column,
        cells: 1,
        foreground,
        background,
        decoration_foreground: foreground,
        bold: false,
        italic: false,
        blink: TerminalBlink::None,
        underline,
        underline_style: if underline {
            TerminalUnderlineStyle::Single
        } else {
            TerminalUnderlineStyle::None
        },
        strikethrough,
        font_role: FontRole::Primary,
        fixed_spacing: false,
        geometry: Default::default(),
    };
    let runs = [
        run(0, default_background, false, false),
        run(1, accent_background, true, false),
        run(2, accent_background, true, false),
        run(4, accent_background, false, true),
    ];

    assert_eq!(
        merged_background_runs(&runs, default_background),
        vec![
            RenderedTerminalBackgroundRun {
                column: 1,
                cells: 2,
                background: accent_background,
            },
            RenderedTerminalBackgroundRun {
                column: 4,
                cells: 1,
                background: accent_background,
            },
        ]
    );
    assert_eq!(
        compact_decoration_runs(&runs),
        vec![
            RenderedTerminalDecorationRun {
                column: 1,
                cells: 2,
                foreground,
                underline_style: TerminalUnderlineStyle::Single,
                strikethrough: false,
                blink: TerminalBlink::None,
            },
            RenderedTerminalDecorationRun {
                column: 4,
                cells: 1,
                foreground,
                underline_style: TerminalUnderlineStyle::None,
                strikethrough: true,
                blink: TerminalBlink::None,
            },
        ]
    );
}

#[test]
fn blinking_spans_keep_separate_glyphs_and_decorations_but_merge_backgrounds() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    terminal.process("\x1b[41;4;5m┌\x1b[6m─\x1b[25m┐".as_bytes());
    let rendered = render_terminal(terminal.snapshot(), settings());
    let line = &rendered.lines[0];
    assert_eq!(line.backgrounds.len(), 1);
    assert_eq!(line.backgrounds[0].cells, 3);
    assert_eq!(
        line.decorations.len(),
        3,
        "different blink phases cannot merge"
    );
    for (index, blink) in [
        TerminalBlink::Slow,
        TerminalBlink::Rapid,
        TerminalBlink::None,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(line.runs[index].blink, blink);
        assert_eq!(line.runs[index].column, index);
        assert!(!line.runs[index].geometry.is_empty());
        assert_eq!(line.decorations[index].blink, blink);
    }
    assert_eq!(terminal.selection_text(0, 0, 0, 2), "┌─┐");
}

#[test]
fn sixteen_color_pairs_resolve_to_the_declared_palette_after_attribute_resets() {
    let palette = TerminalPalette::for_scheme(settings().color_scheme);
    for foreground in 0..16_usize {
        for background in 0..16_usize {
            let mut terminal = ax_ssh::terminal::TerminalModel::new(10, 3, 10);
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
            terminal.process(format!("\x1b[{fg};{bg}mA\x1b[7mB\x1b[27mC\x1b[39;49mD").as_bytes());
            let rendered = render_terminal(terminal.snapshot(), settings());
            let run_for = |text: &str| {
                rendered.lines[0]
                    .runs
                    .iter()
                    .find(|run| run.text.contains(text))
                    .unwrap()
            };
            assert_eq!(run_for("A").foreground, palette.ansi[foreground]);
            assert_eq!(run_for("A").background, palette.ansi[background]);
            assert_eq!(run_for("B").foreground, palette.ansi[background]);
            assert_eq!(run_for("B").background, palette.ansi[foreground]);
            assert_eq!(run_for("C").foreground, palette.ansi[foreground]);
            assert_eq!(run_for("D").foreground, settings().default_foreground);
            assert_eq!(run_for("D").background, settings().default_background);
        }
    }
}

#[test]
fn screen_reverse_colors_preserve_explicit_rgb_and_sgr_inverse() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 4, 10);
    terminal.set_query_palette(TerminalRenderer::new(settings()).query_palette());
    terminal.process(
        b"A\x1b[7mB\x1b[27;30;47mC\x1b[90;107mD\x1b[31;44mE\x1b[38;2;1;2;3;48;2;4;5;6mF\x1b[0m",
    );
    let before = terminal.snapshot();
    terminal.process(b"\x1b[?5h");
    let reversed = render_terminal(terminal.snapshot(), settings());
    assert_eq!(reversed.foreground, settings().default_background);
    assert_eq!(reversed.background, settings().default_foreground);
    assert!(
        reversed.lines[1].runs.is_empty(),
        "blank rows use the reversed canvas"
    );
    let palette = TerminalPalette::for_scheme(settings().color_scheme);
    let run_for = |text: &str| {
        reversed.lines[0]
            .runs
            .iter()
            .find(|run| run.text.contains(text))
            .unwrap()
    };
    for (text, foreground, background) in [
        (
            "A",
            settings().default_background,
            settings().default_foreground,
        ),
        (
            "B",
            settings().default_foreground,
            settings().default_background,
        ),
        ("C", palette.ansi[7], palette.ansi[0]),
        ("D", palette.ansi[15], palette.ansi[8]),
        ("E", palette.ansi[1], palette.ansi[4]),
        ("F", RgbColor::new(1, 2, 3), RgbColor::new(4, 5, 6)),
    ] {
        assert_eq!(
            (run_for(text).foreground, run_for(text).background),
            (foreground, background),
            "{text}"
        );
    }
    terminal.process(b"\x1b[?5l");
    let restored = terminal.snapshot();
    assert_eq!(restored.lines[0].runs, before.lines[0].runs);
    assert_eq!(terminal.selection_text(0, 0, 0, 5), "ABCDEF");
}

#[test]
fn reversed_screen_refreshes_existing_rows_after_theme_and_osc_changes() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 4, 10);
    let mut palette = TerminalRenderer::new(settings()).query_palette();
    terminal.set_query_palette(palette);
    terminal.process(b"plain\x1b[?5h");
    let before = terminal.snapshot();
    palette.foreground = ax_ssh::terminal::TerminalQueryColor {
        red: 180,
        green: 160,
        blue: 140,
    };
    palette.background = ax_ssh::terminal::TerminalQueryColor {
        red: 20,
        green: 30,
        blue: 40,
    };
    terminal.set_query_palette(palette);
    let changed = terminal.snapshot();
    assert!(changed.dirty_rows.contains(&0));
    assert_ne!(changed.lines[0].revision, before.lines[0].revision);
    let rendered = render_terminal(changed, settings());
    assert_eq!(rendered.foreground, RgbColor::new(20, 30, 40));
    assert_eq!(rendered.background, RgbColor::new(180, 160, 140));
    assert_eq!(rendered.lines[0].runs[0].foreground, rendered.foreground);

    terminal.process(b"\x1b]10;#123456\x07\x1b]11;#654321\x07\x1b]12;#112233\x07");
    let source = terminal.snapshot();
    let renderer = TerminalRenderer::with_terminal_defaults(
        settings(),
        source.foreground_color,
        source.background_color,
    );
    assert_eq!(
        renderer.cursor_color(source.cursor_color),
        RgbColor::new(17, 34, 51)
    );
    let rendered = render_terminal(source, settings());
    assert_eq!(rendered.foreground, RgbColor::new(101, 67, 33));
    assert_eq!(rendered.background, RgbColor::new(18, 52, 86));
    assert_eq!(rendered.lines[0].runs[0].foreground, rendered.foreground);
    assert_eq!(
        terminal.process_with_responses(b"\x1b]10;?\x07\x1b]11;?\x07"),
        [
            b"\x1b]10;rgb:1212/3434/5656\x07".as_slice(),
            b"\x1b]11;rgb:6565/4343/2121\x07",
        ]
    );
}

fn plain_run(text: &str, column: usize) -> TerminalStyledRun {
    TerminalStyledRun {
        text: text.to_owned(),
        column,
        cells: text.len(),
        style: TerminalStyle::default(),
        hyperlink: None,
    }
}

#[test]
fn semantic_highlights_cover_standard_severities_and_contextual_http() {
    let text = "INFO HTTP/1.1 200 OK https://example.test HTTP/2 302 http_status=404 WARN HTTP/3 503 ERROR /srv/log";
    let rendered = render_terminal(snapshot_line(vec![plain_run(text, 0)]), semantic_settings());
    let runs = &rendered.lines[0].runs;
    let run_for = |text: &str| {
        runs.iter()
            .find(|run| run.text == text)
            .unwrap_or_else(|| panic!("missing semantic run {text:?}"))
    };
    let run_containing = |text: &str| {
        runs.iter()
            .find(|run| run.text.contains(text))
            .unwrap_or_else(|| panic!("missing semantic text {text:?}"))
    };
    let palette = SemanticPalette::for_terminal(
        &TerminalPalette::for_scheme(TerminalColorScheme::Dark),
        SemanticColorOverrides::default(),
    );

    assert_eq!(
        run_containing("https://example.test").foreground,
        settings().default_foreground
    );
    assert_eq!(
        run_containing("/srv/log").foreground,
        settings().default_foreground
    );
    assert_eq!(run_for("INFO").foreground, palette.info);
    assert_eq!(run_for("200").foreground, palette.success);
    assert_eq!(
        run_containing("OK").foreground,
        settings().default_foreground
    );
    assert_eq!(run_for("302").foreground, palette.info);
    assert_eq!(run_for("404").foreground, palette.warning);
    assert_eq!(run_for("WARN").foreground, palette.warning);
    assert_eq!(run_for("503").foreground, palette.error);
    assert_eq!(run_for("ERROR").foreground, palette.error);
}

#[test]
fn semantic_highlights_apply_to_real_default_terminal_cells() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(128, 3, 10);
    terminal.process(b"INFO HTTP/1.1 200 OK ERROR https://example.test /srv/log");
    let snapshot = terminal.snapshot();
    let source_runs = &snapshot.lines[0].runs;
    assert_eq!(source_runs.len(), 1);
    assert_eq!(source_runs[0].style, TerminalStyle::default());

    let rendered = render_terminal(snapshot, semantic_settings());
    let runs = &rendered.lines[0].runs;
    let run_for = |text: &str| {
        runs.iter()
            .find(|run| run.text == text)
            .unwrap_or_else(|| panic!("missing rendered run {text:?}"))
    };
    let run_containing = |text: &str| {
        runs.iter()
            .find(|run| run.text.contains(text))
            .unwrap_or_else(|| panic!("missing rendered text {text:?}"))
    };
    let palette = SemanticPalette::for_terminal(
        &TerminalPalette::for_scheme(TerminalColorScheme::Dark),
        SemanticColorOverrides::default(),
    );

    assert_eq!(run_for("INFO").foreground, palette.info);
    assert_eq!(run_for("200").foreground, palette.success);
    assert_eq!(
        run_containing("OK").foreground,
        settings().default_foreground
    );
    assert_eq!(run_for("ERROR").foreground, palette.error);
    assert_eq!(
        run_containing("https://example.test").foreground,
        settings().default_foreground
    );
    assert_eq!(
        run_containing("/srv/log").foreground,
        settings().default_foreground
    );
}

#[test]
fn semantic_highlights_are_boundary_aware_and_preserve_ansi_runs() {
    let text = "terror error 2000 200 HTTP/1.1 200";
    let ansi_style = TerminalStyle {
        foreground: TerminalColor::Indexed(4),
        ..TerminalStyle::default()
    };
    let rendered = render_terminal(
        snapshot_line(vec![
            plain_run(text, 0),
            TerminalStyledRun {
                text: " ERROR".to_owned(),
                column: text.len(),
                cells: 6,
                style: ansi_style,
                hyperlink: None,
            },
        ]),
        semantic_settings(),
    );
    let runs = &rendered.lines[0].runs;
    let terror = runs
        .iter()
        .find(|run| run.text.starts_with("terror"))
        .unwrap();
    let error = runs.iter().find(|run| run.text == "error").unwrap();
    let number = runs
        .iter()
        .find(|run| run.text.contains("2000 200"))
        .unwrap();
    let status = runs.iter().find(|run| run.text == "200").unwrap();
    let ansi = runs.iter().find(|run| run.text == " ERROR").unwrap();

    assert_eq!(terror.foreground, settings().default_foreground);
    assert_eq!(
        error.foreground,
        SemanticPalette::for_terminal(
            &TerminalPalette::for_scheme(TerminalColorScheme::Dark),
            SemanticColorOverrides::default(),
        )
        .error
    );
    assert_eq!(number.foreground, settings().default_foreground);
    assert_eq!(
        status.foreground,
        SemanticPalette::for_terminal(
            &TerminalPalette::for_scheme(TerminalColorScheme::Dark),
            SemanticColorOverrides::default(),
        )
        .success
    );
    assert_eq!(
        ansi.foreground,
        resolve_style_colors(
            ansi_style,
            &TerminalPalette::for_scheme(TerminalColorScheme::Dark),
            &settings(),
        )
        .0
    );
}

#[test]
fn semantic_highlighting_is_disabled_by_default() {
    let rendered = render_terminal(
        snapshot_line(vec![plain_run("INFO ERROR https://example.test", 0)]),
        settings(),
    );

    assert_eq!(rendered.lines[0].runs.len(), 1);
    assert_eq!(
        rendered.lines[0].runs[0].foreground,
        settings().default_foreground
    );
}

#[test]
fn semantic_highlighting_preserves_explicit_and_special_terminal_styles() {
    for style in [
        TerminalStyle {
            foreground: TerminalColor::Indexed(1),
            ..TerminalStyle::default()
        },
        TerminalStyle {
            foreground: TerminalColor::Indexed(196),
            ..TerminalStyle::default()
        },
        TerminalStyle {
            foreground: TerminalColor::Rgb {
                red: 12,
                green: 34,
                blue: 56,
            },
            ..TerminalStyle::default()
        },
        TerminalStyle {
            background: TerminalColor::Indexed(4),
            ..TerminalStyle::default()
        },
        TerminalStyle {
            inverse: true,
            ..TerminalStyle::default()
        },
        TerminalStyle {
            dim: true,
            ..TerminalStyle::default()
        },
        TerminalStyle {
            hidden: true,
            ..TerminalStyle::default()
        },
    ] {
        let source = TerminalStyledRun {
            style,
            ..plain_run("ERROR HTTP/1.1 200", 7)
        };
        let baseline = render_terminal(snapshot_line(vec![source.clone()]), settings());
        let rendered = render_terminal(snapshot_line(vec![source]), semantic_settings());
        assert_eq!(rendered.lines[0].runs.len(), 1, "{style:?}");
        assert_eq!(
            rendered.lines[0].runs[0].foreground, baseline.lines[0].runs[0].foreground,
            "{style:?}"
        );
        assert_eq!(
            rendered.lines[0].runs[0].background, baseline.lines[0].runs[0].background,
            "{style:?}"
        );
    }
}

#[test]
fn semantic_highlighting_keeps_bounded_ascii_cell_geometry() {
    let text = "prefix ERROR HTTP/1.1 200 suffix";
    let rendered = render_terminal(snapshot_line(vec![plain_run(text, 7)]), semantic_settings());
    let runs = &rendered.lines[0].runs;
    assert_eq!(
        runs.iter().map(|run| run.text.as_str()).collect::<String>(),
        text
    );
    assert_eq!(runs.iter().map(|run| run.cells).sum::<usize>(), text.len());
    let mut column = 7;
    for run in runs {
        assert_eq!(run.column, column);
        column += run.cells;
    }

    let within_limit = format!("{} ERROR", "x".repeat(MAX_SEMANTIC_HIGHLIGHT_BYTES - 6));
    assert!(
        !semantic_highlight_spans(&within_limit, within_limit.len(), TerminalStyle::default())
            .is_empty()
    );
    let beyond_limit = format!("{within_limit} ");
    assert!(
        semantic_highlight_spans(&beyond_limit, beyond_limit.len(), TerminalStyle::default())
            .is_empty()
    );
    assert!(semantic_highlight_spans("中文 ERROR", 9, TerminalStyle::default()).is_empty());
    assert!(semantic_highlight_spans("ERROR", 4, TerminalStyle::default()).is_empty());
}

#[test]
fn configured_semantic_colors_are_brightened_after_selection() {
    let overrides = SemanticColorOverrides {
        success: Some(RgbColor::new(37, 211, 139)),
        info: Some(RgbColor::new(116, 177, 255)),
        warning: Some(RgbColor::new(255, 210, 77)),
        error: Some(RgbColor::new(255, 114, 114)),
    };
    let rendered = render_terminal(
        snapshot_line(vec![plain_run(
            "INFO HTTP/1.1 200 OK https://example.test HTTP/2 302 http_status=404 WARN HTTP/3 503 ERROR /srv/log",
            0,
        )]),
        TerminalRenderSettings {
            text_brightness: 1.20,
            semantic_highlighting: true,
            semantic_colors: overrides,
            ..settings()
        },
    );
    let runs = &rendered.lines[0].runs;
    let run_for = |text: &str| {
        runs.iter()
            .find(|run| run.text == text)
            .unwrap_or_else(|| panic!("missing semantic run {text:?}"))
    };
    let run_containing = |text: &str| {
        runs.iter()
            .find(|run| run.text.contains(text))
            .unwrap_or_else(|| panic!("missing semantic text {text:?}"))
    };

    assert_eq!(
        run_containing("https://example.test").foreground,
        adjust_text_foreground(settings().default_foreground, 1.20, false)
    );
    assert_eq!(
        run_for("INFO").foreground,
        adjust_text_foreground(overrides.info.unwrap(), 1.20, false)
    );
    assert_eq!(
        run_for("200").foreground,
        adjust_text_foreground(overrides.success.unwrap(), 1.20, false)
    );
    assert_eq!(
        run_for("302").foreground,
        adjust_text_foreground(overrides.info.unwrap(), 1.20, false)
    );
    assert_eq!(
        run_for("WARN").foreground,
        adjust_text_foreground(overrides.warning.unwrap(), 1.20, false)
    );
    assert_eq!(
        run_for("ERROR").foreground,
        adjust_text_foreground(overrides.error.unwrap(), 1.20, false)
    );
}

#[test]
fn bold_standard_colors_use_bright_palette_when_enabled() {
    let rendered = render_terminal(
        snapshot(TerminalStyle {
            foreground: TerminalColor::Indexed(1),
            bold: true,
            ..TerminalStyle::default()
        }),
        settings(),
    );

    assert_eq!(
        rendered.lines[0].runs[0].foreground,
        RgbColor::new(255, 92, 87)
    );
}

#[test]
fn resolves_256_color_cube_and_inverse_background() {
    let rendered = render_terminal(
        snapshot(TerminalStyle {
            foreground: TerminalColor::Indexed(208),
            background: TerminalColor::Indexed(21),
            inverse: true,
            ..TerminalStyle::default()
        }),
        settings(),
    );

    assert_eq!(
        rendered.lines[0].runs[0].foreground,
        RgbColor::new(0, 0, 255)
    );
    assert_eq!(
        rendered.lines[0].runs[0].background,
        RgbColor::new(255, 135, 0)
    );
}

#[test]
fn theme_defaults_override_only_terminal_defaults() {
    let mut themed = settings();
    themed.default_foreground = RgbColor::new(170, 187, 204);
    themed.default_background = RgbColor::new(16, 32, 48);
    themed.selection_background = RgbColor::new(48, 64, 80);
    let default_rendered = render_terminal(snapshot(TerminalStyle::default()), themed);
    let indexed_rendered = render_terminal(
        snapshot(TerminalStyle {
            foreground: TerminalColor::Indexed(1),
            ..TerminalStyle::default()
        }),
        themed,
    );

    assert_eq!(default_rendered.foreground, RgbColor::new(170, 187, 204));
    assert_eq!(default_rendered.background, RgbColor::new(16, 32, 48));
    assert_eq!(
        default_rendered.selection_background,
        RgbColor::new(48, 64, 80)
    );
    assert_eq!(
        indexed_rendered.lines[0].runs[0].foreground,
        RgbColor::new(255, 92, 87)
    );
}

#[test]
fn fixed_dark_theme_schemes_use_axshell_ansi() {
    for scheme in [
        TerminalColorScheme::Dark,
        TerminalColorScheme::SolarizedDark,
        TerminalColorScheme::ArcticDark,
        TerminalColorScheme::TokyoDark,
        TerminalColorScheme::EmberDark,
        TerminalColorScheme::ForestDark,
    ] {
        assert_eq!(TerminalPalette::for_scheme(scheme).ansi, AXSHELL_DARK_ANSI);
    }
}

#[test]
fn neutral_brightness_preserves_all_foreground_sources_exactly() {
    for (color, expected) in [
        (TerminalColor::Default, RgbColor::new(204, 204, 204)),
        (TerminalColor::Indexed(1), RgbColor::new(255, 92, 87)),
        (TerminalColor::Indexed(208), RgbColor::new(255, 135, 0)),
        (
            TerminalColor::Rgb {
                red: 100,
                green: 120,
                blue: 140,
            },
            RgbColor::new(100, 120, 140),
        ),
    ] {
        let rendered = render_terminal(
            snapshot(TerminalStyle {
                foreground: color,
                ..TerminalStyle::default()
            }),
            settings(),
        );
        assert_eq!(rendered.lines[0].runs[0].foreground, expected);
    }
}

#[test]
fn brightness_adjusts_all_foreground_sources_but_not_surfaces_or_cursor() {
    let background = RgbColor::new(220, 230, 240);
    for color in [
        TerminalColor::Default,
        TerminalColor::Indexed(1),
        TerminalColor::Indexed(208),
        TerminalColor::Rgb {
            red: 100,
            green: 120,
            blue: 140,
        },
    ] {
        let rendered = render_terminal(
            snapshot(TerminalStyle {
                foreground: color,
                background: TerminalColor::Rgb {
                    red: background.red,
                    green: background.green,
                    blue: background.blue,
                },
                ..TerminalStyle::default()
            }),
            TerminalRenderSettings {
                text_brightness: 0.60,
                ..settings()
            },
        );
        assert_ne!(
            rendered.lines[0].runs[0].foreground,
            resolve_color(
                color,
                settings().default_foreground,
                &TerminalPalette::for_scheme(TerminalColorScheme::Dark),
            )
        );
        assert_eq!(rendered.lines[0].runs[0].background, background);
        assert_eq!(rendered.background, settings().default_background);
        assert_eq!(
            rendered.selection_background,
            settings().selection_background
        );
        assert_eq!(rendered.foreground, settings().default_foreground);
    }
}

#[test]
fn inverse_is_resolved_before_visible_foreground_brightness() {
    let rendered = render_terminal(
        snapshot(TerminalStyle {
            foreground: TerminalColor::Indexed(208),
            background: TerminalColor::Indexed(21),
            inverse: true,
            ..TerminalStyle::default()
        }),
        TerminalRenderSettings {
            text_brightness: 0.60,
            ..settings()
        },
    );
    let run = &rendered.lines[0].runs[0];

    assert_eq!(
        run.foreground,
        adjust_text_foreground(RgbColor::new(0, 0, 255), 0.60, false)
    );
    assert_eq!(run.background, RgbColor::new(255, 135, 0));
}

#[test]
fn dim_combines_with_brightness_in_the_final_foreground_adjustment() {
    let source = RgbColor::new(100, 120, 140);
    let rendered = render_terminal(
        snapshot(TerminalStyle {
            foreground: TerminalColor::Rgb {
                red: source.red,
                green: source.green,
                blue: source.blue,
            },
            dim: true,
            ..TerminalStyle::default()
        }),
        TerminalRenderSettings {
            text_brightness: 1.20,
            ..settings()
        },
    );

    assert_eq!(
        rendered.lines[0].runs[0].foreground,
        adjust_text_foreground(source, 1.20, true)
    );
    assert_ne!(
        rendered.lines[0].runs[0].foreground,
        adjust_text_foreground(source, 1.20, false)
    );
}

#[test]
fn osc_extensions_fractional_size_reaches_slint_without_merging_cells() {
    let mut terminal = ax_ssh::terminal::TerminalModel::new(20, 3, 10);
    terminal.process(b"a\x1b]66;n=1:d=2:w=1:h=2:v=1;bc\x07d");
    let rendered = render_terminal(terminal.snapshot(), settings());
    let row = crate::app::view::terminal_render_line(rendered.lines.into_iter().next().unwrap());
    assert_eq!(row.runs.row_count(), 3);
    let run = row.runs.row_data(1).unwrap();
    assert_eq!((run.column, run.cells, run.text.as_str()), (1, 1, "bc"));
    assert!(run.sized_text);
    assert_eq!(
        (run.text_scale, run.text_offset_x, run.text_offset_y),
        (0.5, 0.25, 0.5)
    );
    let following = row.runs.row_data(2).unwrap();
    assert_eq!((following.column, following.text.trim_end()), (2, "d"));
}
