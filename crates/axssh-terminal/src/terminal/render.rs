//! Terminal snapshot and styled-cell rendering.

use super::*;

use super::selection::line_wraps_to_next as line_wraps;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{TermDamage, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use std::ops::Range;

impl TerminalModel {
    pub fn snapshot(&mut self) -> TerminalSnapshot {
        let damage = self.refresh_snapshot_lines();
        let content = self.term.renderable_content();
        let grid = self.term.grid();
        let columns = grid.columns();
        let (cursor, cursor_cells) = cursor_geometry(grid, content.cursor.point);
        let cursor_row = usize::try_from(cursor.line.0).unwrap_or(0);
        let cursor_column = cursor.column.0;
        let cursor_shape = match content.cursor.shape {
            CursorShape::Block | CursorShape::Hidden => TerminalCursorShape::Block,
            CursorShape::HollowBlock => TerminalCursorShape::HollowBlock,
            CursorShape::Underline => TerminalCursorShape::Underline,
            CursorShape::Beam => TerminalCursorShape::Beam,
        };
        let cursor_visible = content.display_offset == 0
            && cursor.line.0 >= 0
            && cursor_row < grid.screen_lines()
            && !matches!(content.cursor.shape, CursorShape::Hidden);
        let cursor_text = cursor_visible
            .then(|| &grid[cursor])
            .filter(|cell| !is_wide_continuation(cell))
            .map(|cell| {
                let text = cell_text(cell);
                let rtl = self
                    .snapshot_lines
                    .get(cursor_row)
                    .and_then(|line| {
                        let &visual = line.logical_to_visual.get(cursor_column)?;
                        line.visual_rtl.get(visual)
                    })
                    .copied()
                    .unwrap_or(false);
                if rtl {
                    bidi::mirrored_text(&text)
                } else {
                    text
                }
            })
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| " ".to_owned());

        TerminalSnapshot {
            fixed_columns: self.fixed_columns(),
            lines: self.snapshot_lines.clone(),
            dirty_rows: damage.dirty_rows,
            full_refresh: damage.full_refresh,
            max_columns: columns,
            cursor_row,
            cursor_column,
            cursor_cells,
            cursor_visible,
            cursor_shape,
            cursor_blinking: self.term.cursor_style().blinking,
            foreground_color: display_color(
                &self.term,
                &self.query_palette,
                Color::Named(NamedColor::Foreground),
            ),
            background_color: display_color(
                &self.term,
                &self.query_palette,
                Color::Named(NamedColor::Background),
            ),
            cursor_color: display_color(
                &self.term,
                &self.query_palette,
                Color::Named(NamedColor::Cursor),
            ),
            cursor_text,
            display_offset: content.display_offset,
            viewport_mode: self.viewport_mode(),
            pointer_shape: self.pointer_shapes[usize::from(self.is_alternate_screen())],
            mouse_reporting: self.mouse_reporting(),
            mouse_button_reporting_active: self.mouse_button_reporting_active(),
            mouse_wheel_reporting_active: self.mouse_wheel_reporting_active(),
            bell_revision: self.bell_revision,
        }
    }

    fn refresh_snapshot_lines(&mut self) -> SnapshotDamage {
        let grid = self.term.grid();
        let rows = grid.screen_lines();
        let columns = grid.columns();
        let display_offset = grid.display_offset();
        let dimensions_changed = self.snapshot_lines.len() != rows
            || self.snapshot_columns != columns
            || self.snapshot_display_offset != display_offset;
        let (mut damaged, full_refresh) = if dimensions_changed {
            (vec![true; rows], true)
        } else {
            match self.term.damage() {
                TermDamage::Full => (vec![true; rows], true),
                TermDamage::Partial(damage) => {
                    let mut damaged = vec![false; rows];
                    for bounds in damage.filter(|bounds| bounds.line < rows) {
                        // A changed wrap flag can also split the previous paragraph.
                        let first = bounds.line.saturating_sub(1);
                        let last = (bounds.line + 1).min(rows - 1);
                        damaged[first..=last].fill(true);
                    }
                    (damaged, false)
                }
            }
        };

        let grid = self.term.grid();
        let top = -(display_offset as i32);
        if std::mem::take(&mut self.shell.refresh_marks) {
            damaged.fill(true);
        }
        if self.graphics.take_damage() {
            let graphics = self.graphics.screen(&self.term);
            for (row, dirty) in damaged.iter_mut().enumerate() {
                *dirty |= self
                    .snapshot_lines
                    .get(row)
                    .is_some_and(|line| !line.images.is_empty())
                    || grid[Line(top + row as i32)][..]
                        .iter()
                        .any(|cell| graphics.has_tile(cell));
            }
        }
        let bottom = top + rows as i32;
        if display_offset > 0
            && bottom < grid.screen_lines() as i32
            && line_wraps(grid, Line(bottom - 1))
        {
            // A live edit beyond the viewport can change visible Bidi levels.
            damaged[rows - 1] = true;
        }
        let mut replacements = Vec::new();
        for row in 0..rows {
            if !damaged[row] {
                continue;
            }
            let line = top + row as i32;
            let (paragraph, visual) = if let Some(paragraph) = paragraph_lines(grid, line) {
                let visual = paragraph_columns(grid, paragraph.clone());
                (paragraph, visual)
            } else {
                // Clear old mappings across the visible portion when a
                // paragraph grows past the context limit.
                let mut start = line;
                let mut end = line + 1;
                while start > top && line_wraps(grid, Line(start - 1)) {
                    start -= 1;
                }
                while end < bottom && line_wraps(grid, Line(end - 1)) {
                    end += 1;
                }
                (start..end, Vec::new())
            };
            let start = paragraph.start.max(top);
            let end = paragraph.end.min(bottom);
            for physical in start..end {
                let row = (physical - top) as usize;
                let columns = visual.get((physical - paragraph.start) as usize);
                let mut line = styled_line(
                    &self.term,
                    &self.query_palette,
                    &self.graphics,
                    Line(physical),
                    columns,
                );
                line.failed_prompt = self.shell.failed_prompt(&grid[Line(physical)][..]);
                replacements.push((row, line));
                damaged[row] = false;
            }
        }

        let mut dirty_rows = Vec::new();
        self.snapshot_lines
            .resize_with(rows, || Arc::new(TerminalStyledLine::default()));
        for (row, mut line) in replacements {
            let current = &self.snapshot_lines[row];
            if current.revision != 0
                && current.runs == line.runs
                && current.images == line.images
                && current.failed_prompt == line.failed_prompt
                && current.size == line.size
                && current.visual_to_logical == line.visual_to_logical
                && current.visual_rtl == line.visual_rtl
            {
                continue;
            }
            self.next_line_revision = self.next_line_revision.wrapping_add(1).max(1);
            line.revision = self.next_line_revision;
            self.snapshot_lines[row] = Arc::new(line);
            dirty_rows.push(row);
        }
        dirty_rows.sort_unstable();
        self.snapshot_columns = columns;
        self.snapshot_display_offset = display_offset;
        self.term.reset_damage();
        SnapshotDamage {
            dirty_rows,
            full_refresh,
        }
    }
}

#[derive(Default)]
struct SnapshotDamage {
    dirty_rows: Vec<usize>,
    full_refresh: bool,
}

pub(super) fn visible_contents(term: &Term<TerminalEventListener>) -> String {
    let grid = term.grid();
    let mut contents = String::new();
    for row in 0..grid.screen_lines() {
        let line = Line(row as i32 - grid.display_offset() as i32);
        append_occupied_cells(
            &mut contents,
            grid,
            line,
            0,
            grid.columns().saturating_sub(1),
        );
        if !grid[line][Column(grid.columns().saturating_sub(1))]
            .flags
            .contains(Flags::WRAPLINE)
        {
            contents.push('\n');
        }
    }
    contents.truncate(contents.trim_end_matches('\n').len());
    contents
}

pub(super) fn append_occupied_cells(
    contents: &mut String,
    grid: &alacritty_terminal::Grid<Cell>,
    line: Line,
    start_column: usize,
    end_column: usize,
) {
    let Some(last_column) = occupied_end_column(grid, line, end_column) else {
        return;
    };
    if start_column > last_column {
        return;
    }
    let start_column = if start_column > 0
        && grid[line][Column(start_column)]
            .flags
            .contains(Flags::WIDE_CHAR_SPACER)
        && grid[line][Column(start_column - 1)]
            .flags
            .contains(Flags::WIDE_CHAR)
    {
        start_column - 1
    } else {
        start_column
    };
    for column in start_column..=last_column {
        let cell = &grid[line][Column(column)];
        if is_wide_continuation(cell) {
            continue;
        }
        append_cell_text(contents, cell);
    }
}

pub(super) fn occupied_end_column(
    grid: &alacritty_terminal::Grid<Cell>,
    line: Line,
    maximum: usize,
) -> Option<usize> {
    let maximum = maximum.min(grid[line].line_size.columns(grid.columns()) - 1);
    (0..=maximum)
        .rev()
        .find(|column| !is_default_blank(&grid[line][Column(*column)]))
}

pub(super) fn is_default_blank(cell: &Cell) -> bool {
    cell.c == ' '
        && cell.bidi_prefix().is_empty()
        && cell
            .zerowidth()
            .is_none_or(|characters| characters.is_empty())
        && cell.fg == Color::Named(NamedColor::Foreground)
        && cell.bg == Color::Named(NamedColor::Background)
        && cell.flags.is_empty()
}

fn terminal_color(term: &Term<TerminalEventListener>, color: Color) -> TerminalColor {
    let dynamic_color = |index: usize| {
        term.colors()[index].map(|rgb| TerminalColor::Rgb {
            red: rgb.r,
            green: rgb.g,
            blue: rgb.b,
        })
    };
    match color {
        Color::Indexed(index) => {
            dynamic_color(usize::from(index)).unwrap_or(TerminalColor::Indexed(index))
        }
        Color::Spec(rgb) => TerminalColor::Rgb {
            red: rgb.r,
            green: rgb.g,
            blue: rgb.b,
        },
        Color::Named(named) => dynamic_color(named as usize).unwrap_or({
            if (named as usize) < 16 {
                TerminalColor::Indexed(named as u8)
            } else {
                TerminalColor::Default
            }
        }),
    }
}

/// DECSCNM projects logical colors; it never edits cells or the OSC palette.
fn display_color(
    term: &Term<TerminalEventListener>,
    palette: &TerminalQueryPalette,
    color: Color,
) -> TerminalColor {
    if !term.mode().contains(TermMode::REVERSE_VIDEO) {
        return terminal_color(term, color);
    }
    let reversed_index = |index| match index {
        0 => 7,
        7 => 0,
        8 => 15,
        15 => 8,
        index => index,
    };
    let default_color = |named: NamedColor, fallback: TerminalQueryColor| {
        term.colors()[named as usize].map_or(
            TerminalColor::Rgb {
                red: fallback.red,
                green: fallback.green,
                blue: fallback.blue,
            },
            |rgb| TerminalColor::Rgb {
                red: rgb.r,
                green: rgb.g,
                blue: rgb.b,
            },
        )
    };
    match color {
        Color::Named(NamedColor::Foreground) => {
            default_color(NamedColor::Background, palette.background)
        }
        Color::Named(NamedColor::Background) => {
            default_color(NamedColor::Foreground, palette.foreground)
        }
        Color::Named(NamedColor::Cursor) => {
            let foreground = term.colors()[NamedColor::Foreground].unwrap_or_else(|| {
                super::protocol::default_query_color(NamedColor::Foreground as usize, *palette)
            });
            match term.colors()[NamedColor::Cursor] {
                Some(cursor) if cursor != foreground => terminal_color(term, color),
                _ => default_color(NamedColor::Background, palette.background),
            }
        }
        Color::Indexed(index) => terminal_color(term, Color::Indexed(reversed_index(index))),
        Color::Named(named) if (named as usize) < 16 => {
            terminal_color(term, Color::Indexed(reversed_index(named as u8)))
        }
        _ => terminal_color(term, color),
    }
}

fn terminal_style(
    term: &Term<TerminalEventListener>,
    palette: &TerminalQueryPalette,
    cell: &Cell,
) -> TerminalStyle {
    TerminalStyle {
        text_size: cell.text_size(),
        foreground: display_color(term, palette, cell.fg),
        background: display_color(term, palette, cell.bg),
        bold: cell.flags.contains(Flags::BOLD),
        dim: cell.flags.contains(Flags::DIM),
        italic: cell.flags.contains(Flags::ITALIC),
        blink: if cell.flags.contains(Flags::RAPID_BLINK) {
            TerminalBlink::Rapid
        } else if cell.flags.contains(Flags::SLOW_BLINK) {
            TerminalBlink::Slow
        } else {
            TerminalBlink::None
        },
        underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
        underline_style: terminal_underline_style(cell.flags),
        underline_color: cell
            .underline_color()
            .map(|color| display_color(term, palette, color)),
        strikethrough: cell.flags.contains(Flags::STRIKEOUT),
        inverse: cell.flags.contains(Flags::INVERSE),
        hidden: cell.flags.contains(Flags::HIDDEN),
    }
}

fn terminal_underline_style(flags: Flags) -> TerminalUnderlineStyle {
    if flags.contains(Flags::DOUBLE_UNDERLINE) {
        TerminalUnderlineStyle::Double
    } else if flags.contains(Flags::UNDERCURL) {
        TerminalUnderlineStyle::Curly
    } else if flags.contains(Flags::DOTTED_UNDERLINE) {
        TerminalUnderlineStyle::Dotted
    } else if flags.contains(Flags::DASHED_UNDERLINE) {
        TerminalUnderlineStyle::Dashed
    } else if flags.contains(Flags::UNDERLINE) {
        TerminalUnderlineStyle::Single
    } else {
        TerminalUnderlineStyle::None
    }
}

pub(super) fn is_wide_continuation(cell: &Cell) -> bool {
    cell.flags
        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
}

pub(super) fn cursor_geometry(
    grid: &alacritty_terminal::Grid<Cell>,
    mut cursor: Point,
) -> (Point, usize) {
    let cell = &grid[cursor];
    if cell.flags.contains(Flags::WIDE_CHAR) {
        return (cursor, 2);
    }
    if cell.flags.contains(Flags::WIDE_CHAR_SPACER) && cursor.column.0 > 0 {
        cursor.column -= 1;
        return (cursor, 2);
    }
    if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
        && cursor.line.0 + 1 < grid.screen_lines() as i32
    {
        let next_line = Line(cursor.line.0 + 1);
        if grid[next_line][Column(0)].flags.contains(Flags::WIDE_CHAR) {
            return (Point::new(next_line, Column(0)), 2);
        }
    }
    (cursor, 1)
}

pub(super) fn cell_text(cell: &Cell) -> String {
    let mut text = String::new();
    append_display_cell_text(&mut text, cell);
    text
}

pub(super) fn append_cell_text(text: &mut String, cell: &Cell) {
    append_cell_text_with_tab(text, cell, '\t');
}

fn append_display_cell_text(text: &mut String, cell: &Cell) {
    if is_wide_continuation(cell) {
        return;
    }
    if graphics::is_placeholder(cell) {
        text.push(' ');
        return;
    }
    text.push(if cell.c == '\t' { ' ' } else { cell.c });
    text.extend(
        cell.zerowidth()
            .into_iter()
            .flatten()
            .copied()
            .filter(|&ch| !bidi::is_directional_control(ch)),
    );
}

fn append_cell_text_with_tab(text: &mut String, cell: &Cell, tab_character: char) {
    if is_wide_continuation(cell) {
        return;
    }
    if graphics::is_placeholder(cell) {
        text.push(' ');
        return;
    }
    text.extend(cell.bidi_prefix());
    text.push(if cell.c == '\t' {
        tab_character
    } else {
        cell.c
    });
    for character in cell.zerowidth().into_iter().flatten() {
        text.push(*character);
    }
}

pub(super) fn cell_character_count(cell: &Cell) -> usize {
    if is_wide_continuation(cell) {
        return 0;
    }
    if graphics::is_placeholder(cell) {
        return 1;
    }
    1 + cell.bidi_prefix().len() + cell.zerowidth().map_or(0, <[char]>::len)
}

fn paragraph_lines(grid: &alacritty_terminal::Grid<Cell>, line: i32) -> Option<Range<i32>> {
    let mut start = line;
    let mut end = line + 1;
    while start > grid.topmost_line().0 && line_wraps(grid, Line(start - 1)) {
        start -= 1;
        if end - start > bidi::MAX_PARAGRAPH_ROWS {
            return None;
        }
    }
    while end <= grid.bottommost_line().0 && line_wraps(grid, Line(end - 1)) {
        end += 1;
        if end - start > bidi::MAX_PARAGRAPH_ROWS {
            return None;
        }
    }
    Some(start..end)
}

fn paragraph_columns(
    grid: &alacritty_terminal::Grid<Cell>,
    lines: Range<i32>,
) -> Vec<bidi::VisualColumns> {
    let extents = lines
        .map(|line| {
            let line = Line(line);
            let end =
                occupied_end_column(grid, line, grid.columns() - 1).map_or(0, |column| column + 1);
            (line, end)
        })
        .collect::<Vec<_>>();
    let needs_bidi = extents.iter().any(|&(line, end)| {
        (0..end).any(|column| {
            let cell = &grid[line][Column(column)];
            bidi::needs_bidi(cell.c)
                || !cell.bidi_prefix().is_empty()
                || cell
                    .zerowidth()
                    .into_iter()
                    .flatten()
                    .copied()
                    .any(bidi::needs_bidi)
        })
    });
    if !needs_bidi {
        return Vec::new();
    }

    let mut text = String::new();
    let mut rows = Vec::with_capacity(extents.len());
    for (line, end) in extents {
        let start = text.len();
        let mut cells = Vec::with_capacity(end);
        let mut column = 0;
        while column < end {
            let cell = &grid[line][Column(column)];
            if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) && column + 1 == end {
                break;
            }
            let offset = text.len()
                + cell
                    .bidi_prefix()
                    .iter()
                    .map(|ch| ch.len_utf8())
                    .sum::<usize>();
            let width = 1 + usize::from(cell.flags.contains(Flags::WIDE_CHAR) && column + 1 < end);
            if is_wide_continuation(cell) {
                text.push(' ');
            } else {
                append_cell_text_with_tab(&mut text, cell, ' ');
            }
            if text.len() > bidi::MAX_PARAGRAPH_BYTES {
                return Vec::new();
            }
            cells.push((offset, column..column + width));
            column += width;
        }
        rows.push(bidi::Row {
            bytes: start..text.len(),
            cells,
        });
    }
    bidi::resolve(&text, &rows)
}

fn bidi_runs(
    term: &Term<TerminalEventListener>,
    palette: &TerminalQueryPalette,
    line: Line,
    columns: usize,
    canvas_background: TerminalColor,
    visual: &bidi::VisualColumns,
) -> Vec<TerminalStyledRun> {
    use unicode_bidi::BidiClass;

    let grid = term.grid();
    let mut runs = Vec::<TerminalStyledRun>::new();
    let mut previous = None;
    for column in 0..columns {
        let logical = visual.to_logical.get(column).copied().unwrap_or(column);
        let cell = &grid[line][Column(logical)];
        if is_wide_continuation(cell) {
            continue;
        }
        let width = 1 + usize::from(cell.flags.contains(Flags::WIDE_CHAR) && logical + 1 < columns);
        let rtl = visual.rtl.get(column).copied().unwrap_or(false);
        let column = if width == 2 && rtl {
            column.saturating_sub(1)
        } else {
            column
        };
        let style = terminal_style(term, palette, cell);
        let mut text = cell_text(cell);
        if rtl {
            text = bidi::mirrored_text(&text);
        }
        let hyperlink = cell.hyperlink().map(|link| link.uri().to_owned());
        // Adjacent strong RTL letters share a logical-order shaping run.
        // Other cells use their resolved positions and any mirrored glyph.
        let class = bidi::bidi_class(cell.c);
        let shaping_rtl = rtl && matches!(class, BidiClass::R | BidiClass::AL);
        if width == 1
            && style.text_size == 0
            && let Some(run) = runs.last_mut()
            && run.column + run.cells == column
            && run.style == style
            && run.hyperlink == hyperlink
            && previous.is_some_and(
                |(previous_logical, previous_class, previous_rtl, previous_ascii)| {
                    (shaping_rtl
                        && previous_rtl
                        && previous_class == class
                        && previous_logical == logical + 1)
                        || (!rtl
                            && previous_ascii
                            && text.is_ascii()
                            && previous_logical + 1 == logical)
                },
            )
        {
            if shaping_rtl {
                run.text.insert_str(0, &text);
            } else {
                run.text.push_str(&text);
            }
            run.cells += 1;
        } else {
            runs.push(TerminalStyledRun {
                text,
                column,
                cells: width,
                style,
                hyperlink,
            });
        }
        previous = (width == 1).then_some((
            logical,
            class,
            shaping_rtl,
            !rtl && cell.c.is_ascii() && cell.zerowidth().is_none_or(|suffix| suffix.is_empty()),
        ));
    }
    runs.retain(|run| !invisible_run(&run.text, run.style, canvas_background));
    runs
}

fn invisible_run(text: &str, style: TerminalStyle, canvas_background: TerminalColor) -> bool {
    text.chars().all(|character| character == ' ')
        && style.background == canvas_background
        && !style.inverse
        && !style.underline
        && !style.strikethrough
}

fn cell_contains_non_ascii(cell: &Cell) -> bool {
    !cell.c.is_ascii()
        || cell
            .zerowidth()
            .into_iter()
            .flatten()
            .any(|character| !character.is_ascii())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextBatchKind {
    Ascii,
    BoxDrawing,
}

fn is_box_drawing_char(character: char) -> bool {
    ('\u{2500}'..='\u{257f}').contains(&character)
}

fn text_batch_kind(cell: &Cell) -> Option<TextBatchKind> {
    if !cell_contains_non_ascii(cell) {
        return Some(TextBatchKind::Ascii);
    }
    (is_box_drawing_char(cell.c)
        && cell
            .zerowidth()
            .is_none_or(|characters| characters.is_empty()))
    .then_some(TextBatchKind::BoxDrawing)
}

fn styled_line(
    term: &Term<TerminalEventListener>,
    palette: &TerminalQueryPalette,
    graphics: &graphics::TerminalGraphics,
    line: Line,
    visual: Option<&bidi::VisualColumns>,
) -> TerminalStyledLine {
    let grid = term.grid();
    let size = match grid[line].line_size {
        alacritty_terminal::vte::ansi::LineSize::Normal => TerminalLineSize::Normal,
        alacritty_terminal::vte::ansi::LineSize::DoubleWidth => TerminalLineSize::DoubleWidth,
        alacritty_terminal::vte::ansi::LineSize::DoubleHeightTop => {
            TerminalLineSize::DoubleHeightTop
        }
        alacritty_terminal::vte::ansi::LineSize::DoubleHeightBottom => {
            TerminalLineSize::DoubleHeightBottom
        }
    };
    let columns = grid[line].line_size.columns(grid.columns());
    let canvas_background = if term.mode().contains(TermMode::REVERSE_VIDEO) {
        display_color(term, palette, Color::Named(NamedColor::Background))
    } else {
        TerminalColor::Default
    };
    let mut images: Vec<TerminalImageSpan> = Vec::new();
    let graphic_screen = graphics.screen(term);
    let graphic_tiles = graphic_screen.row_tiles(&grid[line][..Column(columns)]);
    for column in 0..columns {
        let logical = visual
            .and_then(|map| map.to_logical.get(column))
            .copied()
            .unwrap_or(column);
        let graphic = graphic_tiles.get(logical).and_then(Option::as_ref);
        let above_text = graphic.is_some();
        let Some(tile) = graphic.or_else(|| grid[line][Column(logical)].image()) else {
            continue;
        };
        if let Some(span) = images.last_mut()
            && span.column + span.cells == column
            && span.above_text == above_text
            && Arc::ptr_eq(&span.tile.image, &tile.image)
            && span.tile.row == tile.row
            && usize::from(span.tile.column) + span.cells == usize::from(tile.column)
        {
            span.cells += 1;
        } else {
            images.push(TerminalImageSpan {
                column,
                cells: 1,
                tile: tile.clone(),
                above_text,
            });
        }
    }
    if let Some(visual) = visual.filter(|visual| !visual.is_empty()) {
        return TerminalStyledLine {
            images,
            failed_prompt: false,
            revision: 0,
            size,
            runs: bidi_runs(term, palette, line, columns, canvas_background, visual),
            visual_to_logical: visual.to_logical.clone(),
            logical_to_visual: visual.to_visual.clone(),
            visual_rtl: visual.rtl.clone(),
        };
    }
    let mut runs = Vec::new();
    let mut column = 0;
    while column < columns {
        let cell = &grid[line][Column(column)];
        if is_wide_continuation(cell) {
            column += 1;
            continue;
        }
        let style = terminal_style(term, palette, cell);
        let hyperlink = cell.hyperlink();
        let start_column = column;
        let is_wide = cell.flags.contains(Flags::WIDE_CHAR);
        let batch_kind = (!is_wide).then(|| text_batch_kind(cell)).flatten();
        let mut text = String::new();
        append_display_cell_text(&mut text, cell);
        let mut cells = if is_wide { 2 } else { 1 };
        column = column.saturating_add(cells).min(columns);

        if !is_wide && style.text_size == 0 {
            while column < columns {
                let next = &grid[line][Column(column)];
                if next.flags.contains(Flags::WIDE_CHAR)
                    || is_wide_continuation(next)
                    || terminal_style(term, palette, next) != style
                    || next.hyperlink() != hyperlink
                    || batch_kind.is_none()
                    || text_batch_kind(next) != batch_kind
                {
                    break;
                }
                append_display_cell_text(&mut text, next);
                cells += 1;
                column += 1;
            }
        }

        if !invisible_run(&text, style, canvas_background) {
            runs.push(TerminalStyledRun {
                text,
                column: start_column,
                cells,
                style,
                hyperlink: hyperlink.map(|link| link.uri().to_owned()),
            });
        }
    }
    TerminalStyledLine {
        images,
        revision: 0,
        size,
        runs,
        ..Default::default()
    }
}
