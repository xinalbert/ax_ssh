//! ICU4X Unicode properties used by the bidirectional algorithm and renderer.

use icu_properties::CodePointMapData;
use icu_properties::props::{BidiClass as IcuBidiClass, BidiMirroringGlyph, BidiPairedBracketType};
use unicode_bidi::{BidiClass, BidiDataSource, data_source::BidiMatchedOpeningBracket};

pub(super) struct UnicodeBidiData;

impl UnicodeBidiData {
    pub(super) fn mirror(character: char) -> char {
        CodePointMapData::<BidiMirroringGlyph>::new()
            .get(character)
            .mirroring_glyph
            .unwrap_or(character)
    }
}

impl BidiDataSource for UnicodeBidiData {
    fn bidi_class(&self, character: char) -> BidiClass {
        CodePointMapData::<IcuBidiClass>::new()
            .get(character)
            .into()
    }

    fn bidi_matched_opening_bracket(&self, character: char) -> Option<BidiMatchedOpeningBracket> {
        let properties = CodePointMapData::<BidiMirroringGlyph>::new().get(character);
        // Unicode 18 pairs every Bidi_Paired_Bracket with its mirroring glyph.
        let (opening, is_open) = match properties.paired_bracket_type {
            BidiPairedBracketType::Open => (character, true),
            BidiPairedBracketType::Close => (properties.mirroring_glyph?, false),
            _ => return None,
        };
        // UAX #9 BD16 matches the canonically equivalent angle brackets.
        let opening = if opening == '\u{2329}' {
            '\u{3008}'
        } else {
            opening
        };
        Some(BidiMatchedOpeningBracket { opening, is_open })
    }
}
