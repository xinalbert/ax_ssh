use super::*;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, NamedColor};

fn cell(terminal: &TerminalModel, row: i32, column: usize) -> &Cell {
    &terminal.term.grid()[Line(row)][Column(column)]
}

fn row(terminal: &TerminalModel, line: i32) -> String {
    (0..terminal.term.columns())
        .map(|column| cell(terminal, line, column).c)
        .collect()
}

fn assert_row(terminal: &TerminalModel, line: i32, expected: &str) {
    assert_eq!(
        row(terminal, line),
        format!("{expected:width$}", width = terminal.term.columns())
    );
}

#[test]
fn fill_and_erase_rectangles_parse_across_every_split_and_leave_the_cursor_in_place() {
    let input = b"\x1b[3;6H\x1b[31;44m\x1b[88;1;2;2;4$x\x1b[1;3;1;4$z\x1b[6n";
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(8, 4, 10);
        let mut replies = terminal.process_with_responses(&input[..split]);
        replies.extend(terminal.process_with_responses(&input[split..]));
        assert_eq!(replies, [b"\x1b[3;6R"]);
        assert_row(&terminal, 0, " X");
        assert_row(&terminal, 1, " XXX");
        assert_eq!(cell(&terminal, 0, 1).fg, Color::Named(NamedColor::Red));
        assert_eq!(
            cell(&terminal, 0, 2).fg,
            Color::Named(NamedColor::Foreground)
        );
        assert_eq!(cell(&terminal, 0, 2).bg, Color::Named(NamedColor::Blue));
    }
}

#[test]
fn overlapping_copy_uses_original_source_cells_in_both_directions() {
    let mut terminal = TerminalModel::new(8, 4, 10);
    terminal.process(b"abcdef\r\nABCDEF\r\n123456\x1b[1;1;2;4;1;2;3;1$v");
    assert_row(&terminal, 1, "ABabcd");
    assert_row(&terminal, 2, "12ABCD");
    terminal.process(b"\x1b[2;3;3;6;0;1;1;0$v\x1b[1;1;1;4;1;1;3;1$v");
    assert_row(&terminal, 0, "ababcd");
    assert_row(&terminal, 1, "ABCDcd");
}

#[test]
fn rectangle_copy_preserves_style_combining_protection_and_link() {
    let mut terminal = TerminalModel::new(12, 4, 10);
    terminal.process(b"\x1b[1\"q\x1b[31m\x1b]8;id=one;https://example.com\x07");
    terminal.process("e\u{301}中".as_bytes());
    terminal.process(b"\x1b[1;1;1;3;1;2;3;1$v\x1b[2;3;2;5${");
    assert_eq!(cell(&terminal, 0, 0), cell(&terminal, 1, 2));
    assert_eq!(cell(&terminal, 1, 3).c, '中');
    assert!(
        cell(&terminal, 1, 4)
            .flags
            .contains(Flags::WIDE_CHAR_SPACER)
    );
    assert_eq!(
        terminal.hyperlink_at_cell(1, 3).map(|target| target.0),
        Some("https://example.com".to_owned())
    );
}

#[test]
fn selective_rectangle_erase_keeps_style_and_protected_wide_glyphs() {
    let mut terminal = TerminalModel::new(8, 4, 10);
    terminal.process(b"\x1b[31;44;4m\x1b[1\"q");
    terminal.process("中".as_bytes());
    terminal.process(b"\x1b[2\"q\x1b]8;;https://example.com\x07");
    terminal.process("文x\u{301}".as_bytes());
    terminal.process(b"\x1b[32m\x1b[1;2;1;5${");
    assert_row(&terminal, 0, "中");
    assert!(cell(&terminal, 0, 0).flags.contains(Flags::PROTECTED));
    assert!(
        cell(&terminal, 0, 1)
            .flags
            .contains(Flags::WIDE_CHAR_SPACER)
    );
    for column in 2..5 {
        let erased = cell(&terminal, 0, column);
        assert_eq!(erased.fg, Color::Named(NamedColor::Red));
        assert_eq!(erased.bg, Color::Named(NamedColor::Blue));
        assert_eq!(erased.flags, Flags::UNDERLINE);
        assert!(erased.zerowidth().is_none());
        assert!(erased.hyperlink().is_none());
    }
    terminal.process(b"\x1b[1;2;1;2$z");
    assert_row(&terminal, 0, "");
    assert!(cell(&terminal, 0, 0).flags.is_empty());
}

#[test]
fn rectangle_copy_and_fill_respect_double_width_and_both_wide_boundaries() {
    let mut terminal = TerminalModel::new(8, 4, 10);
    terminal.process("中A文\r\n".as_bytes());
    terminal.process(b"\x1b#6\x1b[1;2;1;5;1;2;1;1$v\x1b[1;1;1;5;1;3;9;1$v");
    assert_row(&terminal, 1, " A文");
    assert!(
        cell(&terminal, 1, 3)
            .flags
            .contains(Flags::WIDE_CHAR_SPACER)
    );
    assert_row(&terminal, 2, "        中");
    terminal.process(b"\x1b[88;2;4;2;8$x");
    assert_row(&terminal, 1, " A XX");
    assert_eq!(
        terminal.snapshot().lines[1].size,
        TerminalLineSize::DoubleWidth
    );
}

#[test]
fn rectangles_use_origin_offsets_but_keep_their_physical_page_boundaries() {
    let mut terminal = TerminalModel::new(8, 5, 10);
    terminal.process(b"\x1b[2;3r\x1b[?69h\x1b[3;5s\x1b[?6h\x1b[88;1;1;3;4$x");
    assert_row(&terminal, 0, "");
    assert_row(&terminal, 1, "  XXXX");
    assert_row(&terminal, 3, "  XXXX");
    terminal.process(b"\x1b[1;1;1;4;1;4;7;1$v");
    assert_row(&terminal, 4, "        XX");
    assert_eq!(terminal.process_with_responses(b"\x1b[6n"), [b"\x1b[1;1R"]);
}

#[test]
fn invalid_rectangles_are_inert_and_default_page_erasure_stays_in_the_active_buffer() {
    let mut terminal = TerminalModel::new(8, 4, 10);
    terminal.process(b"primary\x1b[?1049h\x1b[Halt");
    terminal.process(
        b"\x1b[1;1;1;3;2;1;4;1$v\x1b[1;1;1;3;1;1;4;2$v\
                       \x1b[27;1;1;1;1$x\x1b[88;2;3;1;2$x\x1b[88;1:2;1;1;3$x\
                       \x1b[88;1;1;1;3;0$x\x1b[1;1\x18$z",
    );
    assert_row(&terminal, 0, "alt$z");
    terminal.process(b"\x1b[$z");
    assert_row(&terminal, 0, "");
    terminal.process(b"\x1b[?1049l");
    assert_row(&terminal, 0, "primary");
}

#[test]
fn replacing_a_wrapped_wide_glyph_preserves_logical_wrap_but_clears_its_placeholder() {
    let mut terminal = TerminalModel::new(10, 4, 10);
    terminal.process("123456789中Z".as_bytes());
    assert!(
        cell(&terminal, 0, 9)
            .flags
            .contains(Flags::LEADING_WIDE_CHAR_SPACER)
    );
    terminal.process(b"\x1b[88;2;2;2;2$x");
    assert_row(&terminal, 1, " XZ");
    let flags = cell(&terminal, 0, 9).flags;
    assert!(flags.contains(Flags::WRAPLINE));
    assert!(!flags.contains(Flags::LEADING_WIDE_CHAR_SPACER));
    terminal.resize(20, 4);
    assert_eq!(terminal.contents(), "123456789  XZ");
}

#[test]
fn default_fill_preserves_cursor_pending_wrap_and_applies_protection() {
    let mut terminal = TerminalModel::new(10, 4, 10);
    terminal.process(b"1234567890\x1b[1\"q\x1b[44m\x1b[0;3;2;3;2$x");
    let filled = cell(&terminal, 2, 1);
    assert_eq!(filled.c, ' ');
    assert_eq!(filled.bg, Color::Named(NamedColor::Blue));
    assert!(filled.flags.contains(Flags::PROTECTED));
    terminal.process(b"Z");
    assert_row(&terminal, 1, "Z");
}
