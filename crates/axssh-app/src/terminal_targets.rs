//! Bounded recognition of actionable terminal text.
//!
//! This module deliberately receives only a bounded visible logical-line
//! context. It must not retain terminal content, make network requests, or
//! inspect a worker-owned terminal buffer.

use std::sync::LazyLock;

use axssh_terminal::terminal::{
    TerminalModel, TerminalSelectionRange, TerminalTargetContext, parse_source_line_fragment,
};
use regex::Regex;
use url::Url;

const MAX_TARGET_LINE_CHARS: usize = 2_048;
const MAX_TARGET_CHARS: usize = 1_024;

// URL syntax validation and extraction from prose are separate operations.
// Chinese sentence punctuation and quotation marks end a textual candidate;
// literal occurrences in a URL can be percent-encoded. ASCII parentheses and
// brackets stay available for balanced paths, queries, and IPv6 authorities.
const URL_PATTERN: &str = r#"(?i:https?://)[^\s\x00-\x1f\x7f-\x9f<>"'`{}|\\^⟨⟩「」『』（）［］｛｝〈〉《》【】、。，；：！？“”‘’«»‹›]+"#;

static URL_RULES: LazyLock<Option<Regex>> = LazyLock::new(|| match Regex::new(URL_PATTERN) {
    Ok(rules) => Some(rules),
    Err(error) => {
        tracing::error!(%error, "Terminal URL rules could not compile; textual URL recognition disabled");
        None
    }
});

/// Precompile textual URL recognition before creating the first window.
pub(super) fn prepare() {
    LazyLock::force(&URL_RULES);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TerminalTarget {
    Url(String),
    RemotePath(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TerminalTargetSpan {
    pub(super) target: TerminalTarget,
    pub(super) start: usize,
    pub(super) end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TerminalTargetSegment {
    pub(super) row: usize,
    pub(super) start: usize,
    pub(super) end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TerminalTargetMatch {
    pub(super) target: TerminalTarget,
    pub(super) segments: Vec<TerminalTargetSegment>,
}

impl TerminalTargetMatch {
    pub(super) fn selection_range(
        &self,
        terminal: &TerminalModel,
    ) -> Option<TerminalSelectionRange> {
        let first = self.segments.first()?;
        let last = self.segments.last()?;
        let (start_column, _) =
            terminal.visible_row_cell_span_for_characters(first.row, first.start, first.end)?;
        let (_, end_column_exclusive) =
            terminal.visible_row_cell_span_for_characters(last.row, last.start, last.end)?;

        Some(TerminalSelectionRange {
            start_row: first.row,
            start_column,
            end_row: last.row,
            end_column: end_column_exclusive.checked_sub(1)?,
        })
    }
}

fn terminal_target_span_at_cell(text: &str, column: usize) -> Option<TerminalTargetSpan> {
    if text.chars().any(char::is_control) {
        return None;
    }
    let characters = text.chars().collect::<Vec<_>>();
    if characters.len() > MAX_TARGET_LINE_CHARS || column >= characters.len() {
        return None;
    }

    find_url_target(text, column).or_else(|| {
        let (start, end) = token_bounds(&characters, column)?;
        let token = characters[start..end].iter().collect::<String>();
        let candidate = remote_path_candidate(&token)?;
        let end = start + candidate.chars().count();
        (column < end).then(|| TerminalTargetSpan {
            target: TerminalTarget::RemotePath(candidate.to_owned()),
            start,
            end,
        })
    })
}

pub(super) fn terminal_target_match_at_context(
    context: &TerminalTargetContext,
) -> Option<TerminalTargetMatch> {
    if !context
        .rows
        .iter()
        .any(|row| row.row == context.clicked_row)
    {
        return None;
    }
    let text = logical_line_text(context);
    let span = terminal_target_span_at_cell(&text, context.clicked_character)?;
    let segments = target_segments(context, span.start, span.end, text.chars().count())?;
    (!segments.is_empty()).then_some(TerminalTargetMatch {
        target: span.target,
        segments,
    })
}

fn logical_line_text(context: &TerminalTargetContext) -> String {
    context.rows.iter().map(|row| row.text.as_str()).collect()
}

fn target_segments(
    context: &TerminalTargetContext,
    start: usize,
    end: usize,
    total_characters: usize,
) -> Option<Vec<TerminalTargetSegment>> {
    if (context.starts_mid_logical_line && start == 0)
        || (context.ends_mid_logical_line && end == total_characters)
    {
        return None;
    }
    let mut offset = 0;
    Some(
        context
            .rows
            .iter()
            .filter_map(|line| {
                let row_start = offset;
                offset += line.text.chars().count();
                let start = start.max(row_start) - row_start;
                let end = end.min(offset).saturating_sub(row_start);
                (start < end).then_some(TerminalTargetSegment {
                    row: line.row,
                    start,
                    end,
                })
            })
            .collect(),
    )
}

pub(super) fn terminal_urls(
    context: &TerminalTargetContext,
) -> Vec<(String, Vec<TerminalTargetSegment>)> {
    let text = logical_line_text(context);
    let length = text.chars().count();
    if length > MAX_TARGET_LINE_CHARS || text.chars().any(char::is_control) {
        return Vec::new();
    }
    url_candidates(&text)
        .filter_map(|(candidate, start, end)| {
            let url = browser_url(candidate)?;
            Some((url, target_segments(context, start, end, length)?))
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FileTarget {
    pub(crate) path: String,
    pub(crate) position: Option<SourcePosition>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SourcePosition {
    pub(crate) line: u32,
    pub(crate) column: Option<u32>,
}

pub(super) fn terminal_paths(
    context: &TerminalTargetContext,
) -> Vec<(FileTarget, Vec<TerminalTargetSegment>)> {
    let text = logical_line_text(context);
    let chars: Vec<_> = text.chars().collect();
    if chars.len() > MAX_TARGET_LINE_CHARS || chars.iter().any(|c| c.is_control()) {
        return Vec::new();
    }
    let mut offset = 0;
    chars
        .split(|&c| is_token_boundary(c))
        .filter_map(|token| {
            let start = offset;
            offset += token.len() + 1;
            if !token.contains(&'/') {
                return None;
            }
            let token = token.iter().collect::<String>();
            let path = remote_path_candidate(&token)?;
            let segments =
                target_segments(context, start, start + path.chars().count(), chars.len())?;
            Some((
                FileTarget {
                    path: path.to_owned(),
                    position: source_position(trim_terminal_punctuation(&token), path),
                },
                segments,
            ))
        })
        .collect()
}

pub(super) fn browser_url(candidate: &str) -> Option<String> {
    let (scheme, authority) = candidate.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || authority.starts_with('/')
        || candidate.contains('\\')
        || candidate
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let url = Url::parse(candidate).ok()?;
    (url.host().is_some() && url.username().is_empty() && url.password().is_none())
        .then(|| url.into())
}

fn token_bounds(characters: &[char], column: usize) -> Option<(usize, usize)> {
    if is_token_boundary(characters[column]) {
        return None;
    }
    let mut start = column;
    while start > 0 && !is_token_boundary(characters[start - 1]) {
        start -= 1;
    }
    let mut end = column + 1;
    while end < characters.len() && !is_token_boundary(characters[end]) {
        end += 1;
    }
    Some((start, end))
}

fn is_token_boundary(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '\'' | '"' | '<' | '>' | '`' | '|' | '(' | '[' | '{'
        )
}

fn url_candidates(text: &str) -> impl Iterator<Item = (&str, usize, usize)> {
    URL_RULES
        .iter()
        .flat_map(|rules| rules.find_iter(text))
        .filter_map(|matched| {
            let candidate = trim_url_candidate(matched.as_str());
            let candidate_chars = candidate.chars().count();
            let start = text[..matched.start()].chars().count();
            let end = start + candidate_chars;
            (candidate_chars <= MAX_TARGET_CHARS).then_some((candidate, start, end))
        })
}

fn find_url_target(text: &str, column: usize) -> Option<TerminalTargetSpan> {
    for (candidate, start, end) in url_candidates(text) {
        if !(start..end).contains(&column) {
            continue;
        }
        let Ok(url) = Url::parse(candidate) else {
            continue;
        };
        if matches!(url.scheme(), "http" | "https") && url.host().is_some() {
            return Some(TerminalTargetSpan {
                target: TerminalTarget::Url(candidate.to_owned()),
                start,
                end,
            });
        }
    }
    None
}

fn trim_url_candidate(candidate: &str) -> &str {
    let mut parentheses = 0usize;
    let mut brackets = 0usize;
    for (offset, character) in candidate.char_indices() {
        match character {
            '(' => parentheses += 1,
            '[' => brackets += 1,
            ')' if parentheses == 0 => return trim_terminal_punctuation(&candidate[..offset]),
            ']' if brackets == 0 => return trim_terminal_punctuation(&candidate[..offset]),
            ')' => parentheses -= 1,
            ']' => brackets -= 1,
            _ => {}
        }
    }
    trim_terminal_punctuation(candidate)
}

fn remote_path_candidate(token: &str) -> Option<&str> {
    let trimmed = trim_terminal_punctuation(token);
    let candidate = trim_location_suffix(trimmed);
    let bare_source_reference = candidate != trimmed
        && candidate.contains('/')
        && candidate.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
        })
        && candidate
            .rsplit('/')
            .next()
            .and_then(|name| name.rsplit_once('.'))
            .is_some_and(|(stem, ext)| !stem.is_empty() && !ext.is_empty());
    let candidate_chars = candidate.chars().count();
    if candidate_chars == 0
        || candidate_chars > MAX_TARGET_CHARS
        || !(matches_remote_path(candidate) || bare_source_reference)
    {
        return None;
    }
    Some(candidate)
}

fn matches_remote_path(candidate: &str) -> bool {
    (candidate.starts_with('/') || candidate.starts_with("./") || candidate.starts_with("../"))
        && !candidate.chars().any(char::is_control)
}

fn trim_location_suffix(candidate: &str) -> &str {
    if let Some((path, fragment)) = candidate.rsplit_once('#')
        && parse_source_line_fragment(fragment).is_some()
    {
        return path;
    }
    let Some((before_column, column)) = candidate.rsplit_once(':') else {
        return candidate;
    };
    if !is_decimal(column) {
        return candidate;
    }
    match before_column.rsplit_once(':') {
        Some((path, line)) if is_decimal(line) => path,
        _ => before_column,
    }
}

fn positive(value: &str) -> Option<u32> {
    is_decimal(value)
        .then(|| value.parse::<u32>().ok())
        .flatten()
        .filter(|&n| n != 0)
}

fn source_position(token: &str, path: &str) -> Option<SourcePosition> {
    let suffix = token.strip_prefix(path)?;
    if let Some(fragment) = suffix.strip_prefix('#') {
        return Some(SourcePosition {
            line: parse_source_line_fragment(fragment)?,
            column: None,
        });
    }
    let suffix = suffix.strip_prefix(':')?;
    let (line, column) = suffix
        .split_once(':')
        .map_or_else(|| (suffix, None), |(line, column)| (line, positive(column)));
    Some(SourcePosition {
        line: positive(line)?,
        column,
    })
}

fn is_decimal(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn trim_terminal_punctuation(mut candidate: &str) -> &str {
    while let Some(last) = candidate.chars().last() {
        let remove = matches!(last, '.' | ',' | ';' | ':' | '!')
            || (last == ')' && unmatched_closing(candidate, '(', ')'))
            || (last == ']' && unmatched_closing(candidate, '[', ']'))
            || (last == '}' && unmatched_closing(candidate, '{', '}'));
        if !remove {
            break;
        }
        candidate = &candidate[..candidate.len() - last.len_utf8()];
    }
    candidate
}

fn unmatched_closing(candidate: &str, opening: char, closing: char) -> bool {
    candidate
        .chars()
        .filter(|character| *character == closing)
        .count()
        > candidate
            .chars()
            .filter(|character| *character == opening)
            .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_span_stops_before_chinese_prose_without_spaces() {
        prepare();
        assert!(URL_RULES.is_some(), "built-in URL regex must compile");
        let url = "https://www.rfc-editor.org/rfc/rfc9110.html#section-15";
        for suffix in [
            ")。HTTP",
            "）。HTTP",
            "。继续",
            "，后文",
            "；后文",
            "：后文",
            "！后文",
            "？后文",
            "”后文",
            "」后文",
            "》后文",
            "】后文",
        ] {
            let text = format!("参考（{url}{suffix}");
            let expected = TerminalTargetSpan {
                target: TerminalTarget::Url(url.to_owned()),
                start: 3,
                end: 3 + url.len(),
            };
            for column in expected.start..expected.end {
                assert_eq!(
                    terminal_target_span_at_cell(&text, column),
                    Some(expected.clone()),
                    "suffix={suffix}, column={column}"
                );
            }
            for column in expected.end..text.chars().count() {
                assert_eq!(terminal_target_span_at_cell(&text, column), None);
            }
        }
    }

    #[test]
    fn url_matching_preserves_balanced_parentheses_and_ipv6_brackets() {
        for url in [
            "https://example.test/wiki/Function_(mathematics)",
            "https://[2001:db8::1]:8443/path?q=a[0]#fragment",
        ] {
            let text = format!("({url})。HTTP");
            assert_eq!(
                terminal_target_span_at_cell(&text, 10),
                Some(TerminalTargetSpan {
                    target: TerminalTarget::Url(url.to_owned()),
                    start: 1,
                    end: 1 + url.len(),
                })
            );
        }
    }

    #[test]
    fn url_matching_preserves_unicode_and_original_scheme_spelling() {
        let url = "HTTPS://例子.测试/中文路径?q=测试#片段";
        let text = format!("链接：{url}。后文");
        assert_eq!(
            terminal_target_span_at_cell(&text, 4),
            Some(TerminalTargetSpan {
                target: TerminalTarget::Url(url.to_owned()),
                start: 3,
                end: 3 + url.chars().count(),
            })
        );
        let encoded = "https://example.test/path%E3%80%82?q=1&value=2#part";
        assert_eq!(
            terminal_target_span_at_cell(encoded, 12).map(|span| span.target),
            Some(TerminalTarget::Url(encoded.to_owned()))
        );
    }

    #[test]
    fn url_parser_rejects_invalid_hosts_and_ports() {
        for text in [
            "http://[:::1]/path",
            "https://example.test:99999/path",
            "https://bad%2fhost/path",
            "https://:443/path",
        ] {
            assert_eq!(terminal_target_span_at_cell(text, 4), None, "{text}");
        }
    }

    #[test]
    fn url_span_stops_at_unmatched_closing_bracket_before_following_text() {
        for suffix in [")HTTP", "]HTTP"] {
            let url = "https://example.test/path";
            let text = format!("{url}{suffix}");
            assert_eq!(
                terminal_target_span_at_cell(&text, 10),
                Some(TerminalTargetSpan {
                    target: TerminalTarget::Url(url.to_owned()),
                    start: 0,
                    end: url.len(),
                })
            );
            assert_eq!(terminal_target_span_at_cell(&text, url.len() + 1), None);
        }
    }

    #[test]
    fn identifies_web_urls_and_omits_terminal_punctuation() {
        assert_eq!(
            terminal_target_span_at_cell("See https://example.test/releases/v1.2).", 16)
                .map(|span| span.target),
            Some(TerminalTarget::Url(
                "https://example.test/releases/v1.2".to_owned()
            ))
        );
        assert_eq!(
            terminal_target_span_at_cell("See https://example.test/releases/v1.2).", 16),
            Some(TerminalTargetSpan {
                target: TerminalTarget::Url("https://example.test/releases/v1.2".to_owned()),
                start: 4,
                end: 38,
            })
        );
    }

    #[test]
    fn identifies_absolute_and_relative_remote_paths() {
        assert_eq!(
            terminal_target_span_at_cell("open /srv/app/src/main.rs:42:7", 16)
                .map(|span| span.target),
            Some(TerminalTarget::RemotePath(
                "/srv/app/src/main.rs".to_owned()
            ))
        );
        assert_eq!(
            terminal_target_span_at_cell("open ../logs/service.log", 10).map(|span| span.target),
            Some(TerminalTarget::RemotePath("../logs/service.log".to_owned()))
        );
        assert_eq!(
            terminal_target_span_at_cell("open ./build/output", 8).map(|span| span.target),
            Some(TerminalTarget::RemotePath("./build/output".to_owned()))
        );
        assert_eq!(
            terminal_target_span_at_cell("see src/app.rs:42:7", 8).map(|span| span.target),
            Some(TerminalTarget::RemotePath("src/app.rs".to_owned()))
        );
    }

    #[test]
    fn rejects_non_target_text_and_clicks_on_trimmed_suffixes() {
        assert_eq!(terminal_target_span_at_cell("https://", 4), None);
        assert_eq!(terminal_target_span_at_cell("relative/file.txt", 4), None);
        assert_eq!(terminal_target_span_at_cell("example.com:443", 3), None);
        assert_eq!(terminal_target_span_at_cell("/srv/app.rs:42", 12), None);
    }

    #[test]
    fn bounds_and_controls_prevent_untrusted_terminal_text_from_being_parsed() {
        let long = format!("/{}", "a".repeat(MAX_TARGET_CHARS + 1));
        assert_eq!(terminal_target_span_at_cell(&long, 1), None);
        assert_eq!(terminal_target_span_at_cell("/srv/\u{1b}[31mfile", 2), None);
    }

    #[test]
    fn target_span_excludes_location_suffix_and_trailing_punctuation() {
        assert_eq!(
            terminal_target_span_at_cell("open /srv/app/src/main.rs:42:7", 16),
            Some(TerminalTargetSpan {
                target: TerminalTarget::RemotePath("/srv/app/src/main.rs".to_owned()),
                start: 5,
                end: 25,
            })
        );
    }

    #[test]
    fn joins_soft_wrapped_url_and_maps_each_physical_row() {
        let context = TerminalTargetContext {
            rows: vec![
                axssh_terminal::terminal::TerminalTargetRow {
                    row: 0,
                    text: "https://example.test/very-long/".to_owned(),
                },
                axssh_terminal::terminal::TerminalTargetRow {
                    row: 1,
                    text: "path?q=1".to_owned(),
                },
            ],
            clicked_row: 1,
            clicked_character: 33,
            starts_mid_logical_line: false,
            ends_mid_logical_line: false,
        };

        let target = terminal_target_match_at_context(&context).expect("wrapped URL");
        assert_eq!(
            target.target,
            TerminalTarget::Url("https://example.test/very-long/path?q=1".to_owned())
        );
        assert_eq!(
            target.segments,
            vec![
                TerminalTargetSegment {
                    row: 0,
                    start: 0,
                    end: 31,
                },
                TerminalTargetSegment {
                    row: 1,
                    start: 0,
                    end: 8,
                },
            ]
        );
    }

    #[test]
    fn refuses_target_truncated_by_viewport_edge() {
        let context = TerminalTargetContext {
            rows: vec![axssh_terminal::terminal::TerminalTargetRow {
                row: 0,
                text: "https://example.test/partial".to_owned(),
            }],
            clicked_row: 0,
            clicked_character: 10,
            starts_mid_logical_line: false,
            ends_mid_logical_line: true,
        };
        assert_eq!(terminal_target_match_at_context(&context), None);
    }
}
