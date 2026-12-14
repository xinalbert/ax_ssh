//! DECCOLM page width, parsing order and measured-layout interactions.

use super::*;
use alacritty_terminal::grid::Dimensions;

#[test]
fn column_mode_changes_page_width_before_same_batch_text_and_queries() {
    let input = b"before\x1b[?3h\x1b[?3$p\x1b[18t\x1b[1;132HXZ\x1b[6n";
    for split in 0..=input.len() {
        let mut terminal = TerminalModel::new(96, 5, 20);
        let mut replies = terminal.process_with_responses(&input[..split]);
        replies.extend(terminal.process_with_responses(&input[split..]));
        assert_eq!(terminal.size().columns(), 132, "{split}");
        assert_eq!(
            replies,
            [
                b"\x1b[?3;1$y".to_vec(),
                b"\x1b[8;5;132t".to_vec(),
                b"\x1b[2;2R".to_vec()
            ]
        );
        assert_eq!(terminal.selection_text(0, 131, 0, 131), "X");
        assert_eq!(terminal.selection_text(1, 0, 1, 0), "Z");
        terminal.process(b"\x1b[?3l\x1b[18t");
        assert_eq!(terminal.size().columns(), 80);
        assert_eq!(terminal.contents(), "");
    }
}

#[test]
fn column_mode_resets_margins_home_and_pending_wrap_on_every_request() {
    let mut terminal = TerminalModel::new(96, 5, 20);
    terminal.process(b"\x1b[?69h\x1b[3;8s\x1b[2;4r\x1b[?6h\x1b[31m\x1b[?3hA");
    assert_eq!(terminal.selection_text(0, 0, 0, 0), "A");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?69$p\x1b[6n"),
        [b"\x1b[?69;2$y".to_vec(), b"\x1b[1;2R".to_vec()]
    );
    terminal.process(b"\x1b[?3hB");
    assert_eq!(terminal.contents(), "B");
    assert_eq!(
        terminal.snapshot().lines[0].runs[0].style.foreground,
        TerminalColor::Indexed(1)
    );
    terminal.process(b"\x1b[?3lC\x1b[?3lD");
    assert_eq!(terminal.contents(), "D");
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?3$p"),
        [b"\x1b[?3;2$y".to_vec()]
    );
}

#[test]
fn fixed_page_survives_layout_and_soft_reset_until_ris_restores_latest_layout() {
    let mut terminal = TerminalModel::new(96, 5, 20);
    terminal.process(b"\x1b[?3h");
    terminal.resize(110, 6);
    assert_eq!(
        (terminal.size().columns(), terminal.size().rows()),
        (132, 6)
    );
    terminal.process(b"\x1b[!pA");
    assert_eq!(terminal.size().columns(), 132);
    terminal.process(b"\x1bc\x1b[18tB");
    assert_eq!(
        (terminal.size().columns(), terminal.size().rows()),
        (110, 6)
    );
    assert_eq!(terminal.contents(), "B");
}

#[test]
fn column_queries_and_backend_pixels_use_exact_fractional_measurements() {
    let mut terminal = TerminalModel::new(96, 5, 20);
    terminal.set_grid_metrics(TerminalGridMetrics::from_physical_cells(96, 5, 9.4, 18.6).unwrap());
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?3h\x1b[14t\x1b[16t\x1b[18t"),
        [
            b"\x1b[4;93;1241t".to_vec(),
            b"\x1b[6;19;9t".to_vec(),
            b"\x1b[8;5;132t".to_vec()
        ]
    );
    assert_eq!(terminal.backend_size().pixel_width(), 1241);
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?3l\x1b[14t\x1b[?3h\x1b[14t"),
        [b"\x1b[4;93;752t".to_vec(), b"\x1b[4;93;1241t".to_vec()]
    );
    terminal.resize(110, 6);
    terminal
        .set_grid_metrics(TerminalGridMetrics::from_physical_cells(110, 6, 9.25, 18.75).unwrap());
    assert_eq!(terminal.backend_size().pixel_width(), 1221);
    assert_eq!(
        terminal.process_with_responses(b"\x1b[?3l\x1b[14t\x1b[18t"),
        [b"\x1b[4;113;740t".to_vec(), b"\x1b[8;6;80t".to_vec()]
    );
    assert_eq!(
        terminal.process_with_responses(b"\x1bc\x1b[14t\x1b[18t"),
        [b"\x1b[4;113;1018t".to_vec(), b"\x1b[8;6;110t".to_vec()]
    );
}

#[test]
fn column_switch_does_not_reflow_erased_page_into_history_or_lose_other_buffer() {
    let mut terminal = TerminalModel::new(96, 5, 20);
    terminal.process(b"history\r\n1\r\n2\r\n3\r\n4\r\n5\x1b[?1049h\x1b[?3hALT\x1b[?1049l");
    assert_eq!(terminal.fixed_columns(), Some(132));
    assert!(terminal.contents().contains('1'));
    assert!(!terminal.contents().contains("ALT"));
    terminal.process(&[b'x'; 132]);
    let history = terminal.term.grid().history_size();
    terminal.process(b"\x1b[?3l");
    assert_eq!(terminal.term.grid().history_size(), history);
    assert_eq!(terminal.contents(), "");
    assert_eq!(terminal.fixed_columns(), Some(80));
    terminal.process(b"\x1b[?47h");
    assert!(terminal.contents().starts_with("ALT"));
}

#[test]
fn cancelled_column_sequences_do_not_change_geometry_or_fixed_mode() {
    for cancel in [0x18, 0x1a] {
        let mut terminal = TerminalModel::new(96, 5, 20);
        terminal.process(&[b"\x1b[?3".as_slice(), &[cancel], b"hA"].concat());
        assert_eq!(terminal.size().columns(), 96);
        assert_eq!(terminal.fixed_columns(), None);
        assert_eq!(terminal.contents(), "hA");
    }
}
