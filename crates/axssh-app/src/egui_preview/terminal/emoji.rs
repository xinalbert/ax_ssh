use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, ColorImage, Id, Painter, Rect, TextureHandle, TextureOptions, ViewportId, pos2,
    vec2,
};
use harfrust::{Buffer, ShapeOptions, ShaperFont};
use icu_properties::{CodePointSetData, props::Emoji};
use image::{DynamicImage, ImageDecoder, codecs::png::PngDecoder};
use skrifa::{
    FontRef, GlyphId,
    bitmap::{BitmapData, BitmapFormat, BitmapStrikes},
    instance::Size,
};
use tokio::{runtime::Handle, sync::oneshot};
use unicode_segmentation::UnicodeSegmentation;

use super::super::super::terminal_render::{DIM_TEXT_BRIGHTNESS_FACTOR, RenderedTerminalRun};

const FONT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/egui/NotoColorEmoji.ttf"
));
const MAX_CLUSTER_BYTES: usize = 128;
const MAX_BITMAP_SIZE: u32 = 160;
const MAX_TEXTURES: usize = 384;
const MAX_PENDING: usize = 12;
const RECENT_USE: Duration = Duration::from_millis(500);
const PENDING_REFRESH: Duration = Duration::from_millis(32);

#[derive(Clone)]
pub(in crate::egui_preview) struct Cache {
    runtime: Handle,
    glyphs: Arc<Mutex<GlyphCache>>,
}

#[derive(Default)]
struct GlyphCache {
    ready: HashMap<String, CachedGlyph>,
    pending: HashMap<String, PendingGlyph>,
}

struct CachedGlyph {
    texture: Option<TextureHandle>,
    last_used: Instant,
}

struct PendingGlyph {
    bitmap: oneshot::Receiver<Option<ColorImage>>,
    viewport: ViewportId,
}

impl Cache {
    pub(in crate::egui_preview) fn install(ctx: &egui::Context, runtime: Handle) {
        ctx.data_mut(|data| {
            data.insert_temp(
                Id::unique("terminal-color-emoji"),
                Self {
                    runtime,
                    glyphs: Arc::default(),
                },
            );
        });
    }

    pub(super) fn get(ctx: &egui::Context) -> Option<Self> {
        let cache: Self = ctx.data(|data| data.get_temp(Id::unique("terminal-color-emoji")))?;
        cache.glyphs.lock().ok()?.collect(ctx);
        Some(cache)
    }

    pub(super) fn paint(
        &self,
        painter: &Painter,
        cell: Rect,
        font_size: f32,
        run: &RenderedTerminalRun,
    ) -> bool {
        if !matches!(run.cells, 1 | 2) || !painter.clip_rect().intersects(cell) {
            return false;
        }
        let Some(texture) = self.texture(painter.ctx(), &run.text) else {
            return false;
        };
        let [width, height] = texture.resolution();
        let footprint = bitmap_rect(cell, font_size, width as f32, height as f32);
        let tint = if run.dim {
            Color32::WHITE.gamma_multiply(DIM_TEXT_BRIGHTNESS_FACTOR as f32)
        } else {
            Color32::WHITE
        };
        painter.with_clip_rect(cell).image(
            texture.id(),
            footprint,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            tint,
        );
        true
    }

    fn texture(&self, ctx: &egui::Context, text: &str) -> Option<TextureHandle> {
        let mut cache = self.glyphs.lock().ok()?;
        let now = Instant::now();
        if let Some(glyph) = cache.ready.get_mut(text) {
            glyph.last_used = now;
            return glyph.texture.clone();
        }
        let viewport = ctx.viewport_id();
        if let Some(pending) = cache.pending.get(text) {
            // A detached pane can request the same glyph before the first pane's worker finishes.
            if pending.viewport != viewport {
                ctx.request_repaint_after(PENDING_REFRESH);
            }
            return None;
        }
        if !is_color_candidate(text) {
            return None;
        }
        if cache.pending.len() == MAX_PENDING {
            ctx.request_repaint_after(PENDING_REFRESH);
            return None;
        }
        if cache.ready.len() + cache.pending.len() == MAX_TEXTURES {
            // Keep recently painted glyphs stable even when a viewport exceeds the cache.
            let (oldest, glyph) = cache
                .ready
                .iter()
                .min_by_key(|(_, glyph)| glyph.last_used)?;
            if now.duration_since(glyph.last_used) < RECENT_USE {
                return None;
            }
            let oldest = oldest.clone();
            cache.ready.remove(&oldest);
        }
        let (send, bitmap) = oneshot::channel();
        let cluster = text.to_owned();
        let ctx = ctx.clone();
        cache
            .pending
            .insert(text.to_owned(), PendingGlyph { bitmap, viewport });
        self.runtime.spawn_blocking(move || {
            if !send.is_closed() && send.send(rasterize(&cluster)).is_ok() {
                ctx.request_repaint_of(viewport);
            }
        });
        None
    }
}

impl GlyphCache {
    fn collect(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.pending.retain(|text, pending| {
            let bitmap = match pending.bitmap.try_recv() {
                Ok(bitmap) => bitmap,
                Err(oneshot::error::TryRecvError::Empty) => return true,
                Err(oneshot::error::TryRecvError::Closed) => None,
            };
            let texture = bitmap.map(|bitmap| {
                ctx.load_texture("terminal color emoji", bitmap, TextureOptions::LINEAR)
            });
            self.ready.insert(
                text.clone(),
                CachedGlyph {
                    texture,
                    last_used: now,
                },
            );
            false
        });
    }
}

fn is_color_candidate(text: &str) -> bool {
    text.len() <= MAX_CLUSTER_BYTES
        && !text.contains('\u{fe0e}')
        && text
            .chars()
            .next()
            .is_some_and(|first| CodePointSetData::new::<Emoji>().contains(first))
        && text.graphemes(true).count() == 1
}

fn rasterize(cluster: &str) -> Option<ColorImage> {
    static EMOJI_FONT: OnceLock<Option<(FontRef<'static>, harfrust::Font)>> = OnceLock::new();
    let (font, data) = EMOJI_FONT
        .get_or_init(|| {
            let font = FontRef::new(FONT).ok()?;
            let data = harfrust::Font::new(FONT, 0)?;
            Some((font, data))
        })
        .as_ref()?;
    let mut buffer = Buffer::new();
    buffer.push_str(cluster);
    buffer.guess_segment_properties();
    harfrust::shape(&ShaperFont::new(data), &mut buffer, ShapeOptions::new()).ok()?;
    // An unsupported sequence may shape as several valid glyphs. Leave the original run intact.
    let [glyph] = buffer.glyph_infos() else {
        return None;
    };
    if glyph.glyph_id == 0 {
        return None;
    }
    let strikes = BitmapStrikes::with_format(font, BitmapFormat::Cbdt)?;
    let bitmap = strikes.glyph_for_size(Size::unscaled(), GlyphId::new(glyph.glyph_id))?;
    let BitmapData::Png(bytes) = bitmap.data else {
        return None;
    };
    let decoder = PngDecoder::new(Cursor::new(bytes)).ok()?;
    let (width, height) = decoder.dimensions();
    if !(1..=MAX_BITMAP_SIZE).contains(&width) || !(1..=MAX_BITMAP_SIZE).contains(&height) {
        return None;
    }
    let rgba = DynamicImage::from_decoder(decoder).ok()?.into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        rgba.as_raw(),
    ))
}

fn bitmap_rect(cell: Rect, font_size: f32, width: f32, height: f32) -> Rect {
    let available = cell.shrink2(vec2(0.5, 0.0));
    let max_height = font_size.min(available.height());
    let scale = (available.width() / width).min(max_height / height);
    Rect::from_center_size(cell.center(), scale * vec2(width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_color_bitmaps_shape_complete_emoji() {
        for cluster in ["🙂", "👍🏽", "♥️", "🏳️‍🌈", "👩‍💻", "🇨🇳", "1️⃣"]
        {
            assert!(is_color_candidate(cluster), "{cluster:?}");
            let image = rasterize(cluster).unwrap_or_else(|| panic!("missing {cluster:?}"));
            assert!(
                image
                    .pixels()
                    .iter()
                    .any(|pixel| pixel.a() > 128 && pixel.r() != pixel.b()),
                "{cluster:?} has no colored pixels"
            );
        }
    }

    #[test]
    fn color_candidates_exclude_text_presentation_and_neighbors() {
        for text in ["／", "A️", "🙂︎", "♥︎", "A🙂", "🙂中", "🙂🙂", "🙂  "] {
            assert!(!is_color_candidate(text), "{text:?}");
        }
        assert!(is_color_candidate("🙂‍🚀"));
        assert!(rasterize("🙂‍🚀").is_none());
    }

    #[test]
    fn bitmap_stays_centered_within_its_assigned_cells() {
        for cells in [1.0, 2.0] {
            let cell = Rect::from_min_size(pos2(33.0, 52.0), vec2(9.0 * cells, 24.0));
            let ink = bitmap_rect(cell, 15.0, 136.0, 128.0);
            assert!(cell.contains_rect(ink));
            assert!(ink.height() <= 15.0);
            assert_eq!(ink.center(), cell.center());
        }
    }

    #[test]
    fn terminal_uses_color_only_for_visible_emoji_and_keeps_text_cells() {
        use axssh_config::config::AppearanceSettings;
        use axssh_terminal::terminal::TerminalModel;

        use super::super::{Frame, Grid, Session, TerminalRenderer, TerminalView, render_settings};
        use crate::egui_preview::TERMINAL_FONT;

        let text = "A🙂中♥︎B♥️🇨🇳👩‍💻";
        let mut terminal = TerminalModel::new(32, 3, 10);
        terminal.process(format!("{text}\x1b[8m🙂\x1b[0mZ").as_bytes());
        let snapshot = terminal.snapshot();
        assert_eq!(terminal.selection_text(0, 0, 0, 31), format!("{text}🙂Z"));
        let (session, _, _) = Session::fixture(Frame {
            revision: 1,
            attempt: 1,
            terminal: snapshot.clone(),
            links: Default::default(),
            end: None,
            notice: None,
            recovery: None,
            paste_failure: None,
            forwarding: Default::default(),
            title: None,
        });
        let mut view = TerminalView::new(1, None, "Terminal".into(), session, None);
        let settings = AppearanceSettings::default();
        let renderer = TerminalRenderer::new(render_settings(
            &settings,
            &settings.theme.dark_palette(),
            egui::Theme::Dark,
        ));
        let ctx = egui::Context::default();
        crate::egui_preview::configure_fonts(&ctx);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        Cache::install(&ctx, runtime.handle().clone());
        let grid = Grid {
            origin: pos2(0.0, 0.0),
            bounds: Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 60.0)),
            width: 10.0,
            height: 20.0,
        };
        let mut paint = |color| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(grid.bounds),
                    ..Default::default()
                },
                |ui| {
                    let font =
                        egui::FontId::new(16.0, egui::FontFamily::Name(TERMINAL_FONT.into()));
                    view.paint_rows(ui.painter(), color, &snapshot, &renderer, grid, &font);
                },
            );
            output.textures_delta.clear();
            output.shapes
        };
        paint(true);
        // Shutting down Tokio can cancel glyph jobs that are still queued.
        let deadline = Instant::now() + Duration::from_secs(2);
        let cache = loop {
            let cache = Cache::get(&ctx).unwrap();
            if cache.glyphs.lock().unwrap().pending.is_empty() {
                break cache;
            }
            assert!(Instant::now() < deadline, "emoji workers did not finish");
            std::thread::sleep(Duration::from_millis(1));
        };
        runtime.shutdown_timeout(Duration::from_secs(2));
        let textures = ["🙂", "♥️", "🇨🇳", "👩‍💻"].map(|cluster| {
            cache
                .texture(&ctx, cluster)
                .unwrap_or_else(|| panic!("missing texture for {cluster}"))
                .id()
        });
        for color in [true, false] {
            let shapes = paint(color);
            let colored: Vec<_> = shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh) if textures.contains(&mesh.texture_id) => {
                        Some(shape.clip_rect)
                    }
                    _ => None,
                })
                .collect();
            if color {
                assert_eq!(
                    colored,
                    [
                        grid.cell(0, 1, 2),
                        grid.cell(0, 7, 2),
                        grid.cell(0, 9, 2),
                        grid.cell(0, 11, 2),
                    ]
                );
            } else {
                assert!(colored.is_empty());
            }
            for expected in ["A", "中", "♥︎", "B", "Z"] {
                assert!(
                    shapes.iter().any(|shape| matches!(
                    &shape.shape, egui::Shape::Text(text) if text.galley.text().trim_end() == expected
                    )),
                    "missing text run {expected:?}"
                );
            }
        }
    }
}
