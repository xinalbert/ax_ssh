//! Bidirectional display coordinates for bounded terminal paragraphs.

use std::ops::Range;

use unicode_bidi::{BidiClass, BidiDataSource, BidiInfo, Level};

mod data;

use self::data::UnicodeBidiData;

pub(super) const MAX_PARAGRAPH_BYTES: usize = 64 * 1024;
pub(super) const MAX_PARAGRAPH_ROWS: i32 = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct VisualColumns {
    pub(super) to_logical: Vec<usize>,
    pub(super) to_visual: Vec<usize>,
    pub(super) rtl: Vec<bool>,
}

impl VisualColumns {
    pub(super) fn is_empty(&self) -> bool {
        self.to_logical.is_empty()
    }
}

pub(super) fn needs_bidi(character: char) -> bool {
    if character.is_ascii() {
        return false;
    }
    matches!(
        bidi_class(character),
        BidiClass::R
            | BidiClass::AL
            | BidiClass::AN
            | BidiClass::LRE
            | BidiClass::LRO
            | BidiClass::RLE
            | BidiClass::RLO
            | BidiClass::PDF
            | BidiClass::LRI
            | BidiClass::RLI
            | BidiClass::FSI
            | BidiClass::PDI
    )
}

pub(super) fn bidi_class(character: char) -> BidiClass {
    UnicodeBidiData.bidi_class(character)
}

pub(super) fn is_directional_control(character: char) -> bool {
    matches!(character, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub(super) fn mirrored_text(text: &str) -> String {
    text.chars().map(UnicodeBidiData::mirror).collect()
}

/// Store each occupied grapheme's paragraph byte offset and entire cell span.
pub(super) struct Row {
    pub(super) bytes: Range<usize>,
    pub(super) cells: Vec<(usize, Range<usize>)>,
}

pub(super) fn resolve(text: &str, rows: &[Row]) -> Vec<VisualColumns> {
    let mut result = vec![VisualColumns::default(); rows.len()];
    if text.is_empty() || text.len() > MAX_PARAGRAPH_BYTES {
        return result;
    }
    let bidi = BidiInfo::new_with_data_source(&UnicodeBidiData, text, None);
    let [paragraph] = bidi.paragraphs.as_slice() else {
        return result;
    };
    for (row, columns) in rows.iter().zip(&mut result) {
        let Some((_, last)) = row.cells.last() else {
            continue;
        };
        let levels = bidi.reordered_levels(paragraph, row.bytes.clone());
        let levels = row
            .cells
            .iter()
            .map(|(offset, _)| levels[*offset])
            .collect::<Vec<_>>();
        if !levels.iter().any(Level::is_rtl) {
            continue;
        }
        columns.to_logical.reserve(last.end);
        columns.to_visual.resize(last.end, 0);
        columns.rtl.reserve(last.end);
        for index in BidiInfo::reorder_visual(&levels) {
            let span = row.cells[index].1.clone();
            let rtl = levels[index].is_rtl();
            let mut push = |logical| {
                columns.to_visual[logical] = columns.to_logical.len();
                columns.to_logical.push(logical);
                columns.rtl.push(rtl);
            };
            if rtl {
                span.rev().for_each(&mut push);
            } else {
                span.for_each(&mut push);
            }
        }
    }
    result
}
