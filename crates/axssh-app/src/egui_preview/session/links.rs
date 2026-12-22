use std::{collections::HashMap, ops::Range};

use axssh_terminal::terminal::{TerminalModel, TerminalSnapshot, TerminalStyledLine};

use super::Cell;
use crate::terminal_targets::{browser_url, terminal_urls};

#[derive(Default)]
pub(in crate::egui_preview) struct WebLinks {
    rows: Vec<Vec<LinkSpan>>,
    targets: Vec<WebLink>,
}

struct LinkSpan {
    columns: Range<usize>,
    target: Option<usize>,
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::egui_preview) struct WebLink {
    pub(in crate::egui_preview) url: String,
    pub(in crate::egui_preview) spans: Vec<(usize, Range<usize>)>,
    identity: Option<String>,
}

impl WebLinks {
    pub(in crate::egui_preview) fn from_terminal(
        terminal: &TerminalModel,
        snapshot: &TerminalSnapshot,
    ) -> Self {
        let mut map = Self {
            rows: (0..snapshot.lines.len()).map(|_| Vec::new()).collect(),
            targets: Vec::new(),
        };
        let mut explicit = HashMap::new();
        let mut may_have_text_urls = false;
        for (row, line) in snapshot.lines.iter().enumerate() {
            may_have_text_urls |= line.runs.iter().any(|run| run.text.contains(':'));
            if line.runs.iter().any(|run| run.hyperlink.is_some()) {
                let mut column = 0;
                while column < snapshot.max_columns {
                    let Some((id, uri, columns)) = terminal.hyperlink_run_at_cell(row, column)
                    else {
                        column += 1;
                        continue;
                    };
                    column = columns.end;
                    let target =
                        *explicit
                            .entry((id.clone(), uri))
                            .or_insert_with_key(|(_, uri)| {
                                browser_url(uri).map(|url| map.add_target(url, Some(id)))
                            });
                    // An explicit destination takes precedence over its visible label.
                    for span in visual_spans(line, columns) {
                        map.add_span(row, span, target);
                    }
                }
            }
        }
        if may_have_text_urls {
            let mut row = 0;
            while row < snapshot.lines.len() {
                let Some(context) = terminal.visible_logical_line_target_context_at_cell(row, 0)
                else {
                    row += 1;
                    continue;
                };
                row = context.rows.last().map_or(row + 1, |last| last.row + 1);
                for (url, segments) in terminal_urls(&context) {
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
                                existing.columns.start < span.end
                                    && span.start < existing.columns.end
                            })
                        })
                    {
                        continue;
                    }
                    let target = map.add_target(url, None);
                    for (row, span) in spans {
                        map.add_span(row, span, Some(target));
                    }
                }
            }
        }
        map
    }

    pub(in crate::egui_preview) fn at(&self, (row, column): Cell) -> Option<&WebLink> {
        let span = self
            .rows
            .get(row)?
            .iter()
            .find(|span| span.columns.contains(&column))?;
        self.targets.get(span.target?)
    }

    fn add_target(&mut self, url: String, identity: Option<String>) -> usize {
        let id = self.targets.len();
        self.targets.push(WebLink {
            url,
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

    fn links(columns: usize, output: &str) -> WebLinks {
        let mut terminal = TerminalModel::new(columns, 6, 100);
        terminal.process(output.as_bytes());
        let snapshot = terminal.snapshot();
        WebLinks::from_terminal(&terminal, &snapshot)
    }

    #[test]
    fn plain_url_wraps_and_stops_at_prose_punctuation() {
        let links = links(20, "网址 https://example.test/a?q=1。后面");
        let url = links.at((0, 5)).unwrap();
        assert_eq!(url.url, "https://example.test/a?q=1");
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
        assert_eq!(first.url, "https://actual.test/");
        assert_eq!(first.spans, [(0, 0..4), (1, 0..4)]);
        assert_eq!(links.at((2, 3)).unwrap().spans, [(2, 0..5)]);
        assert!(links.at((3, 5)).is_none());
        assert!(links.at((4, 0)).is_none());
    }
}
