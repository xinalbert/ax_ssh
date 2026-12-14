use super::*;
use crate::terminal::{ShellDirectory, ShellProgress};

#[test]
fn directories_follow_text_through_chunks_scroll_and_reflow() {
    let stream = b"\x1b]7;file://server/srv/a%20x\x1b\\./error-long.log\r\n\x1b]7;file://server/srv/b\x07./error-long.log\r\nend\r\nmore";
    for split in 0..=stream.len() {
        let mut terminal = TerminalModel::new(20, 3, 30);
        terminal.process(&stream[..split]);
        terminal.process(&stream[split..]);
        assert_eq!(
            terminal.directory_at_cell(0, 0).path_for_host("SERVER"),
            Some("/srv/b")
        );
        assert!(terminal.scroll(1));
        assert_eq!(
            terminal.directory_at_cell(0, 0).path_for_host("server"),
            Some("/srv/a x")
        );
        terminal.resize(10, 3);
        terminal.scroll(i32::MAX);
        assert_eq!(
            terminal.directory_at_cell(1, 1).path_for_host("server"),
            Some("/srv/a x")
        );
    }
}

#[test]
fn invalid_hostless_and_expired_metadata_never_route_to_another_host() {
    let mut terminal = TerminalModel::new(30, 5, 10);
    terminal.process(b"\x1b]7;file://outer/a\x07old\r\n\x1b]7;file://inner/b\x07inner");
    assert_eq!(
        terminal.directory_at_cell(1, 0).path_for_host("outer"),
        None
    );
    terminal.process(b"\x1b]633;P;Cwd=/new\\x20dir\x07");
    assert_eq!(
        terminal.reported_directory(),
        &ShellDirectory::Reported {
            host: String::new(),
            path: "/new dir".into()
        }
    );
    assert_eq!(terminal.reported_directory().path_for_host("outer"), None);
    for invalid in [
        "file://user@outer/s",
        "file://outer:22/s",
        "file://outer/%00",
        "file://outer/%zz",
        "file://outer/p?q",
        "https://outer/p",
    ] {
        terminal.process(format!("\x1b]7;{invalid}\x07").as_bytes());
        assert_eq!(
            terminal.reported_directory(),
            &ShellDirectory::Unavailable,
            "{invalid}"
        );
    }
    terminal.process(b"\x1b]7;file://outer/partial");
    terminal.clear_shell_integration();
    terminal.process(b"\x07");
    assert_eq!(terminal.reported_directory(), &ShellDirectory::Unreported);
    assert_eq!(
        terminal.directory_at_cell(0, 0),
        &ShellDirectory::Unavailable
    );
    terminal.process(b"\x1b]7;file://outer/new\x07");
    assert_eq!(
        terminal.directory_at_cell(0, 0),
        &ShellDirectory::Unavailable
    );
}

#[test]
fn command_navigation_and_selection_follow_written_cells() {
    for protocol in [133, 633] {
        let mut terminal = TerminalModel::new(16, 3, 30);
        let osc = |marker| format!("\x1b]{protocol};{marker}\x1b\\");
        for (command, output, status) in [
            ("first", "a\r\n\r\nb\r\nc\r\nd", "D;7"),
            ("second", "tail", "D"),
        ] {
            for bytes in [
                osc("A"),
                "$ ".into(),
                osc("B"),
                command.into(),
                "\r\n".into(),
                osc("C"),
                output.into(),
                "\r\n".into(),
                osc(status),
            ] {
                terminal.process(bytes.as_bytes());
            }
        }
        // Both prompts remain navigable even with the first outside the viewport.
        assert_eq!(terminal.command_status_at(0, 0), Some((true, None)));
        let first = terminal.adjacent_prompt(0, 0, true).unwrap();
        assert_eq!(
            terminal.command_status_at(first.start_row, 0),
            Some((true, Some(7)))
        );
        let selected = terminal.command_output(first.start_row, 0).unwrap();
        assert_eq!(selected.output, "a\n\nb\nc\nd");
        let second = terminal.adjacent_prompt(first.start_row, 0, false).unwrap();
        assert_eq!(
            terminal.command_output(second.start_row, 0).unwrap().output,
            "tail"
        );
        terminal.process(b"\x1b[?1049h\x1b]7;file://other/app\x07\x1b]633;A\x07TUI");
        assert!(!terminal.has_shell_commands());
        terminal.process(b"\x1b[?1049l");
        assert_eq!(terminal.reported_directory(), &ShellDirectory::Unreported);
        assert!(terminal.has_shell_commands());
    }
}

#[test]
fn progress_changes_only_on_valid_progress_reports() {
    let mut terminal = TerminalModel::new(20, 2, 10);
    for (sequence, expected) in [
        ("9;4;1;47", Some(ShellProgress::Normal(47))),
        ("9;4;4", Some(ShellProgress::Paused(47))),
        ("9;message", Some(ShellProgress::Paused(47))),
        ("9;4;1;101", Some(ShellProgress::Paused(47))),
        ("9;4;2;12", Some(ShellProgress::Error(12))),
        ("9;4;3", Some(ShellProgress::Indeterminate)),
        ("9;4;0", None),
    ] {
        terminal.process(format!("\x1b]{sequence}\x07").as_bytes());
        assert_eq!(terminal.shell_progress(), expected);
    }
}

#[test]
fn exit_status_alone_updates_the_prompt_decoration() {
    let mut terminal = TerminalModel::new(20, 5, 20);
    terminal.process(b"\x1b]133;A\x07$ \x1b]133;B\x07false\r\n\x1b]133;C\x07output\r\n");
    assert!(!terminal.snapshot().lines[0].failed_prompt);
    terminal.process(b"\x1b]133;D;1\x07");
    let snapshot = terminal.snapshot();
    assert!(snapshot.lines[0].failed_prompt);
    assert!(snapshot.dirty_rows.contains(&0));
    assert!(!snapshot.lines[1].failed_prompt);
    terminal.clear_shell_integration();
    assert!(!terminal.snapshot().lines[0].failed_prompt);
}

#[test]
fn command_selection_preserves_blank_lines_and_tabbed_text() {
    let mut terminal = TerminalModel::new(20, 8, 10);
    terminal.process(
        b"\x1b]633;A\x07$ \x1b]633;B\x07run\r\n\x1b]633;C\x07\r\n\tword\r\n\r\n\x1b]633;D;0\x07",
    );
    assert_eq!(terminal.command_output(0, 0).unwrap().output, "\n\tword\n");
}

#[test]
fn command_output_counts_trailing_blank_lines_toward_the_byte_limit() {
    let mut terminal = TerminalModel::new(256, 4, 2000);
    terminal.process(b"\x1b]133;A\x07$ run\r\n\x1b]133;C\x07");
    let limit = 1024 * 1024;
    let mut output = "€".repeat(limit / "€".len());
    output.push('x');
    assert_eq!(output.len(), limit);
    terminal.process(output.as_bytes());
    assert_eq!(terminal.command_output(0, 0).unwrap().output, output);
    terminal.process(b"\r\n\r\n\x1b]133;D;0\x07");
    assert!(terminal.command_output(0, 0).is_none());
}

#[test]
fn evicted_context_and_restored_text_cannot_supply_a_directory() {
    let mut terminal = TerminalModel::new(20, 3, 10);
    terminal.process(b"\x1b]7;file://outer/first\x07./file");
    for i in 0..2050 {
        terminal.process(format!("\x1b]7;file://outer/{i}\x07").as_bytes());
    }
    assert_eq!(
        terminal.directory_at_cell(0, 1),
        &ShellDirectory::Unavailable
    );
    let restored = TerminalModel::from_text("\x1b]7;file://outer/old\x07./file", 20, 3, 10);
    assert_eq!(restored.reported_directory(), &ShellDirectory::Unreported);
    assert_eq!(
        restored.directory_at_cell(0, 1),
        &ShellDirectory::Unavailable
    );
}
