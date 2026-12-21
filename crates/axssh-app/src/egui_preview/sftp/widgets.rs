use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Rect, Stroke, pos2, vec2};

pub(super) fn region(
    ui: &mut egui::Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> egui::Ui {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(ui.clip_rect().intersect(rect));
    child.spacing_mut().item_spacing.y = 0.0;
    child.spacing_mut().scroll.floating = true;
    child
}

pub(super) fn button(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    enabled: bool,
    selected: bool,
) -> egui::Response {
    let mut child = region(ui, rect, label);
    child.add_enabled(
        enabled,
        egui::Button::new(label)
            .selected(selected)
            .truncate()
            .min_size(rect.size()),
    )
}

pub(super) fn cell(
    ui: &egui::Ui,
    rect: Rect,
    text: &str,
    size: f32,
    ink: Color32,
    right_aligned: bool,
    bold: bool,
) -> bool {
    if rect.width() <= 0.0 {
        return false;
    }
    let font = font(size, bold);
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ink);
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    let x = if right_aligned {
        rect.right() - galley.size().x
    } else {
        rect.left()
    };
    ui.painter().with_clip_rect(rect).galley(
        pos2(x, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
    elided
}

pub(super) fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name("AxSSH bold".into()))
    } else {
        FontId::proportional(size)
    }
}

pub(super) fn bottom_rule(ui: &egui::Ui, rect: Rect, color: Color32) {
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, color));
}

pub(super) fn left_part(rect: Rect, width: f32) -> Rect {
    Rect::from_min_size(rect.min, vec2(width.min(rect.width()), rect.height()))
}

pub(super) fn right_part(rect: Rect, width: f32) -> Rect {
    let width = width.min(rect.width());
    Rect::from_min_size(
        pos2(rect.right() - width, rect.top()),
        vec2(width, rect.height()),
    )
}

pub(super) fn band(rect: Rect, top: f32, height: f32) -> Rect {
    Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), height))
}

pub(super) fn empty(ui: &egui::Ui, rect: Rect, text: &str, ink: Color32) {
    ui.painter().with_clip_rect(rect).text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font(13.0, false),
        ink,
    );
}

pub(super) fn bytes(value: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * MIB;
    match value {
        0..1024 => format!("{value} B"),
        1024..MIB => format!("{:.1} KiB", value as f64 / 1024.0),
        MIB..GIB => format!("{:.1} MiB", value as f64 / MIB as f64),
        _ => format!("{:.1} GiB", value as f64 / GIB as f64),
    }
}
