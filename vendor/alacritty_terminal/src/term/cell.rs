use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bitflags::bitflags;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use super::graphemes::MAX_CELL_SCALARS;
use crate::grid::{self, GridCell};
use crate::index::Column;
use crate::vte::ansi::{Color, Hyperlink as VteHyperlink, NamedColor};

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
    pub struct Flags: u32 {
        const INVERSE                   = 0b0000_0000_0000_0001;
        const BOLD                      = 0b0000_0000_0000_0010;
        const ITALIC                    = 0b0000_0000_0000_0100;
        const BOLD_ITALIC               = 0b0000_0000_0000_0110;
        const UNDERLINE                 = 0b0000_0000_0000_1000;
        const WRAPLINE                  = 0b0000_0000_0001_0000;
        const WIDE_CHAR                 = 0b0000_0000_0010_0000;
        const WIDE_CHAR_SPACER          = 0b0000_0000_0100_0000;
        const DIM                       = 0b0000_0000_1000_0000;
        const DIM_BOLD                  = 0b0000_0000_1000_0010;
        const HIDDEN                    = 0b0000_0001_0000_0000;
        const STRIKEOUT                 = 0b0000_0010_0000_0000;
        const LEADING_WIDE_CHAR_SPACER  = 0b0000_0100_0000_0000;
        const DOUBLE_UNDERLINE          = 0b0000_1000_0000_0000;
        const UNDERCURL                 = 0b0001_0000_0000_0000;
        const DOTTED_UNDERLINE          = 0b0010_0000_0000_0000;
        const DASHED_UNDERLINE          = 0b0100_0000_0000_0000;
        const SLOW_BLINK                = 1 << 15;
        const RAPID_BLINK               = 1 << 16;
        const PROTECTED                 = 1 << 17;
        const ALL_BLINK                 = Self::SLOW_BLINK.bits() | Self::RAPID_BLINK.bits();
        const ALL_UNDERLINES            = Self::UNDERLINE.bits() | Self::DOUBLE_UNDERLINE.bits()
                                        | Self::UNDERCURL.bits() | Self::DOTTED_UNDERLINE.bits()
                                        | Self::DASHED_UNDERLINE.bits();
    }
}

/// Counter for hyperlinks without explicit ID.
static HYPERLINK_ID_SUFFIX: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Hyperlink {
    inner: Arc<HyperlinkInner>,
}

impl Hyperlink {
    pub fn new<T: ToString>(id: Option<T>, uri: String) -> Self {
        Self::new_scoped(id, uri, 0)
    }

    /// Attach an application-owned lifetime to a link without altering its OSC ID.
    pub fn new_scoped<T: ToString>(id: Option<T>, uri: String, scope: u64) -> Self {
        let inner = Arc::new(HyperlinkInner::new(id, uri, scope));
        Self { inner }
    }

    pub fn id(&self) -> &str {
        &self.inner.id
    }

    pub fn uri(&self) -> &str {
        &self.inner.uri
    }

    pub fn scope(&self) -> u64 {
        self.inner.scope
    }
}

impl From<VteHyperlink> for Hyperlink {
    fn from(value: VteHyperlink) -> Self {
        Self::new(value.id, value.uri)
    }
}

impl From<Hyperlink> for VteHyperlink {
    fn from(val: Hyperlink) -> Self {
        VteHyperlink { id: Some(val.id().to_owned()), uri: val.uri().to_owned() }
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
struct HyperlinkInner {
    /// Identifier for the given hyperlink.
    id: String,

    /// Resource identifier of the hyperlink.
    uri: String,

    #[cfg_attr(feature = "serde", serde(skip))]
    scope: u64,
}

impl HyperlinkInner {
    fn new<T: ToString>(id: Option<T>, uri: String, scope: u64) -> Self {
        let id = match id {
            Some(id) => id.to_string(),
            None => {
                let mut id = HYPERLINK_ID_SUFFIX.fetch_add(1, Ordering::Relaxed).to_string();
                id.push_str("_alacritty");
                id
            },
        };

        Self { id, uri, scope }
    }
}

/// Trait for determining if a reset should be performed.
pub trait ResetDiscriminant<T> {
    /// Value based on which equality for the reset will be determined.
    fn discriminant(&self) -> T;
}

impl<T: Copy> ResetDiscriminant<T> for T {
    fn discriminant(&self) -> T {
        *self
    }
}

impl ResetDiscriminant<Color> for Cell {
    fn discriminant(&self) -> Color {
        self.bg
    }
}

/// Dynamically allocated cell content.
///
/// Decoded, runtime-only pixels shared among the occupied terminal cells.
#[derive(Debug)]
pub struct InlineImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct ImageTile {
    pub image: Arc<InlineImage>,
    pub row: u16,
    pub column: u16,
    pub rows: u16,
    pub columns: u16,
}

impl PartialEq for ImageTile {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.image, &other.image)
            && (self.row, self.column, self.rows, self.columns)
                == (other.row, other.column, other.rows, other.columns)
    }
}

impl Eq for ImageTile {}

/// A cell-relative reference to a runtime graphics placement.
#[derive(Clone, Debug)]
pub struct GraphicsTile {
    pub placement: u64,
    pub row: u16,
    pub column: u16,
    // Shared by cells in the placement. The terminal graphics store can
    // release pixels as soon as the last grid reference is erased.
    lifetime: Arc<GraphicsPlacementLifetime>,
}

impl GraphicsTile {
    pub fn new(
        placement: u64,
        row: u16,
        column: u16,
        lifetime: Arc<GraphicsPlacementLifetime>,
    ) -> Self {
        Self { placement, row, column, lifetime }
    }
}

impl PartialEq for GraphicsTile {
    fn eq(&self, other: &Self) -> bool {
        (self.placement, self.row, self.column) == (other.placement, other.row, other.column)
            && Arc::ptr_eq(&self.lifetime, &other.lifetime)
    }
}

impl Eq for GraphicsTile {}

/// Lets image deletion invalidate grid references without traversing scrollback.
#[derive(Debug, Default)]
pub struct GraphicsPlacementLifetime(std::sync::atomic::AtomicBool);

impl GraphicsPlacementLifetime {
    pub fn invalidate(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    fn live(&self) -> bool {
        !self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// This storage is reserved for cell attributes which are rarely set. This allows reducing the
/// allocation required ahead of time for every cell, with some additional overhead when the extra
/// storage is actually required.
#[derive(Default, Debug, Clone, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct CellExtra {
    zerowidth: Vec<char>,
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "Vec::is_empty"))]
    bidi_prefix: Vec<char>,
    underline_color: Option<Color>,
    hyperlink: Option<Hyperlink>,
    /// Opaque, runtime-only shell context for the text written into this cell.
    #[cfg_attr(feature = "serde", serde(skip))]
    shell_context: u64,
    #[cfg_attr(feature = "serde", serde(skip))]
    text_size: u16,
    #[cfg_attr(feature = "serde", serde(skip))]
    image: Option<ImageTile>,
    #[cfg_attr(feature = "serde", serde(skip))]
    graphics_tile: Option<GraphicsTile>,
}

impl CellExtra {
    fn has_text(&self) -> bool {
        !self.bidi_prefix.is_empty()
            || !self.zerowidth.is_empty()
            || self.text_size != 0
            || self.image.is_some()
            || self.graphics_tile.as_ref().is_some_and(|tile| tile.lifetime.live())
    }
}

/// Content and attributes of a single cell in the terminal grid.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Cell {
    pub c: char,
    pub fg: Color,
    pub bg: Color,
    pub flags: Flags,
    pub extra: Option<Arc<CellExtra>>,
}

impl Default for Cell {
    #[inline]
    fn default() -> Cell {
        Cell {
            c: ' ',
            bg: Color::Named(NamedColor::Background),
            fg: Color::Named(NamedColor::Foreground),
            flags: Flags::empty(),
            extra: None,
        }
    }
}

impl Cell {
    pub fn image(&self) -> Option<&ImageTile> {
        self.extra.as_ref()?.image.as_ref()
    }

    pub(super) fn set_image(&mut self, image: ImageTile) {
        Arc::make_mut(self.extra.get_or_insert_with(Default::default)).image = Some(image);
    }

    pub fn graphics_tile(&self) -> Option<&GraphicsTile> {
        self.extra.as_ref()?.graphics_tile.as_ref().filter(|tile| tile.lifetime.live())
    }

    pub fn set_graphics_tile(&mut self, tile: GraphicsTile) {
        Arc::make_mut(self.extra.get_or_insert_with(Default::default)).graphics_tile = Some(tile);
    }

    pub fn text_size(&self) -> u16 {
        self.extra.as_ref().map_or(0, |extra| extra.text_size)
    }

    pub(super) fn set_text_size(&mut self, size: u16) {
        if size != self.text_size() {
            Arc::make_mut(self.extra.get_or_insert_with(Default::default)).text_size = size;
        }
    }

    pub fn shell_context(&self) -> u64 {
        self.extra.as_ref().map_or(0, |extra| extra.shell_context)
    }

    pub fn set_shell_context(&mut self, id: u64) {
        if self.shell_context() != id {
            let extra = self.extra.get_or_insert_with(Default::default);
            Arc::make_mut(extra).shell_context = id;
            if id == 0
                && !extra.has_text()
                && extra.hyperlink.is_none()
                && extra.underline_color.is_none()
            {
                self.extra = None;
            }
        }
    }

    /// Directional formatting scalars before this cell's base character.
    pub fn bidi_prefix(&self) -> &[char] {
        self.extra.as_ref().map_or(&[], |extra| extra.bidi_prefix.as_slice())
    }

    pub(super) fn set_bidi_prefix(&mut self, prefix: Vec<char>) {
        let extra = self.extra.get_or_insert(Default::default());
        Arc::make_mut(extra).bidi_prefix = prefix;
    }

    /// Trailing scalars stored in this cell without separate grid columns.
    #[inline]
    pub fn zerowidth(&self) -> Option<&[char]> {
        self.extra.as_ref().map(|extra| extra.zerowidth.as_slice())
    }

    /// Append a scalar to this cell's text without assigning it another column.
    #[inline]
    pub fn push_zerowidth(&mut self, character: char) {
        let extra = self.extra.get_or_insert(Default::default());
        if extra.bidi_prefix.len() + extra.zerowidth.len() < MAX_CELL_SCALARS - 1 {
            Arc::make_mut(extra).zerowidth.push(character);
        }
    }

    /// Remove all wide char data from a cell.
    #[inline(never)]
    pub fn clear_wide(&mut self) {
        self.flags.remove(Flags::WIDE_CHAR);
        if let Some(extra) = self.extra.as_mut() {
            let extra = Arc::make_mut(extra);
            extra.zerowidth = Vec::new();
            extra.bidi_prefix = Vec::new();
            extra.text_size = 0;
        }
        self.c = ' ';
    }

    /// Set underline color on the cell.
    pub fn set_underline_color(&mut self, color: Option<Color>) {
        // If we reset color and we don't have zerowidth we should drop extra storage.
        if color.is_none()
            && self.extra.as_ref().is_none_or(|extra| {
                !extra.has_text() && extra.hyperlink.is_none() && extra.shell_context == 0
            })
        {
            self.extra = None;
        } else {
            let extra = self.extra.get_or_insert(Default::default());
            Arc::make_mut(extra).underline_color = color;
        }
    }

    /// Underline color stored in this cell.
    #[inline]
    pub fn underline_color(&self) -> Option<Color> {
        self.extra.as_ref()?.underline_color
    }

    /// Set hyperlink.
    pub fn set_hyperlink(&mut self, hyperlink: Option<Hyperlink>) {
        let should_drop = hyperlink.is_none()
            && self.extra.as_ref().is_none_or(|extra| {
                !extra.has_text() && extra.underline_color.is_none() && extra.shell_context == 0
            });

        if should_drop {
            self.extra = None;
        } else {
            let extra = self.extra.get_or_insert(Default::default());
            Arc::make_mut(extra).hyperlink = hyperlink;
        }
    }

    /// Hyperlink stored in this cell.
    #[inline]
    pub fn hyperlink(&self) -> Option<Hyperlink> {
        self.extra.as_ref()?.hyperlink.clone()
    }
}

impl GridCell for Cell {
    #[inline]
    fn is_empty(&self) -> bool {
        (self.c == ' ' || self.c == '\t')
            && self.bg == Color::Named(NamedColor::Background)
            && self.fg == Color::Named(NamedColor::Foreground)
            && !self.flags.intersects(
                Flags::INVERSE
                    | Flags::ALL_UNDERLINES
                    | Flags::STRIKEOUT
                    | Flags::WRAPLINE
                    | Flags::PROTECTED
                    | Flags::WIDE_CHAR_SPACER
                    | Flags::LEADING_WIDE_CHAR_SPACER,
            )
            && !self.extra.as_ref().is_some_and(|extra| extra.has_text())
    }

    #[inline]
    fn flags(&self) -> &Flags {
        &self.flags
    }

    #[inline]
    fn flags_mut(&mut self) -> &mut Flags {
        &mut self.flags
    }

    #[inline]
    fn reset(&mut self, template: &Self) {
        *self = Cell { bg: template.bg, ..Cell::default() };
    }
}

impl From<Color> for Cell {
    #[inline]
    fn from(color: Color) -> Self {
        Self { bg: color, ..Cell::default() }
    }
}

/// Get the length of occupied cells in a line.
pub trait LineLength {
    /// Calculate the occupied line length.
    fn line_length(&self) -> Column;
}

impl LineLength for grid::Row<Cell> {
    fn line_length(&self) -> Column {
        let mut length = Column(0);

        if self[Column(self.len() - 1)].flags.contains(Flags::WRAPLINE) {
            return Column(self.len());
        }

        for (index, cell) in self[..].iter().rev().enumerate() {
            if cell.c != ' '
                || cell.flags.contains(Flags::PROTECTED)
                || cell.extra.as_ref().is_some_and(|extra| extra.has_text())
            {
                length = Column(self.len() - index);
                break;
            }
        }

        length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::mem;

    use crate::grid::Row;
    use crate::index::Column;

    #[test]
    fn cell_size_is_below_cap() {
        // Expected cell size on 64-bit architectures.
        const EXPECTED_CELL_SIZE: usize = 24;

        // Ensure that cell size isn't growing by accident.
        assert!(mem::size_of::<Cell>() <= EXPECTED_CELL_SIZE);
    }

    #[test]
    fn direct_cell_suffixes_respect_grapheme_budget() {
        let mut cell = Cell::default();
        cell.set_bidi_prefix(vec!['\u{200e}'; 2]);
        for _ in 0..MAX_CELL_SCALARS {
            cell.push_zerowidth('\u{301}');
        }
        assert_eq!(cell.zerowidth().map(<[char]>::len), Some(MAX_CELL_SCALARS - 3));
    }

    #[test]
    fn line_length_works() {
        let mut row = Row::<Cell>::new(10);
        row[Column(5)].c = 'a';

        assert_eq!(row.line_length(), Column(6));
    }

    #[test]
    fn line_length_works_with_wrapline() {
        let mut row = Row::<Cell>::new(10);
        row[Column(9)].flags.insert(super::Flags::WRAPLINE);

        assert_eq!(row.line_length(), Column(10));
    }
}
