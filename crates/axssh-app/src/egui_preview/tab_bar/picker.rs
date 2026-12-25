use crate::egui_preview::{controls, i18n::Localizer};
use eframe::egui::{
    self, Popup, PopupCloseBehavior, Rect, RectAlign, ScrollArea, Stroke, Ui, pos2, vec2,
};

use super::{Action, Colors, Sidebar, button, font, paint_icon, paint_text};

const WIDTH: f32 = 300.0;
const ROW_HEIGHT: f32 = 38.0;

pub(super) fn show(
    ui: &Ui,
    sidebar: &Sidebar,
    rect: Rect,
    colors: &Colors,
    filter: &mut String,
    can_open: bool,
) -> Option<Action> {
    let locale = Localizer::current(ui.ctx());
    let open_connection = locale.text("tab-open-connection");
    let add = button(
        ui,
        rect,
        ui.id().with("open_connection"),
        &open_connection,
        can_open,
    );
    let popup_id = Popup::default_response_id(&add);
    if !can_open {
        Popup::close_id(ui.ctx(), popup_id);
    }
    let open = Popup::is_id_open(ui.ctx(), popup_id);
    let clicked = add.clicked();
    if clicked && !open {
        filter.clear();
    }
    if add.hovered() || add.has_focus() || open {
        ui.painter().rect_filled(rect, 0, colors.hover);
    }
    let ink = if can_open { colors.text } else { colors.muted };
    let center = rect.center();
    let stroke = Stroke::new(1.6, ink);
    ui.painter()
        .hline(center.x - 3.8..=center.x + 3.8, center.y, stroke);
    ui.painter()
        .vline(center.x, center.y - 3.8..=center.y + 3.8, stroke);
    if !open {
        add.clone().on_hover_text(if can_open {
            open_connection.clone()
        } else {
            locale.text("workspace-working")
        });
    }

    Popup::from_toggle_button_response(&add)
        .align(RectAlign::BOTTOM_END)
        .width(WIDTH)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(
            egui::Frame::popup(ui.style())
                .fill(colors.panel)
                .inner_margin(6),
        )
        .show(|ui| {
            ui.set_width(WIDTH - 12.0);
            let search = ui.add(
                controls::text_input(filter)
                    .desired_width(f32::INFINITY)
                    .hint_text(locale.text("sidebar-search"))
                    .char_limit(128),
            );
            if clicked && !open {
                search.request_focus();
            }
            let query = filter.trim().to_lowercase();
            let local_title = locale.text("sidebar-local-shell");
            let local_detail = locale.text("sidebar-local-description");
            let local = format!("{local_title} {local_detail}")
                .to_lowercase()
                .contains(&query)
                || "local shell open a new local shell".contains(&query);
            let ungrouped = locale.text("sidebar-ungrouped").to_lowercase();
            let rows = sidebar
                .connection_options(&query, &ungrouped)
                .collect::<Vec<_>>();
            let row_count = rows.len() + usize::from(local);
            let mut action = None;
            if search.lost_focus()
                && ui.input(|input| input.key_pressed(egui::Key::Enter))
                && row_count == 1
            {
                action = if local {
                    Some(Action::LocalShell)
                } else {
                    rows.first().map(|row| Action::Connect(row.id))
                };
            }
            if row_count == 0 {
                ui.label(locale.text("sidebar-no-results"));
            } else {
                ui.spacing_mut().item_spacing.y = 0.0;
                ScrollArea::vertical()
                    .max_height(264.0)
                    .auto_shrink([false, true])
                    .show_rows(ui, ROW_HEIGHT, row_count, |ui, visible| {
                        for index in visible {
                            let row = index
                                .checked_sub(usize::from(local))
                                .and_then(|index| rows.get(index));
                            let (label, detail, icon, id, target) = match row {
                                Some(row) => (
                                    row.name,
                                    row.endpoint,
                                    row.icon,
                                    ui.id().with(row.id),
                                    Action::Connect(row.id),
                                ),
                                None => (
                                    local_title.as_ref(),
                                    local_detail.as_ref(),
                                    sidebar.tab_icon(None),
                                    ui.id().with("local_shell"),
                                    Action::LocalShell,
                                ),
                            };
                            let rect = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT)).1;
                            let response = button(ui, rect, id, label, true);
                            if response.hovered() || response.has_focus() {
                                ui.painter().rect_filled(rect, 4, colors.hover);
                            }
                            let left = rect.left() + 32.0;
                            let painter = ui.painter();
                            paint_icon(
                                painter,
                                sidebar,
                                pos2(rect.left() + 16.0, rect.center().y),
                                icon,
                                colors.text,
                            );
                            paint_text(
                                painter,
                                Rect::from_min_max(
                                    pos2(left, rect.top() + 3.0),
                                    pos2(rect.right() - 6.0, rect.center().y + 1.0),
                                ),
                                label,
                                font(13.0, true),
                                colors.text,
                                egui::Align2::LEFT_CENTER,
                            );
                            paint_text(
                                painter,
                                Rect::from_min_max(
                                    pos2(left, rect.center().y + 1.0),
                                    rect.max - vec2(6.0, 3.0),
                                ),
                                detail,
                                font(11.0, false),
                                colors.muted,
                                egui::Align2::LEFT_CENTER,
                            );
                            if response.clicked() {
                                action = Some(target);
                            }
                        }
                    });
            }
            if action.is_some() {
                ui.close();
            }
            action
        })?
        .inner
}
