use std::collections::{HashMap, HashSet};

use eframe::egui::{self, AtomExt as _};
use resvg::{tiny_skia, usvg};

macro_rules! asset {
    ($path:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/os-icons/",
            $path
        ))
    };
}

mod catalog;

const SIZE: u32 = 40;
pub(super) const LOGICAL_SIZE: f32 = 20.0;

pub(super) struct Icons {
    pub(super) follow_theme: bool,
    images: Vec<(&'static str, egui::ColorImage)>,
    textures: HashMap<&'static str, egui::TextureHandle>,
}

impl Icons {
    pub(super) fn new(follow_theme: bool) -> Self {
        Self {
            follow_theme,
            images: Vec::new(),
            textures: HashMap::new(),
        }
    }

    pub(super) fn load(&mut self, ids: impl Iterator<Item = &'static str>) {
        let ids: HashSet<_> = ids.collect();
        for &(id, bytes) in catalog::ICONS {
            if !ids.contains(id) {
                continue;
            }
            let Some(mut image) = decode(bytes) else {
                tracing::warn!(icon = id, "could not render embedded system icon");
                continue;
            };
            if self.follow_theme {
                for pixel in &mut image.pixels {
                    *pixel = egui::Color32::from_white_alpha(pixel.a());
                }
            }
            self.images.push((id, image));
        }
    }

    pub(super) fn upload(&mut self, context: &egui::Context) {
        self.textures
            .extend(self.images.drain(..).map(|(id, image)| {
                let texture = context.load_texture(
                    format!("sidebar-system-icon-{id}"),
                    image,
                    egui::TextureOptions::LINEAR,
                );
                (id, texture)
            }));
    }

    pub(super) fn atom(&self, id: Option<&str>, fallback: &'static str) -> egui::Atom<'static> {
        let size = egui::Vec2::splat(LOGICAL_SIZE);
        match id.and_then(|id| self.textures.get(id)) {
            Some(texture) => {
                egui::Image::from_texture(egui::load::SizedTexture::new(texture.id(), size))
                    .fit_to_exact_size(size)
                    .into()
            }
            None => egui::RichText::new(fallback).size(17.0).atom_size(size),
        }
    }
}

fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let dimensions = [SIZE as usize; 2];
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let icon = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .ok()?
            .thumbnail(SIZE, SIZE)
            .into_rgba8();
        let mut canvas = image::RgbaImage::new(SIZE, SIZE);
        image::imageops::replace(
            &mut canvas,
            &icon,
            i64::from((SIZE - icon.width()) / 2),
            i64::from((SIZE - icon.height()) / 2),
        );
        return Some(egui::ColorImage::from_rgba_unmultiplied(
            dimensions,
            canvas.as_raw(),
        ));
    }

    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let size = SIZE as f32;
    let scale = size / width.max(height);
    let transform = tiny_skia::Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        (size - width * scale) * 0.5,
        (size - height * scale) * 0.5,
    );
    let mut pixmap = tiny_skia::Pixmap::new(SIZE, SIZE)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(egui::ColorImage::from_rgba_premultiplied(
        dimensions,
        pixmap.data(),
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_system_icons_decode_to_nonempty_images() {
        for &(id, bytes) in super::catalog::ICONS {
            let image = super::decode(bytes).unwrap_or_else(|| panic!("could not decode {id}"));
            assert!(
                image.pixels.iter().any(|pixel| pixel.a() > 0),
                "{id} has no visible pixels",
            );
        }
    }
}
