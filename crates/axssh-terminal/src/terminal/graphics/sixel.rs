//! Decode bounded DEC Sixel raster data.

use super::{InlineImage, MAX_SIDE};

const MAX_PAINT_PIXELS: usize = 4 * MAX_SIDE as usize * MAX_SIDE as usize;
const SIDE: usize = MAX_SIDE as usize;

pub(super) fn decode(bytes: &[u8], background: [u8; 4]) -> Option<InlineImage> {
    let mut bytes = bytes;
    let mut raster = Raster::new(background);
    while let Some((&command, remaining)) = bytes.split_first() {
        bytes = remaining;
        match command {
            b'"' => {
                let [_pan, _pad, width, height] = parameters(&mut bytes)?;
                if width == 0 || height == 0 || width > SIDE || height > SIDE {
                    return None;
                }
                raster.extent.0 = raster.extent.0.max(width);
                raster.extent.1 = raster.extent.1.max(height);
            }
            b'#' => {
                raster.color = number(&mut bytes)?;
                if raster.color >= raster.palette.len() {
                    return None;
                }
                if bytes.first() == Some(&b';') {
                    bytes = &bytes[1..];
                    let [model, a, b, c] = parameters(&mut bytes)?;
                    raster.palette[raster.color] = color(model, a, b, c)?;
                }
            }
            b'!' => {
                let copies = number(&mut bytes)?;
                let (&pattern, rest) = bytes.split_first()?;
                bytes = rest;
                raster.paint(pattern, copies)?;
            }
            b'$' => raster.x = 0,
            b'-' => {
                raster.x = 0;
                raster.y = raster.y.checked_add(6)?.min(SIDE);
            }
            b'?'..=b'~' => raster.paint(command, 1)?,
            b'\r' | b'\n' | b'\t' => (),
            _ => return None,
        }
    }
    raster.finish()
}

struct Raster {
    scanlines: Vec<Vec<[u8; 4]>>,
    background: [u8; 4],
    palette: [[u8; 4]; 256],
    color: usize,
    x: usize,
    y: usize,
    extent: (usize, usize),
    work: usize,
}

impl Raster {
    fn new(background: [u8; 4]) -> Self {
        let mut palette = [[0, 0, 0, 255]; 256];
        palette[1] = [255, 255, 255, 255];
        Self {
            scanlines: Vec::new(),
            background,
            palette,
            color: 1,
            x: 0,
            y: 0,
            extent: (0, 0),
            work: 0,
        }
    }

    fn paint(&mut self, pattern: u8, copies: usize) -> Option<()> {
        let bits = pattern.checked_sub(b'?').filter(|&bits| bits < 64)?;
        let end = self.x.checked_add(copies).filter(|&end| end <= SIDE)?;
        if copies == 0 || self.y >= SIDE {
            return None;
        }
        let painted = copies * bits.count_ones() as usize;
        self.work = self
            .work
            .checked_add(painted)
            .filter(|&total| total <= MAX_PAINT_PIXELS)?;
        self.extent.0 = self.extent.0.max(end);
        for dy in 0..6 {
            if bits & (1 << dy) == 0 {
                continue;
            }
            let row = self.y + dy;
            if row >= SIDE {
                return None;
            }
            if row >= self.scanlines.len() {
                self.scanlines.resize_with(row + 1, Vec::new);
            }
            let scanline = &mut self.scanlines[row];
            if end > scanline.len() {
                scanline.resize(end, self.background);
            }
            scanline[self.x..end].fill(self.palette[self.color]);
            self.extent.1 = self.extent.1.max(row + 1);
        }
        self.x = end;
        Some(())
    }

    fn finish(mut self) -> Option<InlineImage> {
        let (width, height) = self.extent;
        if width == 0 || height == 0 {
            return None;
        }
        self.scanlines.resize_with(height, Vec::new);
        let mut rgba = Vec::with_capacity(width * height * 4);
        for mut row in self.scanlines {
            row.resize(width, self.background);
            rgba.extend(row.into_iter().flatten());
        }
        Some(InlineImage {
            width: width as u32,
            height: height as u32,
            rgba,
        })
    }
}

fn number(bytes: &mut &[u8]) -> Option<usize> {
    let digits = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if digits == 0 || digits > 5 {
        return None;
    }
    let number = bytes[..digits]
        .iter()
        .fold(0, |number, digit| number * 10 + usize::from(digit - b'0'));
    *bytes = &bytes[digits..];
    Some(number)
}

fn parameters<const N: usize>(bytes: &mut &[u8]) -> Option<[usize; N]> {
    let mut values = [0; N];
    for (index, value) in values.iter_mut().enumerate() {
        if index > 0 {
            *bytes = bytes.strip_prefix(b";")?;
        }
        *value = number(bytes)?;
    }
    Some(values)
}

fn color(model: usize, a: usize, b: usize, c: usize) -> Option<[u8; 4]> {
    let byte = |percent| ((percent * 255 + 50) / 100) as u8;
    match model {
        2 if a <= 100 && b <= 100 && c <= 100 => Some([byte(a), byte(b), byte(c), 255]),
        // DEC HLS uses blue at 0°, red at 120° and green at 240°.
        1 if a <= 360 && b <= 100 && c <= 100 => {
            let hue = ((a + 240) % 360) as f64 / 60.0;
            let lightness = b as f64 / 100.0;
            let saturation = c as f64 / 100.0;
            let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
            let middle = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
            let (r, g, b) = match hue as u8 {
                0 => (chroma, middle, 0.0),
                1 => (middle, chroma, 0.0),
                2 => (0.0, chroma, middle),
                3 => (0.0, middle, chroma),
                4 => (middle, 0.0, chroma),
                _ => (chroma, 0.0, middle),
            };
            let offset = lightness - chroma / 2.0;
            let component = |value: f64| ((value + offset) * 255.0).round() as u8;
            Some([component(r), component(g), component(b), 255])
        }
        _ => None,
    }
}
