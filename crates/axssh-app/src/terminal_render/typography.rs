//! Terminal presentation decisions; source cells and their Unicode stay intact.

use super::{
    RenderedTerminalRun,
    geometry::{GlyphPaths, arrow_path, keyboard_path},
};
#[cfg(feature = "slint-ui")]
use super::{RenderedTerminalShapedRun, RgbColor};
#[cfg(feature = "slint-ui")]
use axssh_terminal::terminal::TerminalStyledLine;
#[cfg(feature = "slint-ui")]
use icu_properties::{
    CodePointMapData,
    props::{BidiClass, Script},
};
use icu_properties::{
    CodePointSetData,
    props::{Emoji, EmojiPresentation},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FontRole {
    #[default]
    Primary,
    Symbol,
    Emoji,
    Shortcut,
}

pub(super) fn font_role(text: &str) -> FontRole {
    if text.is_ascii() {
        FontRole::Primary
    } else if matches!(text, "⌘" | "⌃") {
        FontRole::Shortcut
    } else if text.contains('\u{fe0f}') || text.contains('\u{20e3}') {
        FontRole::Emoji
    } else if text.contains('\u{fe0e}') {
        FontRole::Symbol
    } else if text
        .chars()
        .any(|character| CodePointSetData::new::<EmojiPresentation>().contains(character))
        || (text.contains('\u{200d}') && text.chars().any(is_emoji_symbol))
    {
        FontRole::Emoji
    } else if text.chars().next().is_some_and(is_symbol) {
        FontRole::Symbol
    } else {
        FontRole::Primary
    }
}

#[cfg(feature = "slint-ui")]
include!(concat!(env!("OUT_DIR"), "/nerd_icon_metrics.rs"));

#[cfg(feature = "slint-ui")]
pub(crate) fn nerd_icon_ink(text: &str, bold: bool) -> Option<(f32, f32, bool)> {
    let mut characters = text.chars();
    let point = characters.next()? as u32;
    if characters.next().is_some()
        || !matches!(point, 0xe000..=0xf8ff | 0xf0000..=0xffffd | 0x100000..=0x10fffd)
    {
        return None;
    }
    let maple = if bold { BOLD } else { REGULAR };
    [(maple, false), (FALLBACK, true)]
        .into_iter()
        .find_map(|(metrics, fallback)| {
            let index = metrics.binary_search_by_key(&point, |entry| entry.0).ok()?;
            let (_, left, right) = metrics[index];
            Some((left, right, fallback))
        })
}

fn is_emoji_symbol(character: char) -> bool {
    !character.is_ascii() && CodePointSetData::new::<Emoji>().contains(character)
}

fn is_symbol(character: char) -> bool {
    // Request the symbol family for text-default emoji such as ℹ before
    // the shaper tries its automatic Emoji fallback.
    is_emoji_symbol(character)
        || legacy_computing_symbol(character)
        || matches!(character as u32,
            0x2190..=0x23ff | 0x2460..=0x27bf | 0x27f2..=0x27f3 | 0x27f5..=0x27fa
            | 0x2800..=0x28ff | 0x2934..=0x2935 | 0x29bf | 0x2b00..=0x2bff)
}

pub(super) fn prepare(runs: Vec<RenderedTerminalRun>) -> Vec<RenderedTerminalRun> {
    let mut result: Vec<RenderedTerminalRun> = Vec::with_capacity(runs.len());
    for mut run in runs {
        run.font_role = font_role(&run.text);
        if run.cells == 1 && run.text_size == 0 && run.geometry.set_symbol(&run.text) {
            run.fixed_spacing = run.text.chars().next().is_some_and(fixed_symbol);
            result.push(run);
            continue;
        }
        let characters = run.text.chars().count();
        // A drawable symbol may share an upstream run with neighboring text.
        // Split only code points that each have a known single-cell advance;
        // combining and joined sequences therefore remain together.
        let simple = run.cells == characters
            && (characters == 1
                || run
                    .text
                    .chars()
                    .all(|ch| matches!(ch as u32, 0x2500..=0x257f))
                || run.text.chars().any(single_cell_symbol)
                    && run.text.chars().all(|ch| {
                        single_cell_symbol(ch) || fixed_symbol(ch) || ch.is_ascii() || ch == '·'
                    }));
        if run.text_size != 0 || !simple || run.font_role == FontRole::Emoji || run.text.is_ascii()
        {
            result.push(run);
            continue;
        }
        // The style template must not clone a whole box-line string per cell.
        let text = std::mem::take(&mut run.text);
        for (index, character) in text.chars().enumerate() {
            let mut cell = run.clone();
            cell.text = character.to_string();
            cell.column += index;
            cell.cells = 1;
            cell.font_role = font_role(&cell.text);
            cell.fixed_spacing = fixed_symbol(character);
            cell.geometry = GlyphPaths::default();
            if !cell.geometry.set_symbol(&cell.text) {
                cell.geometry.append(character, 0);
            }
            if let Some(previous) = result.last_mut()
                && can_append(previous, &cell)
            {
                if !cell.geometry.is_empty() {
                    previous.geometry.append(character, previous.cells);
                }
                previous.text.push(character);
                previous.cells += 1;
            } else {
                result.push(cell);
            }
        }
    }
    result
}

#[cfg(feature = "slint-ui")]
struct ShapingRun {
    index: usize,
    script: Script,
    logical_start: usize,
    logical_end: usize,
    rtl: bool,
}

#[cfg(feature = "slint-ui")]
pub(super) fn shape_complex_text(
    runs: &[RenderedTerminalRun],
    line: &TerminalStyledLine,
) -> Vec<RenderedTerminalShapedRun> {
    let mut shaped = Vec::new();
    let mut group = Vec::<ShapingRun>::new();

    for (index, run) in runs.iter().enumerate() {
        let candidate = shaping_run(index, run, line);
        let can_join = candidate.as_ref().is_some_and(|candidate| {
            group.last().is_some_and(|previous| {
                let previous_run = &runs[previous.index];
                let logical_neighbors = if candidate.rtl {
                    candidate.logical_start.checked_add(1) == Some(previous.logical_end)
                } else {
                    previous.logical_end.checked_add(1) == Some(candidate.logical_start)
                };
                previous_run.column + previous_run.cells == run.column
                    && previous.rtl == candidate.rtl
                    && logical_neighbors
                    && previous.script == candidate.script
                    && same_shaping_style(previous_run, run)
            })
        });

        if !can_join {
            if group.len() > 1 {
                shaped.push(finish_shaping_group(runs, &group));
            }
            group.clear();
        }

        if let Some(candidate) = candidate {
            group.push(candidate);
        }
    }

    if group.len() > 1 {
        shaped.push(finish_shaping_group(runs, &group));
    }

    shaped
}

#[cfg(feature = "slint-ui")]
fn shaping_run(
    index: usize,
    run: &RenderedTerminalRun,
    line: &TerminalStyledLine,
) -> Option<ShapingRun> {
    if run.text_size != 0
        || run.cells == 0
        || run.text.is_ascii()
        || run.fixed_spacing
        || !run.geometry.is_empty()
    {
        return None;
    }
    let script = shaping_script(&run.text)?;
    let rtl = run.text.chars().find_map(|character| {
        match CodePointMapData::<BidiClass>::new().get(character) {
            BidiClass::RightToLeft | BidiClass::ArabicLetter => Some(true),
            BidiClass::LeftToRight => Some(false),
            _ => None,
        }
    })?;
    if !rtl
        && !matches!(
            script,
            Script::Bengali | Script::Devanagari | Script::Gujarati | Script::Gurmukhi
        )
    {
        return None;
    }

    let start = run.column;
    let end = start.checked_add(run.cells)?;
    let logical_column = |visual| {
        line.visual_to_logical
            .get(visual)
            .copied()
            .unwrap_or(visual)
    };
    let logical_start = logical_column(start);
    // Slint lays out this group in its own paragraph. The grid must already
    // agree with that direction, including when the Bidi map is absent.
    if (start..end).enumerate().any(|(offset, visual)| {
        let expected = if rtl {
            logical_start.checked_sub(offset)
        } else {
            logical_start.checked_add(offset)
        };
        line.visual_rtl.get(visual).copied().unwrap_or(false) != rtl
            || expected != Some(logical_column(visual))
    }) {
        return None;
    }

    Some(ShapingRun {
        index,
        script,
        logical_start,
        logical_end: logical_column(end - 1),
        rtl,
    })
}

#[cfg(feature = "slint-ui")]
fn shaping_script(text: &str) -> Option<Script> {
    let scripts = CodePointMapData::<Script>::new();
    let mut script = None;
    for character in text.chars() {
        let current = scripts.get(character);
        if matches!(
            current,
            Script::Common | Script::Inherited | Script::Unknown
        ) {
            continue;
        }
        if script.is_some_and(|script| script != current) {
            return None;
        }
        script = Some(current);
    }
    script
}

#[cfg(feature = "slint-ui")]
fn same_shaping_style(left: &RenderedTerminalRun, right: &RenderedTerminalRun) -> bool {
    left.bold == right.bold
        && left.italic == right.italic
        && left.blink == right.blink
        && left.font_role == right.font_role
}

#[cfg(feature = "slint-ui")]
fn finish_shaping_group(
    runs: &[RenderedTerminalRun],
    group: &[ShapingRun],
) -> RenderedTerminalShapedRun {
    let first = &runs[group[0].index];
    let last = &runs[group[group.len() - 1].index];
    let mut text = String::new();
    let mut markup = String::new();

    if first.bold && first.italic {
        markup.push_str("***");
    } else if first.bold {
        markup.push_str("**");
    } else if first.italic {
        markup.push('*');
    }

    if group[0].rtl {
        for candidate in group.iter().rev() {
            append_shaping_span(&mut text, &mut markup, &runs[candidate.index]);
        }
    } else {
        for candidate in group {
            append_shaping_span(&mut text, &mut markup, &runs[candidate.index]);
        }
    }

    if first.bold && first.italic {
        markup.push_str("***");
    } else if first.bold {
        markup.push_str("**");
    } else if first.italic {
        markup.push('*');
    }

    RenderedTerminalShapedRun {
        text,
        markup,
        column: first.column,
        cells: last.column + last.cells - first.column,
        foreground: first.foreground,
        bold: first.bold,
        italic: first.italic,
        blink: first.blink,
        font_role: first.font_role,
    }
}

#[cfg(feature = "slint-ui")]
fn append_shaping_span(text: &mut String, markup: &mut String, run: &RenderedTerminalRun) {
    use std::fmt::Write as _;

    text.push_str(&run.text);
    let RgbColor { red, green, blue } = run.foreground;
    let _ = write!(markup, "<font color=\"#{red:02x}{green:02x}{blue:02x}\">");
    escape_markup_text(markup, &run.text);
    markup.push_str("</font>");
}

#[cfg(feature = "slint-ui")]
fn escape_markup_text(output: &mut String, text: &str) {
    // Terminal output is untrusted text inside Slint's Markdown-based StyledText.
    for character in text.chars() {
        if character.is_ascii_punctuation() {
            output.push('\\');
        }
        output.push(character);
    }
}

fn can_append(left: &RenderedTerminalRun, right: &RenderedTerminalRun) -> bool {
    let geometry = left.geometry.symbol.is_empty()
        && right.geometry.symbol.is_empty()
        && !left.geometry.is_empty()
        && !right.geometry.is_empty()
        && left.geometry.opacity == right.geometry.opacity;
    let symbols = left.geometry.is_empty()
        && right.geometry.is_empty()
        && left.fixed_spacing
        && right.fixed_spacing;
    (geometry || symbols) && same_style(left, right)
}

fn single_cell_symbol(character: char) -> bool {
    matches!(
        character,
        '•' | '◦'
            | '●'
            | '○'
            | '◉'
            | '◎'
            | '◌'
            | '◍'
            | '◐'..='◕'
            | '◴'..='◷'
            | '◯'
            | '⦿'
            | '⏺'
            | '↰'
            | '↱'
            | '↲'
            | '↳'
            | '↴'
            | '⎿'
    ) || matches!(character as u32, 0x2800..=0x28ff)
        || arrow_path(character).is_some()
        || keyboard_path(character).is_some()
}

fn same_style(left: &RenderedTerminalRun, right: &RenderedTerminalRun) -> bool {
    left.column + left.cells == right.column
        && left.foreground == right.foreground
        && left.background == right.background
        && left.decoration_foreground == right.decoration_foreground
        && left.bold == right.bold
        && left.italic == right.italic
        && left.blink == right.blink
        && left.underline == right.underline
        && left.underline_style == right.underline_style
        && left.strikethrough == right.strikethrough
        && left.hyperlink == right.hyperlink
        && left.font_role == right.font_role
}

// Only symbols with the same advance as M in all four bundled Iosevka faces
// can share a fixed-spacing shaping run. Coverage/advances are checked against
// the real fonts, not inferred from a Unicode block or a monospace flag.
pub(super) fn fixed_symbol(character: char) -> bool {
    let point = character as u32;
    legacy_computing_symbol(character)
        || FIXED_SYMBOL_RANGES
            .iter()
            .any(|&(start, end)| (start..=end).contains(&point))
}

fn legacy_computing_symbol(character: char) -> bool {
    // Sextants, mosaics, block elements, and segmented digits supported by
    // all four bundled symbol faces at the Latin cell advance.
    matches!(character as u32, 0x1fb00..=0x1fb8b | 0x1fbf0..=0x1fbf9)
}

const FIXED_SYMBOL_RANGES: &[(u32, u32)] = &[
    (0x2190, 0x21aa),
    (0x21ad, 0x21ae),
    (0x21b0, 0x21d9),
    (0x21de, 0x21e9),
    (0x21f3, 0x21f3),
    (0x21f5, 0x21f5),
    (0x21f7, 0x21fc),
    (0x2200, 0x22d3),
    (0x22d5, 0x22d7),
    (0x22da, 0x22f1),
    (0x22f6, 0x22f8),
    (0x22fd, 0x22ff),
    (0x2302, 0x2302),
    (0x2305, 0x2306),
    (0x2308, 0x230b),
    (0x2310, 0x2310),
    (0x231c, 0x2321),
    (0x2329, 0x232a),
    (0x2336, 0x237a),
    (0x2388, 0x238a),
    (0x2395, 0x2395),
    (0x239b, 0x23ae),
    (0x23b0, 0x23b1),
    (0x23cf, 0x23cf),
    (0x23f4, 0x23fe),
    (0x2500, 0x2600),
    (0x2605, 0x2606),
    (0x2610, 0x2612),
    (0x2630, 0x2637),
    (0x2639, 0x263c),
    (0x2640, 0x2642),
    (0x2660, 0x2667),
    (0x2669, 0x266f),
    (0x2680, 0x2687),
    (0x268a, 0x2691),
    (0x2699, 0x2699),
    (0x269b, 0x269b),
    (0x26a1, 0x26a1),
    (0x26aa, 0x26ab),
    (0x2713, 0x2718),
    (0x271a, 0x271a),
    (0x2731, 0x2731),
    (0x2733, 0x2734),
    (0x2736, 0x273a),
    (0x274c, 0x274c),
    (0x2764, 0x2764),
    (0x276c, 0x2771),
    (0x2776, 0x277f),
    (0x2794, 0x2794),
    (0x27a1, 0x27a1),
    (0x27a4, 0x27a6),
    (0x2b00, 0x2b0d),
    (0x2b12, 0x2b2f),
    (0x2b50, 0x2b55),
    (0x2b58, 0x2b58),
    (0x2b95, 0x2b95),
    (0x2bc0, 0x2bc8),
    (0x2bca, 0x2bcb),
    (0x2be8, 0x2beb),
];

#[cfg(all(test, feature = "slint-ui"))]
mod tests {
    #[test]
    fn styled_terminal_content_escapes_markdown_syntax() {
        let punctuation = (b'!'..=b'~')
            .map(char::from)
            .filter(|character| character.is_ascii_punctuation())
            .collect::<String>();
        let source =
            format!("कर्म *[link](https://example.test) <font color=\"red\"> & \\ {punctuation}");
        let mut escaped = String::new();
        super::escape_markup_text(&mut escaped, &source);
        assert!(escaped.contains(r"\*\[link\]"));
        assert!(escaped.contains(r"\(https\:\/\/example"));
        assert!(escaped.contains(r"\<font"));
        assert!(!escaped.contains("]("));
        assert!(!escaped.contains("color=\""));

        let markup = format!("<font color=\"#123456\">{escaped}</font>");
        let styled = slint::StyledText::from_markdown(&markup)
            .expect("escaped terminal text must parse as one styled text value");
        assert_eq!(i_slint_core::styled_text::get_raw_text(&styled), source);
    }
}
