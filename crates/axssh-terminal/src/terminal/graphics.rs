//! Bounded terminal graphics. Grid cells keep placement references, never pixel ownership.

mod diacritics;
mod kitty;
mod sixel;

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::{
    Cell, GraphicsPlacementLifetime, GraphicsTile, ImageTile, InlineImage,
};
use alacritty_terminal::vte::GraphicsString;
use alacritty_terminal::vte::ansi::{Color, Handler};
use axssh_core::terminal_dimensions::{MAX_TERMINAL_COLUMNS, MAX_TERMINAL_ROWS};

use super::{Term, TerminalEventListener, TerminalGridMetrics, TerminalQueryPalette};

const MAX_STRING_BYTES: usize = 2 * 1024 * 1024;
const MAX_SIDE: u32 = 1024;
const MAX_IMAGES: usize = 24;
const MAX_PLACEMENTS: usize = 64;
const MAX_SCREEN_BYTES: usize = 16 * 1024 * 1024;

type Terminal = Term<TerminalEventListener>;

#[derive(Default)]
pub(super) struct TerminalGraphics {
    pub(super) kitty_disabled: bool,
    incoming: Option<(GraphicsString, Vec<u8>)>,
    screens: [GraphicsScreen; 2],
    kitty_transfer: Option<kitty::Transfer>,
    next_placement: u64,
    damaged: bool,
    sixel_fixed_origin: bool,
}

#[derive(Default)]
pub(super) struct GraphicsScreen {
    images: BTreeMap<u32, Arc<InlineImage>>,
    placements: BTreeMap<u64, Placement>,
    virtual_placements: BTreeMap<(u32, u32), Placement>,
}

struct Placement {
    image_id: u32,
    protocol_id: u32,
    image: Arc<InlineImage>,
    columns: u16,
    rows: u16,
    cells: Option<Weak<GraphicsPlacementLifetime>>,
}

impl Drop for Placement {
    fn drop(&mut self) {
        if let Some(cells) = self.cells.as_ref().and_then(Weak::upgrade) {
            cells.invalidate();
        }
    }
}

impl Placement {
    fn tile(&self, row: u16, column: u16) -> Option<ImageTile> {
        (row < self.rows && column < self.columns).then(|| ImageTile {
            image: Arc::clone(&self.image),
            row,
            column,
            rows: self.rows,
            columns: self.columns,
        })
    }
}

impl TerminalGraphics {
    pub(super) fn start(&mut self, kind: GraphicsString) {
        if self.kitty_disabled && matches!(kind, GraphicsString::Kitty | GraphicsString::Tmux) {
            self.incoming = None;
            return;
        }
        self.incoming = Some((kind, Vec::new()));
    }

    pub(super) fn put(&mut self, byte: u8) {
        if let Some((_, bytes)) = &mut self.incoming {
            if bytes.len() == MAX_STRING_BYTES {
                self.incoming = None;
                self.kitty_transfer = None;
            } else {
                bytes.push(byte);
            }
        }
    }

    pub(super) fn finish(
        &mut self,
        complete: bool,
        term: &mut Terminal,
        metrics: Option<TerminalGridMetrics>,
        events: &TerminalEventListener,
        palette: TerminalQueryPalette,
    ) {
        let Some((kind, bytes)) = self.incoming.take() else {
            return;
        };
        if !complete {
            self.kitty_transfer = None;
            return;
        }
        match kind {
            GraphicsString::Kitty => self.kitty(&bytes, term, metrics, events),
            GraphicsString::Tmux => {
                let Some(bytes) = bytes.strip_prefix(b"mux;") else {
                    return;
                };
                if let Some(packets) = kitty::passthrough_packets(bytes) {
                    for packet in packets {
                        self.kitty(packet, term, metrics, events);
                    }
                }
            }
            GraphicsString::Sixel { transparent } => {
                let background = if transparent {
                    [0; 4]
                } else {
                    let index = alacritty_terminal::vte::ansi::NamedColor::Background as usize;
                    let color = term.colors()[index]
                        .unwrap_or_else(|| super::protocol::default_query_color(index, palette));
                    [color.r, color.g, color.b, 255]
                };
                if let Some(image) = sixel::decode(&bytes, background) {
                    let Some(placement) = placement(0, 0, Arc::new(image), 0, 0, metrics) else {
                        return;
                    };
                    let screen = screen_index(term);
                    if self.make_room_for_anonymous(screen, &placement) {
                        self.place_sixel(term, placement);
                    }
                }
            }
        }
    }

    pub(super) fn reset(&mut self) {
        self.incoming = None;
        self.kitty_transfer = None;
        self.screens = Default::default();
        self.sixel_fixed_origin = false;
        self.damaged = true;
    }

    pub(super) fn take_damage(&mut self) -> bool {
        std::mem::take(&mut self.damaged)
    }

    pub(super) fn set_sixel_fixed_origin(&mut self, enabled: bool) {
        self.sixel_fixed_origin = enabled;
    }

    pub(super) fn sixel_fixed_origin(&self) -> bool {
        self.sixel_fixed_origin
    }

    pub(super) fn clear_alternate_screen(&mut self) {
        self.screens[1] = GraphicsScreen::default();
        self.kitty_transfer = None;
        self.damaged = true;
    }

    pub(super) fn screen(&self, term: &Terminal) -> &GraphicsScreen {
        &self.screens[screen_index(term)]
    }

    fn make_room_for_anonymous(&mut self, screen: usize, placement: &Placement) -> bool {
        let screen = &mut self.screens[screen];
        screen.prune_placements();
        // A grid can retain recycled scrollback rows until it needs the storage.
        // Prefer aging out anonymous placements before refusing any new frame.
        while !screen.can_place(placement) {
            let oldest = screen
                .placements
                .iter()
                .find(|(_, placement)| placement.image_id == 0)
                .map(|(id, _)| *id);
            let Some(oldest) = oldest else {
                return false;
            };
            screen.placements.remove(&oldest);
            self.damaged = true;
        }
        true
    }

    fn place_at_cursor(&mut self, term: &mut Terminal, placement: Placement) {
        let origin = term.grid().cursor.point;
        let rows = placement.rows;
        let columns = placement.columns;
        let (id, lifetime) = self.store(term, placement);
        for row in 0..rows {
            let line = origin.line + i32::from(row);
            if line.0 >= term.screen_lines() as i32 {
                break;
            }
            place_row(term, id, line, origin.column, row, columns, &lifetime);
        }
    }

    fn place_sixel(&mut self, term: &mut Terminal, placement: Placement) {
        let rows = placement.rows;
        let columns = placement.columns;
        let (id, lifetime) = self.store(term, placement);
        let origin = term.grid().cursor.point;
        for row in 0..rows {
            let (line, column) = if self.sixel_fixed_origin {
                (Line(i32::from(row)), Column(0))
            } else {
                if row != 0 {
                    term.linefeed();
                }
                (term.grid().cursor.point.line, origin.column)
            };
            if line.0 >= term.screen_lines() as i32 {
                break;
            }
            place_row(term, id, line, column, row, columns, &lifetime);
        }
    }

    fn store(
        &mut self,
        term: &Terminal,
        mut placement: Placement,
    ) -> (u64, Arc<GraphicsPlacementLifetime>) {
        self.next_placement = self.next_placement.wrapping_add(1).max(1);
        let lifetime = Arc::new(GraphicsPlacementLifetime::default());
        placement.cells = Some(Arc::downgrade(&lifetime));
        self.screens[screen_index(term)]
            .placements
            .insert(self.next_placement, placement);
        self.damaged = true;
        (self.next_placement, lifetime)
    }
}

fn place_row(
    term: &mut Terminal,
    id: u64,
    line: Line,
    start: Column,
    row: u16,
    columns: u16,
    lifetime: &Arc<GraphicsPlacementLifetime>,
) {
    let width = term.grid()[line].line_size.columns(term.columns());
    for column in 0..columns.min(width.saturating_sub(start.0) as u16) {
        let tile = GraphicsTile::new(id, row, column, Arc::clone(lifetime));
        term.grid_mut()[line][start + usize::from(column)].set_graphics_tile(tile);
    }
}

fn screen_index(term: &Terminal) -> usize {
    usize::from(term.mode().contains(TermMode::ALT_SCREEN))
}

impl GraphicsScreen {
    fn prune_placements(&mut self) {
        self.placements.retain(|_, placement| {
            placement
                .cells
                .as_ref()
                .is_some_and(|cells| cells.strong_count() > 0)
        });
    }

    fn can_place(&self, placement: &Placement) -> bool {
        self.placements.len() + self.virtual_placements.len() < MAX_PLACEMENTS
            && self.bytes() + placement.image.rgba.len() <= MAX_SCREEN_BYTES
    }

    fn bytes(&self) -> usize {
        self.images
            .values()
            .map(|image| image.rgba.len())
            .sum::<usize>()
            + self
                .placements
                .values()
                .chain(self.virtual_placements.values())
                .map(|placement| placement.image.rgba.len())
                .sum::<usize>()
    }

    fn remove_placements(&mut self, image_id: u32, placement_id: u32) {
        let keep = |placement: &Placement| {
            (image_id != 0 && placement.image_id != image_id)
                || (placement_id != 0 && placement.protocol_id != placement_id)
        };
        self.placements.retain(|_, placement| keep(placement));
        if image_id != 0 {
            self.virtual_placements
                .retain(|_, placement| keep(placement));
        }
    }

    pub(super) fn has_tile(&self, cell: &Cell) -> bool {
        cell.graphics_tile()
            .is_some_and(|tile| self.placements.contains_key(&tile.placement))
            || (!self.virtual_placements.is_empty() && is_placeholder(cell))
    }

    pub(super) fn row_tiles(&self, cells: &[Cell]) -> Vec<Option<ImageTile>> {
        if self.placements.is_empty() && self.virtual_placements.is_empty() {
            return Vec::new();
        }
        let mut previous = None;
        cells
            .iter()
            .map(|cell| {
                if is_placeholder(cell) {
                    previous = kitty::virtual_tile(cell, previous);
                    let tile = previous?;
                    let placement = if tile.placement == 0 {
                        self.virtual_placements
                            .range((tile.image, 0)..=(tile.image, u32::MAX))
                            .next_back()
                            .map(|(_, placement)| placement)
                    } else {
                        self.virtual_placements.get(&(tile.image, tile.placement))
                    };
                    return placement?.tile(tile.row, tile.column);
                }
                previous = None;
                let tile = cell.graphics_tile()?;
                self.placements
                    .get(&tile.placement)?
                    .tile(tile.row, tile.column)
            })
            .collect()
    }
}

pub(super) fn is_placeholder(cell: &Cell) -> bool {
    cell.c == kitty::PLACEHOLDER && matches!(cell.fg, Color::Spec(_) | Color::Indexed(_))
}

fn placement(
    image_id: u32,
    protocol_id: u32,
    image: Arc<InlineImage>,
    columns: u16,
    rows: u16,
    metrics: Option<TerminalGridMetrics>,
) -> Option<Placement> {
    let (cell_width, cell_height) = metrics.map_or((8, 16), |metrics| {
        (
            metrics.cell_width().clamp(1, MAX_SIDE),
            metrics.cell_height().clamp(1, MAX_SIDE),
        )
    });
    let (columns_explicit, rows_explicit) = (columns != 0, rows != 0);
    let (columns, width) = image_extent(image.width, columns, cell_width, MAX_TERMINAL_COLUMNS)?;
    let (rows, height) = image_extent(image.height, rows, cell_height, MAX_TERMINAL_ROWS)?;
    let image = if (width, height) == (image.width, image.height) {
        image
    } else {
        let source = image::RgbaImage::from_raw(image.width, image.height, image.rgba.clone())?;
        let scaled_width = if columns_explicit { width } else { image.width };
        let scaled_height = if rows_explicit { height } else { image.height };
        let source = if (scaled_width, scaled_height) == (image.width, image.height) {
            source
        } else {
            image::imageops::resize(
                &source,
                scaled_width,
                scaled_height,
                image::imageops::FilterType::Triangle,
            )
        };
        let source = image::imageops::crop_imm(
            &source,
            0,
            0,
            scaled_width.min(width),
            scaled_height.min(height),
        )
        .to_image();
        let mut raster = image::RgbaImage::new(width, height);
        image::imageops::replace(&mut raster, &source, 0, 0);
        Arc::new(InlineImage {
            width,
            height,
            rgba: raster.into_raw(),
        })
    };
    Some(Placement {
        image_id,
        protocol_id,
        image,
        columns,
        rows,
        cells: None,
    })
}

fn image_extent(pixels: u32, cells: u16, cell_pixels: u32, max: u16) -> Option<(u16, u32)> {
    let (cells, tile) = if cells == 0 {
        ((pixels.div_ceil(cell_pixels) as u16).min(max), cell_pixels)
    } else {
        (cells, pixels.div_ceil(u32::from(cells)))
    };
    (cells <= max).then_some((cells, u32::from(cells) * tile))
}
