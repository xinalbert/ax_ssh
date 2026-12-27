use std::collections::{HashMap, HashSet};

use eframe::egui::{self, emath::GuiRounding};
use resvg::{tiny_skia, usvg};

use super::super::terminal_fonts::ui_font;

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
const LOGICAL_SIZE: f32 = 20.0;

pub(super) struct Icons {
    follow_theme: bool,
    images: Vec<(&'static str, egui::ColorImage)>,
    textures: HashMap<&'static str, SystemIcon>,
}

#[derive(Clone)]
pub(in crate::egui_preview) struct SystemIcon {
    texture: egui::TextureHandle,
    tint: bool,
}

impl SystemIcon {
    pub(in crate::egui_preview) fn paint(
        &self,
        painter: &egui::Painter,
        slot: egui::Rect,
        color: egui::Color32,
    ) {
        painter.image(
            self.texture.id(),
            slot.round_to_pixels(painter.pixels_per_point()),
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            if self.tint {
                color
            } else {
                egui::Color32::WHITE
            },
        );
    }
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
        let folder = (
            "folder",
            asset!("ui/folder/material-symbols-folder.svg").as_slice(),
        );
        for (id, bytes) in catalog::ICONS.iter().copied().chain([folder]) {
            if id != "folder" && !ids.contains(id) {
                continue;
            }
            let Some(mut image) = decode(bytes) else {
                tracing::warn!(icon = id, "could not render embedded system icon");
                continue;
            };
            if self.follow_theme || id == "folder" {
                for pixel in image.pixels_mut() {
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
                let tint = self.follow_theme || id == "folder";
                (id, SystemIcon { texture, tint })
            }));
    }

    pub(super) fn get(&self, id: Option<&str>) -> Option<&SystemIcon> {
        self.textures.get(id?)
    }

    pub(super) fn paint(
        &self,
        painter: &egui::Painter,
        center: egui::Pos2,
        id: Option<&str>,
        local: bool,
        color: egui::Color32,
    ) {
        let slot = egui::Rect::from_center_size(center, egui::Vec2::splat(LOGICAL_SIZE));
        if self.paint_image(painter, slot, id, color) {
            return;
        }
        if local {
            let rect = slot.shrink(1.0).translate(egui::vec2(0.0, 1.0));
            painter.rect_stroke(
                rect,
                4,
                egui::Stroke::new(1.0, color),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                ">_",
                ui_font(10.0, true),
                color,
            );
        } else {
            let rect =
                egui::Rect::from_center_size(center + egui::vec2(0.0, 1.0), egui::vec2(12.0, 18.0));
            painter.rect_stroke(
                rect,
                4,
                egui::Stroke::new(1.0, color),
                egui::StrokeKind::Inside,
            );
            for offset in [-5.0, 0.0, 5.0] {
                painter.hline(
                    center.x - 2.0..=center.x + 2.0,
                    rect.center().y + offset,
                    egui::Stroke::new(1.0, color),
                );
            }
        }
    }

    pub(super) fn paint_image(
        &self,
        painter: &egui::Painter,
        slot: egui::Rect,
        id: Option<&str>,
        color: egui::Color32,
    ) -> bool {
        let Some(icon) = self.get(id) else {
            return false;
        };
        icon.paint(painter, slot, color);
        true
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
    fn icon_quad_stays_on_physical_pixel_edges_when_scale_changes() {
        use super::*;
        let ctx = egui::Context::default();
        let icon = SystemIcon {
            texture: ctx.load_texture(
                "test-icon",
                egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
                egui::TextureOptions::LINEAR,
            ),
            tint: false,
        };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let mut input = egui::RawInput::default();
            input
                .viewports
                .get_mut(&input.viewport_id)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let mut output = ctx.run_ui(input, |ui| {
                let slot =
                    egui::Rect::from_min_size(egui::pos2(10.3, 5.8), egui::Vec2::splat(16.0));
                icon.paint(ui.painter(), slot, egui::Color32::WHITE);
            });
            output.textures_delta.clear();
            let mesh = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Mesh(mesh) if mesh.texture_id == icon.texture.id() => Some(mesh),
                    _ => None,
                })
                .unwrap();
            for vertex in &mesh.vertices {
                let pixel = vertex.pos.to_vec2() * scale;
                assert!(
                    (pixel - pixel.round()).length() < 0.001,
                    "{pixel:?} at {scale}"
                );
            }
        }
    }

    #[test]
    fn embedded_system_icons_decode_to_nonempty_images() {
        for &(id, bytes) in super::catalog::ICONS {
            let image = super::decode(bytes).unwrap_or_else(|| panic!("could not decode {id}"));
            assert!(
                image.pixels().iter().any(|pixel| pixel.a() > 0),
                "{id} has no visible pixels",
            );
        }
    }
}
