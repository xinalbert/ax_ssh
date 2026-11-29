//! DEC physical-line dimensions and logical-column behavior.

use super::*;

#[test]
fn double_width_discards_right_half_and_clamps_cursor_at_every_split() {
    let input = b"ABCDEFGHIJ\x1b#6\x1b[6n";
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(10, 4, 20);
        let mut replies = terminal.process_with_responses(&input[..split]);
        replies.extend(terminal.process_with_responses(&input[split..]));
        assert_eq!(terminal.contents(), "ABCDE", "split {split}");
        assert_eq!(replies, [b"\x1b[1;5R".to_vec()]);
        terminal.process(b"\x1b#5\x1b[1;10HZ");
        assert_eq!(terminal.contents(), "ABCDE    Z");
    }
}

#[test]
fn double_width_wraps_at_half_width_and_next_line_keeps_its_own_size() {
    let mut terminal = TerminalModel::new(10, 4, 20);
    terminal.process(b"\x1b#6abcdef");
    assert_eq!(terminal.contents(), "abcde\nf");
    assert_eq!(terminal.snapshot().cursor_row, 1);
    assert_eq!(terminal.snapshot().cursor_column, 1);
    assert_eq!(
        terminal.process_with_responses(b"\x1b#3\x1b[2;99HZ\x1b[6n"),
        [b"\x1b[2;5R".to_vec()]
    );
}

#[test]
fn double_width_edits_and_vertical_moves_use_destination_capacity() {
    let mut terminal = TerminalModel::new(12, 4, 20);
    terminal.process(b"\x1b#6ABCDEF\x1b[1;2H\x1b[2P\x1b[1@Z");
    assert_eq!(terminal.contents(), "AZDEF");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[2;12HX\x1b[A\x1b[6n"),
        [b"\x1b[1;6R".to_vec()]
    );
}

#[test]
fn double_height_halves_are_independent_and_resize_preserves_physical_rows() {
    let mut terminal = TerminalModel::new(11, 4, 20);
    terminal.process(b"\x1b#3TOP\x1b[2;1H\x1b#4BOT\x1b[3;1Hnormal");
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.lines[0].size, TerminalLineSize::DoubleHeightTop);
    assert_eq!(snapshot.lines[1].size, TerminalLineSize::DoubleHeightBottom);
    assert_eq!(snapshot.lines[2].size, TerminalLineSize::Normal);
    assert_eq!(terminal.contents(), "TOP\nBOT\nnormal");
    terminal.resize(7, 4);
    terminal.resize(20, 4);
    assert_eq!(terminal.contents(), "TOP\nBOT\nnormal");
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.lines[0].size, TerminalLineSize::DoubleHeightTop);
    assert_eq!(snapshot.lines[1].size, TerminalLineSize::DoubleHeightBottom);
    terminal.process(b"\x1b[1;1H\x1b#5");
    assert_eq!(terminal.snapshot().lines[0].size, TerminalLineSize::Normal);
    assert_eq!(
        terminal.snapshot().lines[1].size,
        TerminalLineSize::DoubleHeightBottom
    );
}

#[test]
fn dimensions_follow_scroll_and_buffers_while_new_lines_and_full_resets_are_normal() {
    let mut terminal = TerminalModel::new(12, 3, 20);
    terminal.process(b"\x1b#6one\x1b[2;1H\x1b#3two\x1b[3;1Hthree\r\n");
    assert_eq!(
        terminal.snapshot().lines[0].size,
        TerminalLineSize::DoubleHeightTop
    );
    assert_eq!(terminal.snapshot().lines[2].size, TerminalLineSize::Normal);
    terminal.scroll(1);
    assert_eq!(
        terminal.snapshot().lines[0].size,
        TerminalLineSize::DoubleWidth
    );
    assert_eq!(terminal.selection_text(0, 0, 0, 11), "one");
    terminal.scroll_to_bottom();
    terminal.process(b"\x1b[?47h\x1b[1;1H\x1b#4alt\x1b[?47l");
    assert_eq!(
        terminal.snapshot().lines[0].size,
        TerminalLineSize::DoubleHeightTop
    );
    terminal.process(b"\x1b[?47h");
    assert_eq!(
        terminal.snapshot().lines[0].size,
        TerminalLineSize::DoubleHeightBottom
    );
    terminal.process(b"\x1b[!p");
    assert_eq!(
        terminal.snapshot().lines[0].size,
        TerminalLineSize::DoubleHeightBottom
    );
    terminal.process(b"\x1b[?3l");
    assert!(
        terminal
            .snapshot()
            .lines
            .iter()
            .all(|line| line.size == TerminalLineSize::Normal)
    );
    terminal.process(b"\x1b#3\x1bc");
    assert!(
        terminal
            .snapshot()
            .lines
            .iter()
            .all(|line| line.size == TerminalLineSize::Normal)
    );
}

#[test]
fn line_size_and_left_right_margins_are_mutually_exclusive_and_cancellation_is_inert() {
    let mut terminal = TerminalModel::new(12, 4, 20);
    terminal.process(b"\x1b#6hello\x1b[?69h\x1b[2;10s\x1b#3\x1b#4\x1b#6");
    assert_eq!(terminal.snapshot().lines[0].size, TerminalLineSize::Normal);
    terminal.process(b"\x1b[?69l\x1b#\x18\x1b#\x1a\x1b##6\x1b#7");
    assert_eq!(terminal.snapshot().lines[0].size, TerminalLineSize::Normal);
    terminal.process(b"\x1b#6");
    let revision = terminal.snapshot().lines[0].revision;
    terminal.process(b"\x1b#6");
    assert_eq!(terminal.snapshot().lines[0].revision, revision);
    terminal.process(b"\x1b#8");
    assert!(
        terminal
            .snapshot()
            .lines
            .iter()
            .all(|line| line.size == TerminalLineSize::Normal)
    );
}

#[test]
fn odd_and_tiny_double_rows_keep_cjk_halves_combining_text_and_queries_consistent() {
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line};
    use alacritty_terminal::term::cell::Flags;

    let mut terminal = TerminalModel::new(11, 4, 20);
    terminal.process("ABCD中\x1b#6".as_bytes());
    assert_eq!(terminal.contents(), "ABCD");
    let grid = terminal.term.grid();
    for col in 0..grid[Line(0)].line_size.columns(grid.columns()) {
        let flags = grid[Line(0)][Column(col)].flags;
        if flags.contains(Flags::WIDE_CHAR) {
            assert!(col + 1 < grid[Line(0)].line_size.columns(grid.columns()));
            assert!(
                grid[Line(0)][Column(col + 1)]
                    .flags
                    .contains(Flags::WIDE_CHAR_SPACER)
            );
        }
        if flags.contains(Flags::WIDE_CHAR_SPACER) {
            assert!(
                col > 0
                    && grid[Line(0)][Column(col - 1)]
                        .flags
                        .contains(Flags::WIDE_CHAR)
            );
        }
    }
    assert!(
        terminal.snapshot().lines[0]
            .runs
            .iter()
            .all(|run| run.column + run.cells <= 5)
    );
    terminal.process("\r中e\u{301}\x1b[1;5H\x1b[1K".as_bytes());
    assert_eq!(terminal.contents(), "");
    terminal.process("\r中e\u{301}".as_bytes());
    assert_eq!(terminal.selection_text(0, 0, 0, 4), "中e\u{301}");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[6n\x1b[18t"),
        [b"\x1b[1;4R".to_vec(), b"\x1b[8;4;11t".to_vec()]
    );
    // The product clamps panes to ten columns; exercise the core's two-column
    // minimum separately to verify a one-cell double-width row cannot panic.
    terminal
        .term
        .resize(super::super::model::TerminalDimensions::from_size(
            TerminalSize::backend(2, 4),
        ));
    terminal.process("\x1b[1;1H中AZ".as_bytes());
    assert_eq!(terminal.selection_text(0, 0, 0, 1), "A");
    assert_eq!(terminal.selection_text(1, 0, 1, 1), "Z");
}

#[test]
fn blank_line_size_changes_invalidate_only_the_changed_snapshot_row() {
    let mut terminal = TerminalModel::new(20, 4, 20);
    let before = terminal.snapshot();
    terminal.process(b"\x1b[2;1H\x1b#6");
    let after = terminal.snapshot();
    assert_eq!(after.dirty_rows, [1]);
    assert_eq!(after.lines[1].size, TerminalLineSize::DoubleWidth);
    assert!(Arc::ptr_eq(&before.lines[0], &after.lines[0]));
    assert!(Arc::ptr_eq(&before.lines[2], &after.lines[2]));
    assert!(!Arc::ptr_eq(&before.lines[1], &after.lines[1]));
}

#[test]
fn mixed_line_sizes_keep_cursor_and_wide_cells_valid_through_edits_and_resizes() {
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line};
    use alacritty_terminal::term::cell::Flags;

    let mut terminal = TerminalModel::new(15, 5, 20);
    let commands: &[(&str, &[u8])] = &[
        ("#3", b"\x1b#3"),
        ("#4", b"\x1b#4"),
        ("#5", b"\x1b#5"),
        ("#6", b"\x1b#6"),
        ("save", b"\x1b7"),
        ("restore", b"\x1b8"),
        ("up", b"\x1b[A"),
        ("down", b"\x1b[B"),
        ("right", b"\x1b[C"),
        ("left", b"\x1b[D"),
        ("cup", b"\x1b[3;99H"),
        ("home", b"\x1b[H"),
        ("su", b"\x1b[S"),
        ("sd", b"\x1b[T"),
        ("il", b"\x1b[L"),
        ("dl", b"\x1b[M"),
        ("dch", b"\x1b[999P"),
        ("ich", b"\x1b[2@"),
        ("ech", b"\x1b[2X"),
        ("el", b"\x1b[K"),
        ("ed1", b"\x1b[1J"),
        ("ed2", b"\x1b[2J"),
        ("alt+", b"\x1b[?47h"),
        ("alt-", b"\x1b[?47l"),
        ("lr+", b"\x1b[?69h"),
        ("lr-", b"\x1b[?69l"),
        ("slr", b"\x1b[2;9s"),
        ("stbm", b"\x1b[2;4r"),
        ("org+", b"\x1b[?6h"),
        ("org-", b"\x1b[?6l"),
        ("decstr", b"\x1b[!p"),
        ("wrap+", b"\x1b[?7h"),
        ("wrap-", b"\x1b[?7l"),
        ("ri", b"\x1bM"),
        ("nl", b"\r\n"),
        ("bs", b"\x08"),
        ("ht", b"\t"),
        ("cht", b"\x1b[3I"),
        ("cbt", b"\x1b[3Z"),
        ("unicode", "中e\u{301}".as_bytes()),
        ("ascii", b"ABCDEFGHIJKLMNO"),
    ];
    let mut seed = 173u64;
    let mut history = Vec::new();
    let mut before_ed1 = Vec::new();
    for step in 0..2048 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let (name, command) = commands[(seed >> 32) as usize % commands.len()];
        history.push(name);
        if history.len() > 24 {
            history.remove(0);
        }
        if name == "ed1" {
            let grid = terminal.term.grid();
            let first = grid.screen_lines() as i32 - grid.total_lines() as i32;
            before_ed1 = (first..grid.screen_lines() as i32)
                .filter_map(|row| {
                    let line = &grid[Line(row)];
                    let cells = line
                        .into_iter()
                        .enumerate()
                        .filter(|(_, cell)| {
                            cell.flags
                                .intersects(Flags::WIDE_CHAR | Flags::WIDE_CHAR_SPACER)
                        })
                        .map(|(column, cell)| (column, cell.c, cell.flags))
                        .collect::<Vec<_>>();
                    (!cells.is_empty()).then_some((row, line.line_size, cells))
                })
                .collect();
        }
        terminal.process(command);
        if step % 31 == 0 {
            terminal.resize([10, 11, 15, 40, 80][step / 31 % 5], 5);
        }
        let grid = terminal.term.grid();
        let point = grid.cursor.point;
        assert!(
            point.column.0 < grid[point.line].line_size.columns(grid.columns()),
            "step {step}"
        );
        for row_index in 0..grid.screen_lines() {
            let row = &grid[Line(row_index as i32)];
            let columns = row.line_size.columns(grid.columns());
            for col in 0..columns {
                let flags = row[Column(col)].flags;
                if flags.contains(Flags::WIDE_CHAR) {
                    assert!(
                        col + 1 < columns
                            && row[Column(col + 1)].flags.contains(Flags::WIDE_CHAR_SPACER),
                        "wide glyph at step {step}"
                    );
                }
                if flags.contains(Flags::WIDE_CHAR_SPACER) {
                    assert!(
                        col > 0 && row[Column(col - 1)].flags.contains(Flags::WIDE_CHAR),
                        "orphan at step {step}, row {row_index}, cell {col}, size {:?}, row_data {:?}, before_ed1 {:?}, history {:?}",
                        row.line_size,
                        row.into_iter()
                            .map(|cell| (cell.c, cell.flags))
                            .collect::<Vec<_>>(),
                        before_ed1,
                        history
                    );
                }
            }
        }
    }
}
