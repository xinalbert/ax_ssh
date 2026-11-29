//! DEC dimensions are physical-row attributes, never output character styles.

use std::cmp;

use crate::grid::Dimensions;
use crate::index::{Column, Line};
use crate::term::cell::Flags;
use crate::term::{Term, TermMode};
use crate::vte::ansi::LineSize;

impl<T> Term<T> {
    pub(super) fn line_columns(&self, line: Line) -> usize {
        self.grid[line].line_size.columns(self.columns())
    }

    pub(super) fn clamp_line_cursor(&mut self) {
        let last = Column(self.line_columns(self.grid.cursor.point.line) - 1);
        self.grid.cursor.point.column = cmp::min(self.grid.cursor.point.column, last);
    }

    pub(super) fn reset_line_sizes(&mut self) {
        let history = self.grid.history_size() as i32;
        for line in (-history..self.screen_lines() as i32).map(Line) {
            self.grid[line].line_size = LineSize::Normal;
        }
        self.mark_fully_damaged();
    }

    pub(super) fn reset_inactive_line_sizes(&mut self) {
        let history = self.inactive_grid.history_size() as i32;
        for line in (-history..self.inactive_grid.screen_lines() as i32).map(Line) {
            self.inactive_grid[line].line_size = LineSize::Normal;
        }
    }

    pub(super) fn reset_all_line_sizes(&mut self) {
        self.reset_line_sizes();
        self.reset_inactive_line_sizes();
    }

    pub(super) fn apply_line_size(&mut self, size: LineSize) {
        if self.mode.contains(TermMode::LEFT_RIGHT_MARGIN) {
            return;
        }
        let line = self.grid.cursor.point.line;
        if self.grid[line].line_size == size {
            return;
        }
        let columns = size.columns(self.columns());
        self.split_wide_boundary(line, Column(columns));
        let bg = self.grid.cursor.template.bg;
        if self.grid[line][Column(columns - 1)].flags.contains(Flags::WIDE_CHAR) {
            self.grid[line][Column(columns - 1)] = bg.into();
        }
        for cell in &mut self.grid[line][Column(columns)..] {
            *cell = bg.into();
        }
        self.grid[line].line_size = size;
        // Keep row dimensions and copy/reflow boundaries aligned. A sized row
        // cannot merge with either neighboring physical row during resize.
        let last = self.last_column();
        self.grid[line][last].flags.remove(Flags::WRAPLINE);
        if line > self.topmost_line() {
            self.grid[line - 1i32][last].flags.remove(Flags::WRAPLINE);
        }
        self.clamp_line_cursor();
        self.grid.cursor.input_needs_wrap = false;
        self.selection = None;
        self.mark_fully_damaged();
    }
}
