//! Single-row Kitty text sizing carried with the terminal cells.

use super::*;

pub(super) fn display(term: &mut Term<TerminalEventListener>, metadata: &[u8], text: &[&[u8]]) {
    if text.iter().map(|part| part.len()).sum::<usize>() + text.len().saturating_sub(1) > 4096 {
        return;
    }
    let Ok(metadata) = std::str::from_utf8(metadata) else {
        return;
    };
    let mut width = 0;
    let mut numerator = 0;
    let mut denominator = 0;
    let mut vertical = 0;
    let mut horizontal = 0;
    for field in metadata.split(':').filter(|field| !field.is_empty()) {
        let Some((key, value)) = field.split_once('=') else {
            return;
        };
        match (key, value.parse::<u16>()) {
            ("s", Ok(1)) | ("x" | "y" | "c" | "r", Ok(0)) => {}
            ("w", Ok(value @ 0..=2)) => width = value as usize,
            ("n", Ok(value @ 0..=15)) => numerator = value,
            ("d", Ok(value @ 0..=15)) => denominator = value,
            ("v", Ok(value @ 0..=2)) => vertical = value,
            ("h", Ok(value @ 0..=2)) => horizontal = value,
            _ => return,
        }
    }
    if denominator != 0 && (numerator == 0 || numerator >= denominator) {
        return;
    }
    let Ok(text) = String::from_utf8(text.join(&b';')) else {
        return;
    };
    let limit = if width == 0 { usize::MAX } else { 16 };
    if text.is_empty() || text.chars().any(char::is_control) || text.chars().count() > limit {
        return;
    }
    let size = if denominator == 0 {
        0
    } else {
        numerator | denominator << 4 | vertical << 8 | horizontal << 10
    };
    // Explicit width also requires a separate paint run at base size.
    term.input_sized(&text, width, size | if width == 0 { 0 } else { 1 << 12 });
}
