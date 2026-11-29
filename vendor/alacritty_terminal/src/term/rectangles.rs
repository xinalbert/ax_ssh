//! DEC editing of rectangles on the active screen.

use std::cmp;
use std::ops::Range;

use crate::grid::Dimensions;
use crate::index::{Column, Line};
use crate::term::cell::{Cell, Flags};
use crate::vte::ansi::Rectangle;

use super::{Term, TermMode};

const WIDE: Flags = Flags::WIDE_CHAR.union(Flags::WIDE_CHAR_SPACER);
const ROW_BOUNDARY: Flags = Flags::WRAPLINE.union(Flags::LEADING_WIDE_CHAR_SPACER);

impl<T> Term<T> {
    pub(super) fn copy_cells_in_rectangle(&mut self, area: Rectangle, top: u16, left: u16) {
        let (source_rows, source_columns) = self.rectangle_ranges(area);
        let (target_rows, target_columns) =
            self.rectangle_ranges(Rectangle { top, left, bottom: 0, right: 0 });
        if source_rows.is_empty() || source_columns.is_empty() {
            return;
        }

        let height = cmp::min(source_rows.len(), target_rows.len());
        let copy_backwards = target_rows.start > source_rows.start;
        let mut buffer = Vec::with_capacity(cmp::min(source_columns.len(), target_columns.len()));
        for row in 0..height {
            let offset = if copy_backwards { height - row - 1 } else { row };
            let source = Line((source_rows.start + offset) as i32);
            let target = Line((target_rows.start + offset) as i32);
            let source_start = source_columns.start;
            let target_start = target_columns.start;
            let source_width = cmp::min(source_columns.end, self.line_columns(source))
                .saturating_sub(source_start);
            let target_width = self.line_columns(target).saturating_sub(target_start);
            let width = cmp::min(source_width, target_width);
            if width == 0 {
                continue;
            }

            let source_end = source_start + width;
            // Read the entire source slice before clearing or writing any target cells.
            for column in source_start..source_end {
                let source_cell = &self.grid[source][Column(column)];
                let mut cell = source_cell.clone();
                if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                    cell = source_cell.bg.into();
                } else if cell.flags.intersects(WIDE) {
                    let glyph = self.glyph_columns(source, column);
                    if glyph.len() != 2 || glyph.start < source_start || glyph.end > source_end {
                        cell = source_cell.bg.into();
                    }
                }
                cell.flags.remove(ROW_BOUNDARY);
                buffer.push(cell);
            }
            self.overwrite_rectangle_row(target, target_start..target_start + width, buffer.drain(..));
        }
    }

    pub(super) fn fill_cells_in_rectangle(&mut self, area: Rectangle, character: char) {
        let mut prototype = self.grid.cursor.template.clone();
        prototype.c = self.grid.cursor.charsets[self.active_charset].map(character);
        prototype.set_hyperlink(None);
        self.replace_rectangle(area, prototype);
    }

    pub(super) fn erase_cells_in_rectangle(&mut self, area: Rectangle, selective: bool) {
        if !selective {
            self.replace_rectangle(area, self.grid.cursor.template.bg.into());
            return;
        }

        let (rows, columns) = self.rectangle_ranges(area);
        for row in rows {
            let line = Line(row as i32);
            let mut column = columns.start;
            let end = cmp::min(columns.end, self.line_columns(line));
            let mut damage = end..end;
            while column < end {
                let glyph = self.glyph_columns(line, column);
                column = glyph.end;
                if glyph.clone().any(|col| self.grid[line][Column(col)].flags.contains(Flags::PROTECTED)) {
                    continue;
                }
                for col in glyph.clone() {
                    let cell = &mut self.grid[line][Column(col)];
                    let mut erased = Cell {
                        fg: cell.fg,
                        bg: cell.bg,
                        flags: cell.flags - (WIDE | Flags::LEADING_WIDE_CHAR_SPACER),
                        ..Cell::default()
                    };
                    erased.set_underline_color(cell.underline_color());
                    *cell = erased;
                }
                damage.start = cmp::min(damage.start, glyph.start);
                damage.end = glyph.end;
            }
            if !damage.is_empty() {
                self.damage_rectangle_row(line, damage);
            }
        }
    }

    fn replace_rectangle(&mut self, area: Rectangle, cell: Cell) {
        let (rows, columns) = self.rectangle_ranges(area);
        for row in rows {
            let line = Line(row as i32);
            let range = columns.start..cmp::min(columns.end, self.line_columns(line));
            if !range.is_empty() {
                self.overwrite_rectangle_row(line, range, std::iter::repeat_with(|| cell.clone()));
            }
        }
    }

    fn overwrite_rectangle_row(
        &mut self,
        line: Line,
        columns: Range<usize>,
        cells: impl Iterator<Item = Cell>,
    ) {
        let damage_start = self.glyph_columns(line, columns.start).start;
        let damage_end = self.glyph_columns(line, columns.end - 1).end;
        let last_column = self.last_column();
        let wraps = self.grid[line][last_column].flags.contains(Flags::WRAPLINE);
        self.split_wide_boundary(line, Column(columns.start));
        self.split_wide_boundary(line, Column(columns.end));
        for (column, cell) in columns.zip(cells) {
            self.grid[line][Column(column)] = cell;
        }
        self.grid[line][last_column].flags.set(Flags::WRAPLINE, wraps);
        self.damage_rectangle_row(line, damage_start..damage_end);
    }

    fn damage_rectangle_row(&mut self, line: Line, columns: Range<usize>) {
        self.damage.damage_line(line.0 as usize, columns.start, columns.end - 1);
        if columns.start == 0 && line > Line(0) && !self.grid[line][Column(0)].flags.contains(Flags::WIDE_CHAR) {
            let previous = line - 1i32;
            let last = self.last_column();
            let flags = &mut self.grid[previous][last].flags;
            if flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                flags.remove(Flags::LEADING_WIDE_CHAR_SPACER);
                self.damage.damage_line(previous.0 as usize, last.0, last.0);
            }
        }
        if self.selection.as_ref().is_some_and(|selection| selection.intersects_range(line..=line)) {
            self.selection = None;
        }
    }

    fn rectangle_ranges(&self, area: Rectangle) -> (Range<usize>, Range<usize>) {
        let (top, left) = if self.mode.contains(TermMode::ORIGIN) {
            (self.scroll_region.start.0 as usize, self.horizontal_region.start.0)
        } else {
            (0, 0)
        };
        (
            rectangle_axis(area.top, area.bottom, top, self.screen_lines()),
            rectangle_axis(area.left, area.right, left, self.columns()),
        )
    }
}

fn rectangle_axis(first: u16, last: u16, origin: usize, limit: usize) -> Range<usize> {
    if last != 0 && first > last {
        return 0..0;
    }
    let start = (usize::from(first.saturating_sub(1)) + origin).min(limit - 1);
    let end = if last == 0 { limit } else { (usize::from(last) + origin).min(limit) };
    start..end
}
