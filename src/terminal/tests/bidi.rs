use super::*;

#[test]
fn bidi_keeps_protocol_and_copy_in_logical_order() {
    let text = "abc אבג 123";
    for chunk in [1, 3, text.len()] {
        let mut terminal = TerminalModel::new(20, 3, 10);
        for bytes in text.as_bytes().chunks(chunk) {
            terminal.process(bytes);
        }
        let response = terminal.process_with_responses(b"\x1b[1;5H\x1b[6n");
        assert_eq!(response, [b"\x1b[1;5R".to_vec()]);
        let snapshot = terminal.snapshot();
        let line = &snapshot.lines[0];
        assert_eq!(line.visual_to_logical, [0, 1, 2, 3, 8, 9, 10, 7, 6, 5, 4]);
        assert_eq!(snapshot.cursor_column, 4);
        assert_eq!(line.logical_to_visual[4], 10);
        assert_eq!(line.logical_to_visual[2..5], [2, 3, 10]);
        assert_eq!(terminal.selection_text(0, 2, 0, 4), "c א");
        assert_eq!(terminal.contents(), text);
        assert!(std::sync::Arc::ptr_eq(&terminal.snapshot().lines[0], line));
    }
}

#[test]
fn bidi_mirrors_punctuation_and_keeps_graphemes_styles_and_wide_spans() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("א(ב\u{05b0})\x1b[31mسلام\x1b[0m中".as_bytes());
    terminal.process(b"\x1b[1;4H");
    let snapshot = terminal.snapshot();
    let line = &snapshot.lines[0];
    let positions = line
        .runs
        .iter()
        .filter(|run| !run.text.trim().is_empty())
        .map(|run| (run.text.as_str(), run.column, run.cells))
        .collect::<Vec<_>>();
    assert_eq!(
        positions,
        [
            ("中", 0, 2),
            ("سلام", 2, 4),
            ("(", 6, 1),
            ("ב\u{05b0}", 7, 1),
            (")", 8, 1),
            ("א", 9, 1),
        ]
    );
    assert_eq!(line.runs[1].style.foreground, TerminalColor::Indexed(1));
    assert_eq!(&line.visual_to_logical[..2], &[8, 9]);
    assert_eq!(snapshot.cursor_text, "(");
    assert_eq!(terminal.selection_text(0, 0, 0, 9), "א(ב\u{05b0})سلام中");

    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("א👩\u{200d}💻ב".as_bytes());
    let snapshot = terminal.snapshot();
    let line = &snapshot.lines[0];
    assert_eq!(line.visual_to_logical, [3, 2, 1, 0]);
    assert_eq!(line.logical_to_visual, [3, 2, 1, 0]);
    assert!(
        line.runs
            .iter()
            .any(|run| { run.text == "👩\u{200d}💻" && run.column == 1 && run.cells == 2 })
    );
}

#[test]
fn bidi_soft_wrap_uses_history_and_hard_break_starts_a_new_paragraph() {
    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process("ABCDEFGHIJאב CD".as_bytes());
    let first_frame = terminal.snapshot();
    assert_eq!(first_frame.lines[1].visual_to_logical, [1, 0, 2, 3, 4]);
    terminal.process(b"\r\n\r\n");
    let scrolled = terminal.snapshot();
    assert_eq!(scrolled.lines[0].visual_to_logical, [1, 0, 2, 3, 4]);
    assert!(terminal.scroll(1));
    assert_eq!(
        terminal.snapshot().lines[1].visual_to_logical,
        [1, 0, 2, 3, 4]
    );

    let mut terminal = TerminalModel::new(10, 3, 10);
    terminal.process("ABCDEFGHIJ\r\nאב CD".as_bytes());
    assert_eq!(
        terminal.snapshot().lines[1].visual_to_logical,
        [3, 4, 2, 1, 0]
    );
    assert_eq!(terminal.selection_text(0, 0, 1, 9), "ABCDEFGHIJ\nאב CD");
}

#[test]
fn bidi_directional_controls_in_cells_affect_order_without_painting() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    let text = "A \u{202e}abc\u{202c} Z";
    terminal.process(text.as_bytes());
    let snapshot = terminal.snapshot();
    let line = &snapshot.lines[0];
    assert_eq!(line.visual_to_logical, [0, 1, 4, 3, 2, 5, 6]);
    assert!(
        line.runs
            .iter()
            .all(|run| !run.text.contains(['\u{202e}', '\u{202c}']))
    );
    assert_eq!(terminal.contents(), text);
}

#[test]
fn bidi_leading_mark_survives_output_chunks_and_reflow() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process("\u{200f}".as_bytes());
    terminal.process(b"123 abc");
    let first = terminal.snapshot();
    assert_eq!(first.lines[0].visual_to_logical, [4, 5, 6, 3, 0, 1, 2]);
    assert_eq!(first.cursor_column, 7);
    assert_eq!(terminal.selection_text(0, 0, 0, 6), "\u{200f}123 abc");
    assert_eq!(
        terminal.visible_row_text_at_cell(0, 0),
        Some(("\u{200f}123 abc".to_owned(), 1))
    );
    terminal.resize(10, 3);
    assert_eq!(
        terminal.snapshot().lines[0].visual_to_logical,
        first.lines[0].visual_to_logical
    );
    terminal.process(b"\x1b[1;1HX");
    assert_eq!(terminal.contents(), "X23 abc");
    assert!(terminal.snapshot().lines[0].visual_to_logical.is_empty());
}

#[test]
fn bidi_edit_recomputes_dependent_rows_and_bounds_long_paragraphs() {
    let mut terminal = TerminalModel::new(10, 70, 10);
    terminal.process("ABCDEFGHIJאב CD?????".as_bytes());
    let first = terminal.snapshot();
    assert_eq!(
        first.lines[1].visual_to_logical,
        [1, 0, 2, 3, 4, 5, 6, 7, 8, 9]
    );

    terminal.process(b"\x1b[1;1H");
    terminal.process("א".as_bytes());
    let edited = terminal.snapshot();
    assert!(edited.dirty_rows.contains(&1));
    assert_ne!(
        edited.lines[1].visual_to_logical,
        first.lines[1].visual_to_logical
    );

    terminal.process(b"\x1b[2;10H?");
    terminal.process("a".repeat(64 * 10).as_bytes());
    let long = terminal.snapshot();
    assert!(long.lines[0].visual_to_logical.is_empty());
    assert!(long.lines[1].visual_to_logical.is_empty());
}
