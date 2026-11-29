//! AxSSH left/right margins and bounded rectangular grid operations.

use std::cmp;
use std::ops::Range;

use crate::grid::Dimensions;
use crate::index::{Column, Line};
use crate::term::cell::Flags;
use crate::term::Term;

impl<T> Term<T> {
    pub(super) fn column_in_region(&self) -> bool {
        self.horizontal_region.contains(&self.grid.cursor.point.column)
    }

    /// Relative motion can approach margins from outside without jumping back.
    pub(super) fn left_margin(&self) -> Column {
        if self.grid.cursor.point.column < self.horizontal_region.start {
            Column(0)
        } else {
            self.horizontal_region.start
        }
    }

    pub(super) fn right_margin(&self) -> Column {
        let right = if self.grid.cursor.point.column >= self.horizontal_region.end {
            self.last_column()
        } else {
            self.horizontal_region.end - 1
        };
        cmp::min(right, Column(self.line_columns(self.grid.cursor.point.line) - 1))
    }

    pub(super) fn goto_absolute(&mut self, line: Line, column: Column) {
        self.damage_cursor();
        self.grid.cursor.point.line = cmp::max(Line(0), cmp::min(line, self.bottommost_line()));
        self.grid.cursor.point.column = cmp::min(column, Column(self.line_columns(self.grid.cursor.point.line) - 1));
        self.grid.cursor.input_needs_wrap = false;
        self.damage_cursor();
    }

    /// Logical cell range occupied by the glyph intersecting this column.
    pub(super) fn glyph_columns(&self, line: Line, column: usize) -> Range<usize> {
        let flags = self.grid[line][Column(column)].flags;
        if flags.contains(Flags::WIDE_CHAR)
            && column + 1 < self.columns()
            && self.grid[line][Column(column + 1)].flags.contains(Flags::WIDE_CHAR_SPACER)
        {
            column..column + 2
        } else if flags.contains(Flags::WIDE_CHAR_SPACER)
            && column > 0
            && self.grid[line][Column(column - 1)].flags.contains(Flags::WIDE_CHAR)
        {
            column - 1..column + 1
        } else {
            column..column + 1
        }
    }

    /// Clear an entire wide glyph if an operation splits it at this column.
    pub(super) fn split_wide_boundary(&mut self, line: Line, column: Column) {
        if column == 0 || column >= self.columns() {
            return;
        }
        if self.grid[line][column].flags.contains(Flags::WIDE_CHAR_SPACER) {
            for col in [column - 1, column] {
                let cell = &mut self.grid[line][col];
                *cell = cell.bg.into();
            }
        }
    }

    /// Moving/truncating a rectangle must never leave isolated wide halves.
    pub(super) fn repair_wide_line(&mut self, line: Line) {
        let columns = self.columns();
        let mut col = 0;
        while col < columns {
            let flags = self.grid[line][Column(col)].flags;
            if flags.contains(Flags::WIDE_CHAR)
                && col + 1 < columns
                && self.grid[line][Column(col + 1)].flags.contains(Flags::WIDE_CHAR_SPACER)
            {
                col += 2;
                continue;
            }
            if flags.intersects(Flags::WIDE_CHAR | Flags::WIDE_CHAR_SPACER) {
                let cell = &mut self.grid[line][Column(col)];
                *cell = cell.bg.into();
            }
            col += 1;
        }
    }

    /// Partial rows cannot be rotated into the full-width history buffer.
    /// Traversal order permits in-place moves with one owned cell at a time.
    pub(super) fn scroll_rectangle(&mut self, region: Range<Line>, lines: usize, down: bool) {
        let height = (region.end - region.start).0 as usize;
        let lines = cmp::min(lines, height);
        if lines == 0 {
            return;
        }
        let columns = self.horizontal_region.clone();
        let bg = self.grid.cursor.template.bg;
        let last_column = self.last_column();
        for row in region.start.0..region.end.0 {
            let line = Line(row);
            self.split_wide_boundary(line, columns.start);
            self.split_wide_boundary(line, columns.end);
            self.grid[line][last_column].flags.remove(Flags::WRAPLINE);
        }
        for offset in 0..height {
            let target = if down { height - 1 - offset } else { offset };
            let line = region.start + target;
            let source = if down {
                target.checked_sub(lines)
            } else {
                target.checked_add(lines).filter(|row| *row < height)
            };
            for column in columns.start.0..columns.end.0 {
                let column = Column(column);
                let mut cell = match source {
                    Some(source) => self.grid[region.start + source][column].clone(),
                    None => bg.into(),
                };
                cell.flags.remove(Flags::WRAPLINE | Flags::LEADING_WIDE_CHAR_SPACER);
                self.grid[line][column] = cell;
            }
            self.repair_wide_line(line);
        }
        self.selection = self.selection.take().filter(|s| !s.intersects_range(region));
        self.mark_fully_damaged();
    }
}
