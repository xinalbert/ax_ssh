//! DEC protected-character state and selective erase operations.

use std::cmp;

use crate::grid::Dimensions;
use crate::index::{Column, Line};
use crate::term::cell::{Cell, Flags};
use crate::term::{Term, ansi};

impl<T> Term<T> {
    fn erase_unprotected_range(&mut self, line: Line, start: usize, end: usize, bg: ansi::Color) {
        let mut column = start;
        let mut damage_start = None;
        let mut damage_end = 0;

        while column < end {
            let flags = self.grid[line][Column(column)].flags;
            let (glyph_start, glyph_end) = if flags.contains(Flags::WIDE_CHAR)
                && column + 1 < self.columns()
                && self.grid[line][Column(column + 1)].flags.contains(Flags::WIDE_CHAR_SPACER)
            {
                (column, column + 2)
            } else if flags.contains(Flags::WIDE_CHAR_SPACER)
                && column > 0
                && self.grid[line][Column(column - 1)].flags.contains(Flags::WIDE_CHAR)
            {
                (column - 1, column + 1)
            } else {
                (column, column + 1)
            };

            let protected = (glyph_start..glyph_end).any(|index| {
                self.grid[line][Column(index)].flags.contains(Flags::PROTECTED)
            });
            if !protected {
                for index in glyph_start..glyph_end {
                    self.grid[line][Column(index)] = Cell::from(bg);
                }
                damage_start = Some(damage_start.map_or(glyph_start, |current: usize| {
                    cmp::min(current, glyph_start)
                }));
                damage_end = cmp::max(damage_end, glyph_end);
            }
            column = cmp::max(column + 1, glyph_end);
        }

        if let Some(start) = damage_start {
            self.damage
                .damage_line(line.0 as usize, start, damage_end.saturating_sub(1));
        }
    }

    pub(super) fn selectively_clear_line(&mut self, mode: ansi::LineClearMode) {
        let cursor = self.grid.cursor.point;

        let columns = self.line_columns(cursor.line);
        let (start, end) = match mode {
            ansi::LineClearMode::Right => (cursor.column.0, columns),
            ansi::LineClearMode::Left => (0, cmp::min(cursor.column.0 + 1, columns)),
            ansi::LineClearMode::All => (0, columns),
        };
        let bg = self.grid.cursor.template.bg;
        self.erase_unprotected_range(cursor.line, start, end, bg);
        self.grid.cursor.input_needs_wrap = false;

        let selected_line = cursor.line..=cursor.line;
        self.selection = self
            .selection
            .take()
            .filter(|selection| !selection.intersects_range(selected_line));
    }

    pub(super) fn selectively_clear_screen(&mut self, mode: ansi::ClearMode) {
        let cursor = self.grid.cursor.point;
        let screen_lines = self.screen_lines();
        let bg = self.grid.cursor.template.bg;
        let mut affected_start = Line(0);
        let mut affected_end = Line(screen_lines as i32);

        match &mode {
            ansi::ClearMode::Below => affected_start = cursor.line,
            ansi::ClearMode::Above => affected_end = cursor.line + 1,
            ansi::ClearMode::All => self.selection = None,
            ansi::ClearMode::Saved => return,
        }

        for row in affected_start.0..affected_end.0 {
            let line = Line(row);
            let columns = self.line_columns(line);
            let (start, end) = if line == cursor.line {
                match &mode {
                    ansi::ClearMode::Below => (cursor.column.0, columns),
                    ansi::ClearMode::Above => (0, cmp::min(cursor.column.0 + 1, columns)),
                    ansi::ClearMode::All | ansi::ClearMode::Saved => (0, columns),
                }
            } else {
                (0, columns)
            };
            self.erase_unprotected_range(line, start, end, bg);
        }

        if !matches!(&mode, ansi::ClearMode::All) {
            let affected = affected_start..affected_end;
            self.selection = self
                .selection
                .take()
                .filter(|selection| !selection.intersects_range(affected));
        }
        self.grid.cursor.input_needs_wrap = false;
        self.mark_fully_damaged();
    }
}
