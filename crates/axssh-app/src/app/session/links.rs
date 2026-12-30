use std::{collections::HashMap, ops::Range};

use axssh_terminal::terminal::{
    FileHyperlink, ShellDirectory, TerminalHyperlink, TerminalModel, TerminalSnapshot,
    TerminalStyledLine,
};

use super::Cell;
use crate::terminal_targets::{
    FileTarget, SourcePosition, TerminalTargetSegment, browser_url, terminal_paths, terminal_urls,
};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(in crate::app) enum Action {
    Web(String),
    LocalFile(FileTarget),
    RemotePath(FileTarget),
}

impl Action {
    pub(in crate::app) fn destination(&self) -> &str {
        match self {
            Self::Web(destination) => destination,
            Self::LocalFile(target) | Self::RemotePath(target) => &target.path,
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::app) enum Files<'a> {
    Local(&'a str),
    Ssh(&'a str),
    Disabled,
}

#[derive(Default)]
pub(in crate::app) struct Links {
    rows: Vec<Vec<LinkSpan>>,
    targets: Vec<Link>,
}

struct LinkSpan {
    columns: Range<usize>,
    target: Option<usize>,
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::app) struct Link {
    pub(in crate::app) action: Action,
    pub(in crate::app) spans: Vec<(usize, Range<usize>)>,
    identity: Option<String>,
}

impl Link {
    pub(in crate::app) fn is_explicit(&self) -> bool {
        self.identity.is_some()
    }
}

impl Links {
    pub(in crate::app) fn from_terminal(
        terminal: &TerminalModel,
        snapshot: &TerminalSnapshot,
        files: Files<'_>,
    ) -> Self {
        let mut map = Self {
            rows: (0..snapshot.lines.len()).map(|_| Vec::new()).collect(),
            targets: Vec::new(),
        };
        let mut explicit = HashMap::new();
        for (row, line) in snapshot.lines.iter().enumerate() {
            if line.runs.iter().any(|run| run.hyperlink.is_some()) {
                let mut column = 0;
                while column < snapshot.max_columns {
                    let Some((id, uri, columns)) = terminal.hyperlink_run_at_cell(row, column)
                    else {
                        column += 1;
                        continue;
                    };
                    column = columns.end;
                    let action = match terminal.explicit_hyperlink_at_cell(row, columns.start) {
                        Some(TerminalHyperlink::Web(_)) => browser_url(&uri).map(Action::Web),
                        Some(TerminalHyperlink::File(file)) => {
                            explicit_file(terminal, files, row, columns.clone(), file)
                        }
                        _ => None,
                    };
                    let target = action.map(|action| {
                        *explicit
                            .entry((id.clone(), uri, action.clone()))
                            .or_insert_with(|| map.add_target(action, Some(id)))
                    });
                    // An explicit destination takes precedence over its visible label.
                    for span in visual_spans(line, columns) {
                        map.add_span(row, span, target);
                    }
                }
            }
        }
        // Browser URLs and supported file paths contain '/'. Start at a
        // candidate row: the model expands it in both wrap directions.
        let mut row = 0;
        while row < snapshot.lines.len() {
            if !snapshot.lines[row]
                .runs
                .iter()
                .any(|run| run.text.contains('/'))
            {
                row += 1;
                continue;
            }
            let Some(context) = terminal.visible_logical_line_target_context_at_cell(row, 0) else {
                row += 1;
                continue;
            };
            row = context.rows.last().map_or(row + 1, |last| last.row + 1);
            let urls = terminal_urls(&context)
                .into_iter()
                .map(|(url, segments)| (Action::Web(url), segments));
            let paths = terminal_paths(&context)
                .into_iter()
                .filter_map(|(target, segments)| {
                    let action = printed_path(terminal, files, target, &segments)?;
                    Some((action, segments))
                });
            for (action, segments) in urls.chain(paths) {
                let mut spans = Vec::new();
                for segment in segments {
                    if let Some((start, end)) = terminal.visible_row_cell_span_for_characters(
                        segment.row,
                        segment.start,
                        segment.end,
                    ) {
                        for span in visual_spans(&snapshot.lines[segment.row], start..end) {
                            spans.push((segment.row, span));
                        }
                    }
                }
                if spans.is_empty()
                    || spans.iter().any(|(row, span)| {
                        map.rows[*row].iter().any(|existing| {
                            existing.columns.start < span.end && span.start < existing.columns.end
                        })
                    })
                {
                    continue;
                }
                let target = map.add_target(action, None);
                for (row, span) in spans {
                    map.add_span(row, span, Some(target));
                }
            }
        }
        map
    }

    pub(in crate::app) fn at(&self, (row, column): Cell) -> Option<&Link> {
        let span = self
            .rows
            .get(row)?
            .iter()
            .find(|span| span.columns.contains(&column))?;
        self.targets.get(span.target?)
    }

    fn add_target(&mut self, action: Action, identity: Option<String>) -> usize {
        let id = self.targets.len();
        self.targets.push(Link {
            action,
            spans: Vec::new(),
            identity,
        });
        id
    }

    fn add_span(&mut self, row: usize, columns: Range<usize>, target: Option<usize>) {
        if let Some(target) = target {
            let spans = &mut self.targets[target].spans;
            if let Some((last_row, last)) = spans.last_mut()
                && *last_row == row
                && last.end == columns.start
            {
                last.end = columns.end;
            } else {
                spans.push((row, columns.clone()));
            }
        }
        self.rows[row].push(LinkSpan { columns, target });
    }
}

fn explicit_file(
    terminal: &TerminalModel,
    files: Files<'_>,
    row: usize,
    mut columns: Range<usize>,
    mut file: FileHyperlink,
) -> Option<Action> {
    if !file.path.starts_with('/') {
        let directory = terminal.directory_at_cell(row, columns.start);
        let cwd = working_directory(files, directory)?;
        if columns.any(|column| terminal.directory_at_cell(row, column) != directory) {
            return None;
        }
        file.path = path_in_directory(cwd, &file.path);
    } else if !file.host.is_empty() {
        let matches = match files {
            Files::Local(host) => file.matches_host("localhost") || file.matches_host(host),
            Files::Ssh(peer) => file.matches_host(peer),
            Files::Disabled => false,
        };
        if !matches {
            return None;
        }
    } else if !columns
        .map(|column| terminal.directory_at_cell(row, column))
        .all(|directory| match files {
            Files::Local(host) => local_context(directory, host),
            Files::Ssh(peer) => match directory {
                ShellDirectory::Unreported => true,
                ShellDirectory::Reported { host, .. } => {
                    host.is_empty() || directory.path_for_host(peer).is_some()
                }
                ShellDirectory::Unavailable => false,
            },
            Files::Disabled => false,
        })
    {
        return None;
    }
    file_action(
        files,
        FileTarget {
            path: file.path,
            position: file.line.map(|line| SourcePosition { line, column: None }),
        },
    )
}

fn printed_path(
    terminal: &TerminalModel,
    files: Files<'_>,
    mut target: FileTarget,
    segments: &[TerminalTargetSegment],
) -> Option<Action> {
    let first = segments.first()?;
    let (start, _) =
        terminal.visible_row_cell_span_for_characters(first.row, first.start, first.end)?;
    let directory = terminal.directory_at_cell(first.row, start);
    // Every cell must come from the same reported directory, including after reflow.
    for segment in segments {
        let (start, end) = terminal.visible_row_cell_span_for_characters(
            segment.row,
            segment.start,
            segment.end,
        )?;
        if (start..end).any(|column| terminal.directory_at_cell(segment.row, column) != directory) {
            return None;
        }
    }
    if target.path.starts_with('/') {
        match files {
            Files::Local(host) if local_context(directory, host) => (),
            Files::Ssh(_) if matches!(directory, ShellDirectory::Unreported) => (),
            _ => {
                working_directory(files, directory)?;
            }
        }
    } else {
        target.path = path_in_directory(working_directory(files, directory)?, &target.path);
    }
    file_action(files, target)
}

fn working_directory<'a>(files: Files<'_>, directory: &'a ShellDirectory) -> Option<&'a str> {
    match files {
        Files::Local(host)
            if let ShellDirectory::Reported { path, .. } = directory
                && local_context(directory, host) =>
        {
            Some(path)
        }
        Files::Ssh(peer) => directory.path_for_host(peer),
        _ => None,
    }
}

fn path_in_directory(directory: &str, path: &str) -> String {
    format!("{}/{}", directory.trim_end_matches('/'), path)
}

fn local_context(directory: &ShellDirectory, host: &str) -> bool {
    match directory {
        ShellDirectory::Unreported => true,
        ShellDirectory::Reported { host: reported, .. } => {
            reported.is_empty()
                || directory.path_for_host("localhost").is_some()
                || directory.path_for_host(host).is_some()
        }
        ShellDirectory::Unavailable => false,
    }
}

fn file_action(files: Files<'_>, mut target: FileTarget) -> Option<Action> {
    match files {
        Files::Local(_) => {
            if cfg!(windows)
                && target
                    .path
                    .as_bytes()
                    .get(1)
                    .is_some_and(u8::is_ascii_alphabetic)
                && target.path.as_bytes().get(2..4) == Some(b":/")
            {
                target.path.remove(0);
            }
            std::path::Path::new(&target.path)
                .is_absolute()
                .then_some(Action::LocalFile(target))
        }
        Files::Ssh(_) => {
            crate::app::sftp::valid_link_path(&target.path).then_some(Action::RemotePath(target))
        }
        Files::Disabled => None,
    }
}

fn visual_spans(line: &TerminalStyledLine, columns: Range<usize>) -> Vec<Range<usize>> {
    let mut spans: Vec<Range<usize>> = Vec::new();
    if line.logical_to_visual.is_empty() {
        spans.push(columns);
        return spans;
    }
    let mut visual: Vec<_> = columns
        .map(|column| {
            line.logical_to_visual
                .get(column)
                .copied()
                .unwrap_or(column)
        })
        .collect();
    visual.sort_unstable();
    for column in visual {
        if let Some(last) = spans.last_mut()
            && last.end == column
        {
            last.end += 1;
        } else {
            spans.push(column..column + 1);
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(columns: usize, output: &str) -> Links {
        link_map(columns, output, None)
    }

    fn link_map(columns: usize, output: &str, peer: Option<&str>) -> Links {
        let mut terminal = TerminalModel::new(columns, 6, 100);
        terminal.process(output.as_bytes());
        let snapshot = terminal.snapshot();
        Links::from_terminal(
            &terminal,
            &snapshot,
            peer.map_or(Files::Disabled, Files::Ssh),
        )
    }

    #[test]
    fn slash_on_a_continuation_row_recovers_the_whole_link_once() {
        let map = links(12, "time: 10:20\r\nstart https://example.test/abc");
        assert_eq!(map.targets.len(), 1);
        let url = map.at((1, 6)).unwrap();
        assert_eq!(url.action.destination(), "https://example.test/abc");
        assert!(std::ptr::eq(map.at((2, 0)).unwrap(), url));
        assert_eq!(url.spans.len(), 3);
    }

    #[test]
    fn plain_url_wraps_and_stops_at_prose_punctuation() {
        let links = links(20, "网址 https://example.test/a?q=1。后面");
        let url = links.at((0, 5)).unwrap();
        assert_eq!(url.action.destination(), "https://example.test/a?q=1");
        assert_eq!(url.spans, [(0, 5..20), (1, 0..11)]);
        assert!(std::ptr::eq(links.at((1, 10)).unwrap(), url));
        assert!(links.at((1, 11)).is_none());
    }

    #[test]
    fn explicit_links_group_by_id_and_override_their_label() {
        let links = links(
            40,
            concat!(
                "\x1b]8;id=a;https://actual.test/\x07网址\x1b]8;;\x07\r\n",
                "\x1b]8;id=a;https://actual.test/\x07more\x1b]8;;\x07\r\n",
                "\x1b]8;id=b;https://actual.test/\x07other\x1b]8;;\x07\r\n",
                "\x1b]8;;file:///tmp/report\x07https://label.test/\x1b]8;;\x07\r\n",
                "\x1b]8;;https://user:pass@example.test/\x07private\x1b]8;;\x07",
            ),
        );
        let first = links.at((0, 1)).unwrap();
        assert_eq!(first.action.destination(), "https://actual.test/");
        assert_eq!(first.spans, [(0, 0..4), (1, 0..4)]);
        assert_eq!(links.at((2, 3)).unwrap().spans, [(2, 0..5)]);
        assert!(links.at((3, 5)).is_none());
        assert!(links.at((4, 0)).is_none());
    }

    #[test]
    fn printed_paths_resolve_against_the_directory_that_produced_the_cells() {
        let output = concat!(
            "./before.txt\r\n",
            "\x1b]7;file://example.test/srv/project\x07src/main.rs:42:7 /var/log\r\n",
            "\x1b]7;file://other.test/tmp\x07./wrong.txt /var/log\r\n",
        );
        let links = link_map(60, output, Some("example.test"));
        assert!(links.at((0, 0)).is_none());
        assert_eq!(
            links.at((1, 2)).unwrap().action.destination(),
            "/srv/project/src/main.rs"
        );
        assert!(links.at((1, 11)).is_none());
        assert_eq!(links.at((1, 19)).unwrap().action.destination(), "/var/log");
        assert!(links.at((2, 0)).is_none());
        assert!(links.at((2, 13)).is_none());
    }

    #[test]
    fn local_file_links_use_the_local_authority_and_directory() {
        let mut terminal = TerminalModel::new(80, 8, 4);
        terminal.process(
            concat!(
                "\x1b]8;;file://LOCAL.TEST/work/a%20b.rs#L10-L15\x07源文件\x1b]8;;\x07\r\n",
                "\x1b]7;file://local.test/work/project\x07src/main.rs:42:7\r\n",
                "src/main.rs#L12-L15\r\n",
                "\x1b]7;file://other.test/work\x07./foreign.rs:4\r\n",
                "\x1b]8;;file:///work/file.rs\x07foreign\x1b]8;;\x07\r\n",
                "\x1b]8;;file://localhost/work/file.rs\x07local\x1b]8;;\x07\r\n",
            )
            .replace("/work/", if cfg!(windows) { "/C:/work/" } else { "/work/" })
            .as_bytes(),
        );
        let snapshot = terminal.snapshot();
        let map = Links::from_terminal(&terminal, &snapshot, Files::Local("local.test"));
        assert!(matches!(&map.at((0, 1)).unwrap().action,
            Action::LocalFile(target) if target.path.ends_with("/work/a b.rs") && target.position == Some(SourcePosition { line: 10, column: None })));
        for (row, (line, column)) in [(42, Some(7)), (12, None)].into_iter().enumerate() {
            assert!(matches!(&map.at((row + 1, 1)).unwrap().action,
                Action::LocalFile(target) if target.path.ends_with("/work/project/src/main.rs")
                    && target.position == Some(crate::terminal_targets::SourcePosition { line, column })));
        }
        assert!(map.at((3, 1)).is_none());
        assert!(map.at((4, 1)).is_none());
        assert!(matches!(
            &map.at((5, 1)).unwrap().action,
            Action::LocalFile(_)
        ));
    }

    #[test]
    fn local_alternate_screen_can_open_an_absolute_osc8_target() {
        let mut terminal = TerminalModel::new(80, 8, 4);
        terminal.process(b"\x1b]7;file://local.test/project\x07\x1b[?1049h");
        let stream = if cfg!(windows) {
            "\x1b]8;;file:///C:/work/main.rs#L42\x07code\x1b]8;;\x07"
        } else {
            "\x1b]8;;file:///work/main.rs#L42\x07code\x1b]8;;\x07"
        };
        terminal.process(stream.as_bytes());
        let snapshot = terminal.snapshot();
        let map = Links::from_terminal(&terminal, &snapshot, Files::Local("local.test"));
        assert!(matches!(&map.at((0, 1)).unwrap().action,
            Action::LocalFile(file) if file.position == Some(SourcePosition { line: 42, column: None })));
    }

    #[test]
    fn file_links_require_the_ssh_peer_and_override_printed_labels() {
        let output = concat!(
            "\x1b]8;;file://example.test/srv/a%20b\x07report\x1b]8;;\x07\r\n",
            "\x1b]8;;file://other.test/elsewhere\x07/srv/label\x1b]8;;\x07\r\n",
            "\x1b]7;file://other.test/tmp\x07\x1b]8;;file:///srv/hostless\x07report\x1b]8;;\x07\r\n",
            "\x1b]7;file://example.test/tmp\x07\x1b]8;;file:///srv/hostless\x07report\x1b]8;;\x07",
        );
        let links = link_map(60, output, Some("example.test"));
        assert_eq!(links.at((0, 0)).unwrap().action.destination(), "/srv/a b");
        assert!(links.at((1, 0)).is_none());
        assert!(links.at((2, 0)).is_none());
        assert_eq!(
            links.at((3, 0)).unwrap().action.destination(),
            "/srv/hostless"
        );
        assert!(link_map(60, output, None).at((0, 0)).is_none());
    }

    #[test]
    fn relative_osc8_targets_follow_their_own_ssh_directories() {
        let output = concat!(
            "\x1b]8;id=doc;README.md\x07before\x1b]8;;\x07\r\n",
            "\x1b]7;file://example.test/srv/one\x07",
            "\x1b]8;id=doc;README.md\x07one\x1b]8;;\x07\r\n",
            "\x1b]7;file://example.test/srv/two\x07",
            "\x1b]8;id=doc;README.md\x07two\x1b]8;;\x07\r\n",
            "\x1b]7;file://other.test/srv/one\x07",
            "\x1b]8;id=doc;README.md\x07foreign\x1b]8;;\x07\r\n",
            "\x1b]7;file:///srv/unverified\x07",
            "\x1b]8;id=doc;README.md\x07hostless\x1b]8;;\x07",
        );
        let map = link_map(40, output, Some("example.test"));
        for (row, directory) in [(1, "one"), (2, "two")] {
            let link = map.at((row, 0)).unwrap();
            assert!(link.is_explicit());
            assert_eq!(
                link.action.destination(),
                format!("/srv/{directory}/README.md")
            );
            assert_eq!(link.spans, [(row, 0..3)]);
        }
        for row in [0, 3, 4] {
            assert!(map.at((row, 0)).is_none());
        }
    }

    #[test]
    fn relative_osc8_targets_in_the_alternate_screen_use_the_shell_directory() {
        let output = "\x1b]7;file://example.test/srv/project\x07\x1b[?1049h\
                      \x1b]8;;src/main.rs#L42\x1b\\source\x1b]8;;\x1b\\";
        let map = link_map(40, output, Some("example.test"));
        assert!(matches!(
            &map.at((0, 0)).unwrap().action,
            Action::RemotePath(target)
                if target.path == "/srv/project/src/main.rs"
                    && target.position == Some(SourcePosition { line: 42, column: None })
        ));
        assert!(
            link_map(40, output, Some("other.test"))
                .at((0, 0))
                .is_none()
        );
    }
}
