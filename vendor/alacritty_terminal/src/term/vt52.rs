use std::mem;
use std::ops::Range;

use crate::grid::{Charsets, Dimensions};
use crate::index::{Column, Line};
use crate::term::cell::Cell;
use crate::vte::ansi::{CharsetIndex, StandardCharset};

use super::{Term, TermMode};

const ANSI_MODES: TermMode = TermMode::APP_CURSOR
    .union(TermMode::APP_KEYPAD)
    .union(TermMode::INSERT)
    .union(TermMode::LINE_WRAP)
    .union(TermMode::LINE_FEED_NEW_LINE)
    .union(TermMode::ORIGIN)
    .union(TermMode::LEFT_RIGHT_MARGIN)
    .union(TermMode::REVERSE_VIDEO);

pub(super) struct Vt52AnsiState {
    modes: TermMode,
    charsets: Charsets,
    active_charset: CharsetIndex,
    template: Cell,
    pub(super) vertical: Range<Line>,
    pub(super) horizontal: Range<Column>,
}

impl<T> Term<T> {
    pub(super) fn enter_vt52(&mut self) {
        if self.vt52_ansi_state.is_some() {
            return;
        }
        let vertical = Line(0)..Line(self.screen_lines() as i32);
        let horizontal = Column(0)..Column(self.columns());
        self.vt52_ansi_state = Some(Vt52AnsiState {
            modes: self.mode & ANSI_MODES,
            charsets: mem::take(&mut self.grid.cursor.charsets),
            active_charset: mem::take(&mut self.active_charset),
            template: mem::take(&mut self.grid.cursor.template),
            vertical: mem::replace(&mut self.scroll_region, vertical),
            horizontal: mem::replace(&mut self.horizontal_region, horizontal),
        });
        self.mode.remove(ANSI_MODES);
        self.grid.cursor.charsets[CharsetIndex::G1] = StandardCharset::SpecialCharacterAndLineDrawing;
        self.grid.cursor.input_needs_wrap = false;
        self.mark_fully_damaged();
    }

    pub(super) fn exit_vt52(&mut self) {
        let Some(ansi) = self.vt52_ansi_state.take() else {
            return;
        };
        self.mode.remove(ANSI_MODES);
        self.mode.insert(ansi.modes);
        self.active_charset = ansi.active_charset;
        self.grid.cursor.charsets = ansi.charsets;
        self.grid.cursor.template = ansi.template;
        self.grid.cursor.input_needs_wrap = false;
        self.scroll_region = ansi.vertical;
        self.horizontal_region = ansi.horizontal;
        self.mark_fully_damaged();
    }
}
