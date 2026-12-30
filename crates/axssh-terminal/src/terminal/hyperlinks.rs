//! OSC 8 targets and their visible cell ranges.

use std::ops::Range;

use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line},
    term::cell::{Flags, Hyperlink},
};

use super::{MAX_HYPERLINK_URI_BYTES, TerminalModel, is_safe_hyperlink_uri, shell};

const MAX_HIGHLIGHT_SPANS: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalHyperlink {
    Web(String),
    File(FileHyperlink),
    Inactive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHyperlink {
    /// Empty for paths on the producing machine. Relative paths need a shell directory.
    pub host: String,
    pub path: String,
    /// The first line of a #L source location, when present.
    pub line: Option<u32>,
}

impl FileHyperlink {
    pub fn matches_host(&self, host: &str) -> bool {
        !self.host.is_empty() && shell::same_host(&self.host, host)
    }
}

fn file_uri_body(uri: &str) -> Option<&str> {
    let (scheme, body) = uri.split_once("://")?;
    scheme.eq_ignore_ascii_case("file").then_some(body)
}

fn is_path_reference(target: &str) -> bool {
    let first = target.split(['/', '#', '?']).next().unwrap_or_default();
    target.starts_with('/') || (!first.is_empty() && !first.contains(':'))
}

pub(super) fn is_file_link(target: &str) -> bool {
    file_uri_body(target).is_some() || is_path_reference(target)
}

fn parse_file_link(target: &str) -> Option<FileHyperlink> {
    if target.len() > MAX_HYPERLINK_URI_BYTES
        || target.contains(['?', '\\'])
        || target.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let file_uri = file_uri_body(target);
    let body = file_uri.unwrap_or(target);
    let (body, line) = if let Some((body, fragment)) = body.split_once('#') {
        (body, Some(parse_source_line_fragment(fragment)?))
    } else {
        (body, None)
    };
    let (host, path) = if file_uri.is_some() {
        body.split_at(body.find('/')?)
    } else if is_path_reference(body) {
        ("", body)
    } else {
        return None;
    };
    if !host.is_empty() && (host.contains(['%', '@']) || url::Host::parse(host).is_err()) {
        return None;
    }
    let decoded = shell::decode(path.as_bytes(), false)?;
    if decoded.starts_with("//")
        || (file_uri.is_none()
            && (decoded.contains('\\') || decoded.starts_with('/') != path.starts_with('/')))
    {
        return None;
    }
    Some(FileHyperlink {
        host: host.to_owned(),
        path: decoded,
        line,
    })
}

/// Parse a GitHub-style source line or line range and return its first line.
pub fn parse_source_line_fragment(fragment: &str) -> Option<u32> {
    fn line(value: &str) -> Option<u32> {
        if !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        value
            .parse::<std::num::NonZeroU32>()
            .ok()
            .map(|line| line.get())
    }
    let range = fragment.strip_prefix('L')?;
    if let Some((first, last)) = range.split_once("-L") {
        let first = line(first)?;
        return (first <= line(last)?).then_some(first);
    }
    line(range)
}

impl TerminalModel {
    fn cell_hyperlink(&self, row: usize, column: usize) -> Option<(Hyperlink, usize)> {
        let grid = self.term.grid();
        if row >= grid.screen_lines() || column >= grid.columns() {
            return None;
        }
        let line = &grid[Line(row as i32 - grid.display_offset() as i32)];
        if column >= line.line_size.columns(grid.columns()) {
            return None;
        }
        let flags = line[Column(column)].flags;
        if flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
            return None;
        }
        let column = if flags.contains(Flags::WIDE_CHAR_SPACER) {
            column.checked_sub(1)?
        } else {
            column
        };
        Some((line[Column(column)].hyperlink()?, column))
    }

    fn hyperlink_span(&self, row: usize, column: usize, link: &Hyperlink) -> Range<usize> {
        let grid = self.term.grid();
        let line = &grid[Line(row as i32 - grid.display_offset() as i32)];
        let columns = line.line_size.columns(grid.columns());
        let same = |column| {
            let cell = &line[Column(column)];
            !cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
                && cell.hyperlink().as_ref() == Some(link)
        };
        let start = (0..column)
            .rev()
            .find(|&index| !same(index))
            .map_or(0, |index| index + 1);
        let end = (column + 1..columns)
            .find(|&index| !same(index))
            .unwrap_or(columns);
        start..end
    }

    /// Return a web link and its contiguous span on the clicked row.
    pub fn hyperlink_at_cell(&self, row: usize, column: usize) -> Option<(String, usize, usize)> {
        let (link, column) = self.cell_hyperlink(row, column)?;
        if !is_safe_hyperlink_uri(link.uri()) {
            return None;
        }
        let span = self.hyperlink_span(row, column, &link);
        Some((link.uri().to_owned(), span.start, span.end))
    }

    /// The OSC 8 identity, URI, and contiguous logical columns at a visible cell.
    pub fn hyperlink_run_at_cell(
        &self,
        row: usize,
        column: usize,
    ) -> Option<(String, String, Range<usize>)> {
        let (link, column) = self.cell_hyperlink(row, column)?;
        let columns = self.hyperlink_span(row, column, &link);
        Some((link.id().to_owned(), link.uri().to_owned(), columns))
    }

    /// Resolve explicit OSC 8 metadata before considering the visible label as plain text.
    pub fn explicit_hyperlink_at_cell(
        &self,
        row: usize,
        column: usize,
    ) -> Option<TerminalHyperlink> {
        let (link, _) = self.cell_hyperlink(row, column)?;
        Some(if is_safe_hyperlink_uri(link.uri()) {
            TerminalHyperlink::Web(link.uri().to_owned())
        } else if link.scope() == self.file_hyperlink_scope
            && let Some(file) = parse_file_link(link.uri())
        {
            TerminalHyperlink::File(file)
        } else {
            TerminalHyperlink::Inactive
        })
    }

    /// Highlight visible occurrences with the same OSC 8 identity, including disjoint runs.
    pub fn hyperlink_spans_at_cell(&self, row: usize, column: usize) -> Vec<(usize, Range<usize>)> {
        let Some((link, column)) = self.cell_hyperlink(row, column) else {
            return Vec::new();
        };
        let clicked = self.hyperlink_span(row, column, &link);
        let mut spans = vec![(row, clicked.clone())];
        let grid = self.term.grid();
        for visible_row in 0..grid.screen_lines() {
            let line = &grid[Line(visible_row as i32 - grid.display_offset() as i32)];
            let columns = line.line_size.columns(grid.columns());
            let mut column = 0;
            while column < columns {
                let cell = &line[Column(column)];
                if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
                    || cell.hyperlink().as_ref() != Some(&link)
                {
                    column += 1;
                    continue;
                }
                let span = self.hyperlink_span(visible_row, column, &link);
                column = span.end;
                if visible_row != row || span != clicked {
                    spans.push((visible_row, span));
                    if spans.len() == MAX_HIGHLIGHT_SPANS {
                        return spans;
                    }
                }
            }
        }
        spans
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc8_file_labels_preserve_uri_and_group_by_id_across_rows() {
        let stream = concat!(
            "\x1b]8;foo=ignored:id=file;file://SERVER/srv/a%20b/%E6%96%87%23.txt\x1b\\↗\x1b]8;;\x07\r\n",
            "\x1b]8;id=file;file://SERVER/srv/a%20b/%E6%96%87%23.txt\x07文\x1b]8;;\x1b\\\r\n",
            "\x1b]8;id=other;file://SERVER/srv/a%20b/%E6%96%87%23.txt\x07z\x1b]8;;\x07\r\n",
            "\x1b]8;id=file;file://SERVER/srv/other\x07z\x1b]8;;\x07",
        );
        let file = FileHyperlink {
            host: "SERVER".into(),
            path: "/srv/a b/文#.txt".into(),
            line: None,
        };
        for split in 0..=stream.len() {
            let mut terminal = TerminalModel::new(12, 4, 10);
            terminal.process(&stream.as_bytes()[..split]);
            terminal.process(&stream.as_bytes()[split..]);
            assert_eq!(
                terminal.explicit_hyperlink_at_cell(0, 0),
                Some(TerminalHyperlink::File(file.clone()))
            );
            assert!(file.matches_host("server."));
            assert_eq!(
                terminal.explicit_hyperlink_at_cell(1, 1),
                Some(TerminalHyperlink::File(file.clone()))
            );
            assert_eq!(
                terminal.hyperlink_spans_at_cell(0, 0),
                [(0, 0..1), (1, 0..2)]
            );
            assert_eq!(terminal.hyperlink_spans_at_cell(2, 0), [(2, 0..1)]);
            assert_eq!(terminal.hyperlink_spans_at_cell(3, 0), [(3, 0..1)]);
        }
    }

    #[test]
    fn osc8_file_label_stays_clickable_after_soft_wrap_and_resize() {
        let mut terminal = TerminalModel::new(16, 4, 10);
        terminal.process(b"\x1b]8;;file:///srv/report.md\x07a long file label\x1b]8;;\x07");
        terminal.resize(10, 4);
        assert!(matches!(
            terminal.explicit_hyperlink_at_cell(1, 6),
            Some(TerminalHyperlink::File(file)) if file.path == "/srv/report.md"
        ));
        assert_eq!(
            terminal.hyperlink_spans_at_cell(0, 0),
            [(0, 0..10), (1, 0..7)]
        );
    }

    #[test]
    fn osc8_file_uri_rejects_malformed_authority_path_and_escape() {
        for uri in [
            "file:/path",
            "file:///raw space",
            "file://user@host/path",
            "file://host:22/path",
            "file://host",
            "file:////unc/path",
            "file:///%2fshare/path",
            "file:///path?query",
            "file:///path#fragment",
            "file:///path#L4-L2",
            "file:///path#L0",
            "file:///path%00",
            "file:///path%0A",
            "file:///path%ff",
            "file:///before\nafter",
            "file:///before\x00after",
            "file:///path%2",
            "file:///path%zz",
            "vscode://file/tmp/main.rs:10",
            "mailto:user@example.test",
            "javascript:alert(1)",
            "//other.test/report",
            "/%2Fother.test/report",
            "%2Fbefore/report",
            "docs/%5Creport",
            "docs/report?query",
            "#L42",
        ] {
            let mut terminal = TerminalModel::new(12, 3, 10);
            terminal.process(format!("\x1b]8;;{uri}\x07x\x1b]8;;\x07y").as_bytes());
            assert_eq!(
                terminal.explicit_hyperlink_at_cell(0, 0),
                Some(TerminalHyperlink::Inactive),
                "{uri}"
            );
            assert_eq!(terminal.explicit_hyperlink_at_cell(0, 1), None);
        }
        let mut terminal = TerminalModel::new(12, 3, 10);
        let oversized = "a".repeat(MAX_HYPERLINK_URI_BYTES);
        terminal.process(format!("\x1b]8;;file:///{oversized}\x07x").as_bytes());
        assert_eq!(terminal.explicit_hyperlink_at_cell(0, 0), None);
    }

    #[test]
    fn osc8_markdown_paths_share_the_file_link_scope() {
        let mut terminal = TerminalModel::new(30, 4, 10);
        terminal.process(
            b"\x1b]8;;docs/my%20report.md#L42-L49\x1b\\report\x1b]8;;\x1b\\\r\n\
              \x1b]8;;/work/readme.md\x07readme\x1b]8;;\x07",
        );
        for (row, path, line) in [
            (0, "docs/my report.md", Some(42)),
            (1, "/work/readme.md", None),
        ] {
            assert_eq!(
                terminal.explicit_hyperlink_at_cell(row, 0),
                Some(TerminalHyperlink::File(FileHyperlink {
                    host: String::new(),
                    path: path.into(),
                    line,
                }))
            );
        }
        terminal.clear_shell_integration();
        for row in 0..2 {
            assert_eq!(
                terminal.explicit_hyperlink_at_cell(row, 0),
                Some(TerminalHyperlink::Inactive)
            );
        }
    }

    #[test]
    fn osc8_file_link_scope_expires_on_reconnect_and_restore() {
        let stream = "\x1b]8;id=path;file:///tmp/report\x07old";
        let mut terminal = TerminalModel::new(12, 3, 10);
        terminal.process(stream.as_bytes());
        assert!(matches!(
            terminal.explicit_hyperlink_at_cell(0, 0),
            Some(TerminalHyperlink::File(_))
        ));
        terminal.clear_shell_integration();
        terminal.process(b"x\x1b]8;id=path;file:///tmp/report\x07new");
        for column in [0, 3] {
            assert_eq!(
                terminal.explicit_hyperlink_at_cell(0, column),
                Some(TerminalHyperlink::Inactive)
            );
        }
        assert_eq!(terminal.hyperlink_spans_at_cell(0, 4), [(0, 4..7)]);
        let restored = TerminalModel::from_text(stream, 12, 3, 10);
        assert_eq!(
            restored.explicit_hyperlink_at_cell(0, 0),
            Some(TerminalHyperlink::Inactive)
        );
    }
}
