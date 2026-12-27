//! Streaming grapheme continuation in the active terminal grid.

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::grid::Dimensions;
use crate::vte::ansi::LineSize;

use super::{EventListener, Flags, Handler, Point, Term, TermMode};

pub(super) const MAX_CELL_SCALARS: usize = 64;

pub(super) fn is_bidi_format_control(character: char) -> bool {
    matches!(character, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

impl<T: EventListener> Term<T> {
    pub(super) fn extend_printed_grapheme(&mut self, character: char) -> bool {
        let Some(mut lead) = self.printed_grapheme else {
            return false;
        };
        let cursor = &self.grid.cursor;
        if lead.line != cursor.point.line {
            return false;
        }

        let cell = &self.grid[lead];
        let occupied = if cell.flags.contains(Flags::WIDE_CHAR) {
            2
        } else {
            1
        };
        let next = cursor.point.column.0 + usize::from(cursor.input_needs_wrap);
        let suffix = cell.zerowidth().unwrap_or_default();
        if lead.column.0 + occupied != next
            || cell.bidi_prefix().len() + suffix.len() >= MAX_CELL_SCALARS - 1
        {
            return false;
        }

        // A fixed buffer keeps the per-character check allocation-free and
        // bounds both segmentation and width measurement on remote output.
        let mut utf8 = [0; MAX_CELL_SCALARS * 4];
        let mut length = 0;
        for scalar in std::iter::once(cell.c)
            .chain(suffix.iter().copied())
            .chain([character])
        {
            length += scalar.encode_utf8(&mut utf8[length..]).len();
        }
        let Ok(text) = std::str::from_utf8(&utf8[..length]) else {
            return false;
        };
        if text.graphemes(true).nth(1).is_some() {
            return false;
        }

        let width = text.width();
        if width > 2 {
            // A text-default pictograph after ZWJ can temporarily measure
            // three columns until VS16 arrives, even in the next read.
            // Probe that presentation without storing a synthetic selector.
            if occupied != 2 || suffix.last() != Some(&'\u{200d}') || length + 3 > utf8.len() {
                return false;
            }
            let selector = '\u{fe0f}'.encode_utf8(&mut utf8[length..]).len();
            if !std::str::from_utf8(&utf8[..length + selector]).is_ok_and(|s| s.width() == 2) {
                return false;
            }
        } else if width > occupied {
            if cursor.input_needs_wrap {
                if let Some(destination) = self.wrap_printed_grapheme(lead) {
                    lead = destination;
                    self.printed_grapheme = Some(lead);
                }
            } else {
                // The cursor is already on the new continuation cell.
                let columns = self.right_margin().0 + 1;
                if self.mode.contains(TermMode::INSERT) && self.column_in_region() {
                    self.insert_blank(1);
                }
                self.write_wide_spacer();
                self.grid[lead].flags.insert(Flags::WIDE_CHAR);
                self.advance_print_cursor(columns);
            }
        }

        self.append_cell_suffix(lead, character);
        true
    }

    fn wrap_printed_grapheme(&mut self, lead: Point) -> Option<Point> {
        let next = lead.line + 1;
        let scrolls = next == self.scroll_region.end;
        if !self.mode.contains(TermMode::LINE_WRAP)
            || (scrolls && !self.column_in_region())
            || (!scrolls && next > self.bottommost_line())
        {
            return None;
        }

        let full_width = self.horizontal_region.start.0 == 0
            && self.horizontal_region.end.0 == self.columns();
        let destination_columns = if scrolls && full_width {
            // A full-width scroll can recycle a DEC-sized physical row.
            LineSize::DoubleWidth.columns(self.columns())
        } else {
            self.line_columns(if scrolls { lead.line } else { next })
        };
        let left = self.left_margin().0;
        if self.horizontal_region.end.0.min(destination_columns).saturating_sub(left) < 2 {
            return None;
        }

        let soft_wrap_source = full_width && self.grid[lead.line].line_size.is_normal();
        let background = self.grid[lead].bg;
        let mut cell = std::mem::replace(&mut self.grid[lead], background.into());
        cell.flags.remove(Flags::WRAPLINE);
        cell.flags.insert(Flags::WIDE_CHAR);
        self.wrapline();

        let destination = self.grid.cursor.point;
        let columns = self.right_margin().0 + 1;
        if self.mode.contains(TermMode::INSERT) {
            self.insert_blank(2);
        }
        self.write_cell_at_cursor(cell);
        self.grid.cursor.point.column += 1;
        self.write_wide_spacer();
        self.advance_print_cursor(columns);

        if soft_wrap_source && destination.line > self.topmost_line() {
            // The source is now immediately above the glyph. Set its spacer
            // after writing, since replacing old wide cells can clear it.
            let soft_wrap = self.grid[destination.line].line_size.is_normal();
            let source = Point::new(destination.line - 1, lead.column);
            self.grid[source].flags.set(Flags::WRAPLINE | Flags::LEADING_WIDE_CHAR_SPACER, soft_wrap);
        }
        Some(destination)
    }

    pub(super) fn append_cell_suffix(&mut self, point: Point, character: char) {
        let cell = &mut self.grid[point];
        if cell.bidi_prefix().len() + cell.zerowidth().map_or(0, <[char]>::len) < MAX_CELL_SCALARS - 1
        {
            cell.push_zerowidth(character);
            self.damage
                .damage_point(Point::new(point.line.0 as usize, point.column));
        }
    }
}
