//! Runtime shell metadata. Cells retain a small lookup key through scrolling and reflow.

use std::{collections::VecDeque, sync::Arc};

use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line},
    term::cell::Flags,
};

use super::{TerminalModel, TerminalSelectionRange};

const MAX_CONTEXTS: usize = 2048;
const MAX_DIRECTORY: usize = 4096;
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
const MAX_SEARCH_ROWS: i32 = 4096;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ShellDirectory {
    #[default]
    Unreported,
    Reported {
        host: String,
        path: String,
    },
    Unavailable,
}

impl ShellDirectory {
    /// A hostless report can be displayed but cannot identify an SSH peer.
    pub fn path_for_host(&self, host: &str) -> Option<&str> {
        let Self::Reported {
            host: reported,
            path,
        } = self
        else {
            return None;
        };
        (!reported.is_empty() && same_host(reported, host)).then_some(path)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShellProgress {
    Normal(u8),
    Error(u8),
    Indeterminate,
    Paused(u8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Prompt,
    Input,
    Output,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Context {
    directory: Arc<ShellDirectory>,
    command: Option<(u64, Phase)>,
}

#[derive(Default)]
pub(super) struct ShellIntegration {
    last_id: u64,
    pub(super) refresh_marks: bool,
    contexts: VecDeque<Context>,
    exits: VecDeque<(u64, Option<i32>)>,
    progress: Option<ShellProgress>,
}

impl ShellIntegration {
    pub(super) fn clear(&mut self) {
        // Do not recycle keys: scrollback can survive both RIS and reconnect.
        self.refresh_marks |= !self.exits.is_empty();
        self.contexts.clear();
        self.exits.clear();
        self.progress = None;
    }

    pub(super) fn failed_prompt(&self, cells: &[alacritty_terminal::term::cell::Cell]) -> bool {
        !self.exits.is_empty()
            && cells.iter().any(|cell| {
                let Some((id, Phase::Prompt | Phase::Input)) =
                    self.context(cell.shell_context()).and_then(|c| c.command)
                else {
                    return false;
                };
                self.exits
                    .binary_search_by_key(&id, |(key, _)| *key)
                    .ok()
                    .is_some_and(|index| self.exits[index].1.is_some_and(|code| code != 0))
            })
    }

    pub(super) fn current_id(&self) -> u64 {
        if self.contexts.is_empty() {
            0
        } else {
            self.last_id
        }
    }

    pub(super) fn output_context(&self) -> Option<u64> {
        matches!(self.contexts.back()?.command, Some((_, Phase::Output))).then_some(self.last_id)
    }

    fn context(&self, id: u64) -> Option<&Context> {
        let distance = usize::try_from(self.last_id.checked_sub(id)?).ok()?;
        self.contexts
            .get(self.contexts.len().checked_sub(distance.checked_add(1)?)?)
    }

    pub(super) fn dispatch(&mut self, params: &[&[u8]]) {
        if let [b"9", b"4", state, rest @ ..] = params {
            let value = match rest {
                [] | [b""] => None,
                [raw] => match unsigned(raw).filter(|v| *v <= 100) {
                    Some(n) => Some(n as u8),
                    None => return,
                },
                _ => return,
            };
            let previous = match self.progress {
                Some(
                    ShellProgress::Normal(n) | ShellProgress::Paused(n) | ShellProgress::Error(n),
                ) => n,
                _ => 0,
            };
            self.progress = match *state {
                b"0" => None,
                b"1" => Some(ShellProgress::Normal(value.unwrap_or(0))),
                b"2" => Some(ShellProgress::Error(value.unwrap_or(previous))),
                b"3" => Some(ShellProgress::Indeterminate),
                b"4" => Some(ShellProgress::Paused(value.unwrap_or(previous))),
                _ => return,
            };
            return;
        }
        let mut next = self.contexts.back().cloned().unwrap_or_default();
        match params {
            [b"7", parts @ ..] => {
                next.directory =
                    Arc::new(directory_uri(parts).unwrap_or(ShellDirectory::Unavailable));
            }
            [b"633", b"P", property, extra @ ..] if property.starts_with(b"Cwd=") => {
                let directory = decode(&property[4..], true).and_then(|path| {
                    let absolute = path.starts_with('/')
                        || (path.as_bytes().get(1..3) == Some(b":\\")
                            && path.as_bytes()[0].is_ascii_alphabetic());
                    (absolute && extra.is_empty()).then_some(ShellDirectory::Reported {
                        host: String::new(),
                        path,
                    })
                });
                next.directory = Arc::new(directory.unwrap_or(ShellDirectory::Unavailable));
            }
            [b"133" | b"633", b"A", ..] => next.command = Some((self.last_id + 1, Phase::Prompt)),
            [b"133" | b"633", b"B", ..] => {
                let Some((id, Phase::Prompt)) = next.command else {
                    return;
                };
                next.command = Some((id, Phase::Input));
            }
            [b"133" | b"633", b"C", ..] => {
                let Some((id, Phase::Input | Phase::Prompt)) = next.command else {
                    return;
                };
                next.command = Some((id, Phase::Output));
            }
            [b"133" | b"633", b"D", status @ ..] => {
                let Some((id, _)) = next.command.take() else {
                    return;
                };
                if self.exits.len() == MAX_CONTEXTS {
                    self.exits.pop_front();
                }
                let code = status
                    .first()
                    .and_then(|raw| std::str::from_utf8(raw).ok()?.parse::<i32>().ok());
                self.refresh_marks |= code.is_some_and(|n| n != 0);
                self.exits.push_back((id, code));
            }
            _ => return,
        }
        if self.contexts.back() != Some(&next) {
            if self.contexts.len() == MAX_CONTEXTS
                && let Some(old) = self.contexts.pop_front()
            {
                self.refresh_marks |=
                    matches!(old.command, Some((_, Phase::Prompt | Phase::Input)));
            }
            self.contexts.push_back(next);
            self.last_id += 1;
        }
    }
}

fn unsigned(bytes: &[u8]) -> Option<i32> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

fn directory_uri(parts: &[&[u8]]) -> Option<ShellDirectory> {
    if parts.iter().map(|p| p.len()).sum::<usize>() + parts.len() > MAX_DIRECTORY + 1 {
        return None;
    }
    let bytes = parts.join(&b';');
    let uri = std::str::from_utf8(&bytes).ok()?.strip_prefix("file://")?;
    let split = uri.find('/')?;
    let (host, path) = uri.split_at(split);
    if host.chars().any(|c| c.is_control() || c.is_whitespace())
        || path.contains(['?', '#'])
        || (!host.is_empty() && url::Host::parse(host).is_err())
        || host.contains(['@', '%', '\\', '?', '#'])
    {
        return None;
    }
    Some(ShellDirectory::Reported {
        host: host.into(),
        path: decode(path.as_bytes(), false)?,
    })
}

/// Decode the two wire formats strictly, keeping literal plus signs in file URIs.
pub(super) fn decode(mut bytes: &[u8], vscode: bool) -> Option<String> {
    if bytes.len() > MAX_DIRECTORY {
        return None;
    }
    let mut decoded = Vec::with_capacity(bytes.len());
    while let Some((&byte, tail)) = bytes.split_first() {
        bytes = tail;
        if vscode && byte == b'\\' {
            let (&escape, rest) = bytes.split_first()?;
            bytes = rest;
            if escape == b'\\' {
                decoded.push(escape);
                continue;
            }
            if escape != b'x' {
                return None;
            }
        } else if vscode || byte != b'%' {
            decoded.push(byte);
            continue;
        }
        let (hex, rest) = bytes.split_at_checked(2)?;
        if !hex.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        decoded.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
        bytes = rest;
    }
    let path = String::from_utf8(decoded).ok()?;
    (!path.chars().any(char::is_control)).then_some(path)
}

pub(super) fn same_host(left: &str, right: &str) -> bool {
    fn normalize(host: &str) -> &str {
        host.trim_matches(['[', ']']).trim_end_matches('.')
    }
    normalize(left).eq_ignore_ascii_case(normalize(right))
}

pub struct ShellCommandView {
    pub range: TerminalSelectionRange,
    pub output: String,
}

impl TerminalModel {
    pub fn clear_shell_integration(&mut self) {
        self.shell.clear();
        self.notifications = Default::default();
        self.inline_images.reset();
        self.graphics.reset();
        self.mime_clipboard = Default::default();
        self.file_transfer.reset();
        self.file_hyperlink_scope += 1;
        self.pointer_shapes.fill(super::TerminalPointerShape::Text);
        self.processor.discard_incomplete_input();
    }

    pub fn shell_progress(&self) -> Option<ShellProgress> {
        self.shell.progress
    }

    pub fn has_shell_commands(&self) -> bool {
        !self.is_alternate_screen()
            && (!self.shell.exits.is_empty()
                || self
                    .shell
                    .contexts
                    .back()
                    .is_some_and(|c| c.command.is_some()))
    }

    pub fn reported_directory(&self) -> &ShellDirectory {
        self.shell
            .contexts
            .back()
            .map_or(&ShellDirectory::Unreported, |c| &c.directory)
    }

    fn shell_cell(&self, row: usize, column: usize) -> Option<u64> {
        let grid = self.term.grid();
        if row >= grid.screen_lines() || column >= grid.columns() {
            return None;
        }
        Some(grid[Line(row as i32 - grid.display_offset() as i32)][Column(column)].shell_context())
    }

    pub fn directory_at_cell(&self, row: usize, column: usize) -> &ShellDirectory {
        match self.shell_cell(row, column) {
            Some(0) if self.is_alternate_screen() => match self.reported_directory() {
                ShellDirectory::Unreported => &ShellDirectory::Unreported,
                _ => &ShellDirectory::Unavailable,
            },
            Some(0) => &ShellDirectory::Unreported,
            Some(id) => self
                .shell
                .context(id)
                .map_or(&ShellDirectory::Unavailable, |c| &c.directory),
            None => &ShellDirectory::Unavailable,
        }
    }

    fn cell_command(&self, row: usize, column: usize) -> Option<u64> {
        if self.is_alternate_screen() {
            return None;
        }
        self.shell
            .context(self.shell_cell(row, column)?)?
            .command
            .map(|(id, _)| id)
    }

    pub fn command_status_at(&self, row: usize, column: usize) -> Option<(bool, Option<i32>)> {
        let command = self.cell_command(row, column)?;
        let exit = self.shell.exits.iter().rev().find(|(id, _)| *id == command);
        Some((exit.is_some(), exit.and_then(|(_, code)| *code)))
    }

    /// Locate the nearest different prompt in physical grid order, including scrollback.
    pub fn adjacent_prompt(
        &mut self,
        row: usize,
        column: usize,
        previous: bool,
    ) -> Option<TerminalSelectionRange> {
        if self.is_alternate_screen() {
            return None;
        }
        self.shell_cell(row, column)?;
        let grid = self.term.grid();
        let start = row as i32 - grid.display_offset() as i32;
        let origin = self.cell_command(row, column);
        let step = if previous { -1 } else { 1 };
        for distance in 0..MAX_SEARCH_ROWS {
            let line = start + distance * step;
            if line < grid.topmost_line().0 || line > grid.bottommost_line().0 {
                break;
            }
            let cells = &grid[Line(line)][..];
            let matches = |(col, cell): &(usize, &alacritty_terminal::term::cell::Cell)| {
                (distance != 0 || (previous && *col < column) || (!previous && *col > column))
                    && self
                        .shell
                        .context(cell.shell_context())
                        .and_then(|c| c.command)
                        .is_some_and(|(id, phase)| {
                            Some(id) != origin && matches!(phase, Phase::Prompt | Phase::Input)
                        })
            };
            let found = if previous {
                cells.iter().enumerate().rev().find(matches)
            } else {
                cells.iter().enumerate().find(matches)
            };
            if let Some((col, cell)) = found {
                let id = cell.shell_context();
                let first = cells[..col]
                    .iter()
                    .rposition(|cell| cell.shell_context() != id)
                    .map_or(0, |i| i + 1);
                let last = cells[col + 1..]
                    .iter()
                    .position(|cell| cell.shell_context() != id)
                    .map_or(cells.len() - 1, |i| col + i);
                let offset = grid.display_offset() as i32;
                if !(0..grid.screen_lines() as i32).contains(&(line + offset)) {
                    self.scroll(-line - offset);
                }
                let visible = (line + self.display_offset() as i32) as usize;
                return Some(TerminalSelectionRange {
                    start_row: visible,
                    end_row: visible,
                    start_column: first,
                    end_column: last,
                });
            }
        }
        None
    }

    /// Highlight the visible part and copy the retained output, including offscreen rows.
    pub fn command_output(&mut self, row: usize, column: usize) -> Option<ShellCommandView> {
        let command = self.cell_command(row, column)?;
        let grid = self.term.grid();
        let origin = row as i32 - grid.display_offset() as i32;
        let belongs = |cell: &alacritty_terminal::term::cell::Cell| {
            self.shell
                .context(cell.shell_context())
                .and_then(|c| c.command)
        };
        let mut first = origin;
        let mut last = origin;
        // Include empty physical rows between marked text. Stop at another command.
        for direction in [-1, 1] {
            let mut line = origin;
            loop {
                line += direction;
                if line < grid.topmost_line().0 || line > grid.bottommost_line().0 {
                    break;
                }
                if (line - origin).abs() >= MAX_SEARCH_ROWS {
                    return None;
                }
                let cells = &grid[Line(line)][..];
                if cells
                    .iter()
                    .any(|cell| belongs(cell).is_some_and(|(id, _)| id == command))
                {
                    if direction < 0 {
                        first = line;
                    } else {
                        last = line;
                    }
                } else if cells
                    .iter()
                    .any(|cell| cell.c != ' ' || belongs(cell).is_some())
                {
                    break;
                }
            }
        }
        let mut first_output = None;
        let mut last_output = None;
        let mut range: Option<TerminalSelectionRange> = None;
        let mut output = String::new();
        let mut preceding = None;
        for line in first..=last {
            let cells = &grid[Line(line)][..];
            let mut columns = cells.iter().enumerate().filter_map(|(col, cell)| {
                (belongs(cell) == Some((command, Phase::Output))).then_some(col)
            });
            let Some(start) = columns.next() else {
                continue;
            };
            let end = columns.next_back().unwrap_or(start);
            first_output.get_or_insert((line, start));
            last_output = Some((line, end));
            if let Some(prev) = preceding {
                for between in prev..line {
                    if !grid[Line(between)][grid.last_column()]
                        .flags
                        .contains(Flags::WRAPLINE)
                    {
                        if output.len() == MAX_OUTPUT_BYTES {
                            return None;
                        }
                        output.push('\n');
                    }
                }
            }
            preceding = Some(line);
            // A later cursor edit can overwrite part of the old output. Exclude those cells.
            for cell in super::render::occupied_end_column(grid, Line(line), end)
                .filter(|last| *last >= start)
                .into_iter()
                .flat_map(|last| &cells[start..=last])
            {
                if belongs(cell) != Some((command, Phase::Output))
                    || super::render::is_wide_continuation(cell)
                {
                    continue;
                }
                let text = cell
                    .bidi_prefix()
                    .iter()
                    .copied()
                    .chain(std::iter::once(cell.c))
                    .chain(cell.zerowidth().into_iter().flatten().copied());
                for character in text {
                    if output.len() + character.len_utf8() > MAX_OUTPUT_BYTES {
                        return None;
                    }
                    output.push(character);
                }
            }
            let visible = line + grid.display_offset() as i32;
            if (0..grid.screen_lines() as i32).contains(&visible) {
                let selected = range.get_or_insert(TerminalSelectionRange {
                    start_row: visible as usize,
                    start_column: start,
                    end_row: visible as usize,
                    end_column: end,
                });
                selected.end_row = visible as usize;
                selected.end_column = end;
            }
        }
        let range = if let Some(range) = range {
            range
        } else {
            let (start, start_column) = first_output?;
            let (end, end_column) = last_output?;
            let offset = grid.display_offset() as i32;
            self.scroll(-start - offset);
            let grid = self.term.grid();
            let top = -(grid.display_offset() as i32);
            let bottom = top + grid.screen_lines() as i32 - 1;
            TerminalSelectionRange {
                start_row: (start - top) as usize,
                start_column,
                end_row: (end.min(bottom) - top) as usize,
                end_column: if end > bottom {
                    grid.columns() - 1
                } else {
                    end_column
                },
            }
        };
        Some(ShellCommandView { range, output })
    }
}
