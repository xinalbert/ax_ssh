//! Bounded iTerm2 inline raster images. Files without inline=1 have no effect.

use std::io::Cursor;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::InlineImage;
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageFormat, ImageReader, Limits};

use super::*;

const MAX_ENCODED: usize = 1024 * 1024;
const MAX_LIVE_IMAGES: usize = 8;
const MAX_SIDE: u32 = 1024;
const MAX_COLUMNS: u16 = 32;
const MAX_ROWS: u16 = 16;
const MULTIPART_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(super) struct InlineImages {
    multipart: Option<(Instant, Geometry, Vec<u8>)>,
    live: Vec<Weak<InlineImage>>,
    last_decode: Option<Instant>,
}

impl InlineImages {
    pub(super) fn reset(&mut self) {
        self.multipart = None;
    }

    pub(super) fn dispatch(
        &mut self,
        term: &mut Term<TerminalEventListener>,
        fields: &[&[u8]],
        metrics: Option<TerminalGridMetrics>,
    ) {
        let now = Instant::now();
        if self
            .multipart
            .as_ref()
            .is_some_and(|(start, _, _)| now.duration_since(*start) >= MULTIPART_TIMEOUT)
        {
            self.reset();
        }
        match fields.first().copied() {
            Some(b"FileEnd") if fields.len() == 1 => {
                if let Some((_, geometry, encoded)) = self.multipart.take() {
                    self.display(term, geometry, &encoded, metrics);
                }
            }
            Some(field) if field.starts_with(b"FilePart=") => {
                let payload = &field[b"FilePart=".len()..];
                if fields.len() != 1 {
                    self.reset();
                } else if let Some((_, _, encoded)) = self.multipart.as_mut() {
                    if encoded.len() + payload.len() <= MAX_ENCODED {
                        encoded.extend_from_slice(payload);
                    } else {
                        self.reset();
                    }
                }
            }
            Some(first) if first.starts_with(b"File=") || first.starts_with(b"MultipartFile=") => {
                self.reset();
                let all = fields.join(&b';');
                if let Some(payload) = all.strip_prefix(b"MultipartFile=") {
                    if let Some(geometry) = Geometry::parse(payload) {
                        self.multipart = Some((now, geometry, Vec::new()));
                    }
                } else if let Some(payload) = all.strip_prefix(b"File=")
                    && let Some((metadata, encoded)) = split_payload(payload)
                    && let Some(geometry) = Geometry::parse(metadata)
                {
                    self.display(term, geometry, encoded, metrics);
                }
            }
            _ => {}
        }
    }

    fn display(
        &mut self,
        term: &mut Term<TerminalEventListener>,
        geometry: Geometry,
        encoded: &[u8],
        metrics: Option<TerminalGridMetrics>,
    ) {
        self.live.retain(|image| image.strong_count() > 0);
        if self.live.len() >= MAX_LIVE_IMAGES || encoded.len() > MAX_ENCODED {
            return;
        }
        let now = Instant::now();
        if self
            .last_decode
            .is_some_and(|last| now.duration_since(last) < Duration::from_millis(100))
        {
            return;
        }
        self.last_decode = Some(now);
        let Some(decoded) = decode(encoded) else {
            return;
        };
        let (cell_width, cell_height) = metrics.map_or((8, 16), |metrics| {
            (
                metrics.cell_width().clamp(1, 4096),
                metrics.cell_height().clamp(1, 4096),
            )
        });
        let viewport_columns = term.grid().columns() as u16;
        let viewport_rows = term.grid().screen_lines() as u16;
        let max_columns = MAX_COLUMNS.min(viewport_columns);
        let max_rows = MAX_ROWS.min(viewport_rows);
        let mut columns =
            geometry
                .width
                .cells(decoded.width(), cell_width, viewport_columns, max_columns);
        let mut rows =
            geometry
                .height
                .cells(decoded.height(), cell_height, viewport_rows, max_rows);
        if geometry.preserve_aspect_ratio {
            match (&geometry.width, &geometry.height) {
                (Extent::Auto, height) if !matches!(height, Extent::Auto) => {
                    let width = (u32::from(rows) * cell_height * decoded.width())
                        .div_ceil(decoded.height());
                    columns = Extent::Auto.cells(width, cell_width, viewport_columns, max_columns);
                }
                (width, Extent::Auto) if !matches!(width, Extent::Auto) => {
                    let height = (u32::from(columns) * cell_width * decoded.height())
                        .div_ceil(decoded.width());
                    rows = Extent::Auto.cells(height, cell_height, viewport_rows, max_rows);
                }
                _ => {}
            }
        }
        // Use a fixed bounded tile raster, with the terminal cell's aspect ratio.
        let tile_height = 16;
        let tile_width = ((tile_height * cell_width) / cell_height).clamp(4, 32);
        let width = u32::from(columns) * tile_width;
        let height = u32::from(rows) * tile_height;
        let filter = image::imageops::FilterType::Triangle;
        let resized = if geometry.preserve_aspect_ratio {
            let mut canvas = image::RgbaImage::new(width, height);
            let fit = decoded.resize(width, height, filter).into_rgba8();
            image::imageops::replace(
                &mut canvas,
                &fit,
                i64::from((width - fit.width()) / 2),
                i64::from((height - fit.height()) / 2),
            );
            canvas
        } else {
            decoded.resize_exact(width, height, filter).into_rgba8()
        };
        let image = Arc::new(InlineImage {
            width,
            height,
            rgba: resized.into_raw(),
        });
        self.live.push(Arc::downgrade(&image));
        term.input_image(image, rows, columns);
    }
}

fn split_payload(payload: &[u8]) -> Option<(&[u8], &[u8])> {
    let separator = payload.iter().position(|&byte| byte == b':')?;
    Some((&payload[..separator], &payload[separator + 1..]))
}

fn decode(encoded: &[u8]) -> Option<image::DynamicImage> {
    let bytes = STANDARD.decode(encoded).ok()?;
    let format = image::guess_format(&bytes).ok()?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(12 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

struct Geometry {
    width: Extent,
    height: Extent,
    preserve_aspect_ratio: bool,
}

impl Geometry {
    fn parse(metadata: &[u8]) -> Option<Self> {
        let metadata = std::str::from_utf8(metadata).ok()?;
        let mut width = Extent::Auto;
        let mut height = Extent::Auto;
        let mut preserve_aspect_ratio = true;
        let mut inline = false;
        for entry in metadata.split(';') {
            match entry.split_once('=') {
                Some(("inline", value)) => inline = value == "1",
                Some(("width", value)) => width = Extent::parse(value)?,
                Some(("height", value)) => height = Extent::parse(value)?,
                Some(("preserveAspectRatio", value)) => preserve_aspect_ratio = value != "0",
                _ => {}
            }
        }
        inline.then_some(Self {
            width,
            height,
            preserve_aspect_ratio,
        })
    }
}

enum Extent {
    Auto,
    Pixels(u32),
    Cells(u32),
    Percent(u32),
}

impl Extent {
    fn parse(value: &str) -> Option<Self> {
        if value == "auto" {
            Some(Self::Auto)
        } else if let Some(value) = value.strip_suffix("px") {
            Some(Self::Pixels(value.parse().ok()?))
        } else if let Some(value) = value.strip_suffix('%') {
            Some(Self::Percent(value.parse::<u32>().ok()?.min(100)))
        } else {
            Some(Self::Cells(value.parse().ok()?))
        }
    }

    fn cells(&self, pixels: u32, cell_size: u32, viewport: u16, max: u16) -> u16 {
        let count = match *self {
            Self::Auto => pixels.div_ceil(cell_size),
            Self::Pixels(pixels) => pixels.div_ceil(cell_size),
            Self::Cells(count) => count,
            Self::Percent(percent) => (u32::from(viewport) * percent).div_ceil(100),
        };
        count.clamp(1, u32::from(max)) as u16
    }
}
