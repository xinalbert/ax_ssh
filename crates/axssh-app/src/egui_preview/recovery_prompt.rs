use std::time::Duration;

use axssh_config::config::ThemePalette;
use eframe::egui;

use super::color;
use super::controls::primary_button;
use super::i18n::Localizer;
use super::session::reconnect::{Action, Offer};

const PADDING: f32 = 12.0;
const GAP: f32 = 8.0;
const DIVIDER_HEIGHT: f32 = 1.0;
const BUTTON_PADDING: egui::Vec2 = egui::vec2(12.0, 6.0);

pub(super) fn show(
    ui: &mut egui::Ui,
    owner: u64,
    bounds: egui::Rect,
    reason: &str,
    offer: Offer,
    palette: &ThemePalette,
) -> Option<Action> {
    let bounds = bounds.intersect(ui.clip_rect());
    if bounds.width() < 36.0 || bounds.height() < 36.0 {
        return None;
    }
    let locale = Localizer::current(ui.ctx());
    let countdown = offer.countdown();
    let status = if let Some((seconds, attempt, limit)) = countdown {
        if seconds > 0 {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        Some(locale.with(
            "connection-retry-countdown",
            [
                ("seconds", seconds.into()),
                ("attempt", attempt.into()),
                ("limit", limit.into()),
            ],
        ))
    } else {
        match offer {
            Offer::Busy => Some(locale.text("connection-retry-busy")),
            Offer::Closing => Some(locale.text("connection-retry-closing")),
            _ => None,
        }
    };
    let stop = countdown.map(|_| locale.text("connection-stop-retrying"));
    let retry = match offer {
        Offer::Backoff { .. } => Some(locale.text("connection-retry-now")),
        Offer::Retry | Offer::Busy => Some(locale.text("connection-retry")),
        _ => None,
    };

    let card_width = (bounds.width() - 12.0).min(440.0);
    let card_height = (bounds.height() - 12.0).min(260.0);
    let padding = PADDING.min(card_width.min(card_height) / 4.0);
    let width = card_width - padding * 2.0;
    let max_height = card_height - padding * 2.0;
    let wrap = |text: &str, width, style| {
        egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Wrap), width, style)
    };
    let heading = wrap(
        &locale.text("tab-disconnected"),
        width,
        egui::TextStyle::Heading,
    );
    let details = [(!reason.is_empty()).then_some(reason), status.as_deref()];
    let details_height = details
        .into_iter()
        .flatten()
        .map(|text| wrap(text, width, egui::TextStyle::Body).size().y + GAP)
        .sum::<f32>();
    let heading_height = heading.size().y;
    let body_height = heading_height + details_height;

    let button_sizes = [stop.as_deref(), retry.as_deref()].map(|label| {
        label.map_or(egui::Vec2::ZERO, |label| {
            wrap(
                label,
                (width - BUTTON_PADDING.x * 2.0).max(1.0),
                egui::TextStyle::Body,
            )
            .size()
                + BUTTON_PADDING * 2.0
        })
    });
    let [stop_size, retry_size] = button_sizes;
    let stacked = stop.is_some() && stop_size.x + GAP + retry_size.x > width;
    let buttons_height = if stacked {
        stop_size.y + GAP + retry_size.y
    } else {
        stop_size.y.max(retry_size.y)
    };
    let footer_height = if retry.is_some() {
        GAP * 2.0 + DIVIDER_HEIGHT + buttons_height
    } else {
        0.0
    };
    let height = (body_height + footer_height).min(max_height).max(1.0);
    let card = egui::Rect::from_center_size(
        bounds.center(),
        egui::vec2(card_width, height + padding * 2.0),
    );
    let painter = ui.painter().with_clip_rect(bounds);
    painter.rect(
        card,
        6,
        color(&palette.panel),
        egui::Stroke::new(1.0, color(&palette.border)),
        egui::StrokeKind::Inside,
    );
    let content = card.shrink(padding);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id(ui.id().with(("connection-recovery", owner)))
            .max_rect(content)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.shrink_clip_rect(content);
    child.set_width(width);
    child.spacing_mut().item_spacing = egui::Vec2::splat(GAP);
    let body = |ui: &mut egui::Ui| {
        ui.label(heading);
        for detail in details.into_iter().flatten() {
            ui.add(egui::Label::new(detail).wrap());
        }
    };
    let footer = |ui: &mut egui::Ui| {
        let retry = retry.as_deref()?;
        ui.add(egui::Separator::default().spacing(DIVIDER_HEIGHT));
        let layout = if stacked {
            egui::Layout::top_down(egui::Align::Max)
        } else {
            egui::Layout::right_to_left(egui::Align::Center)
        };
        let row_size = egui::vec2(ui.available_width(), buttons_height);
        ui.allocate_ui_with_layout(row_size, layout, |ui| {
            ui.spacing_mut().button_padding = BUTTON_PADDING;
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            let stop_clicked = |ui: &mut egui::Ui| {
                stop.as_deref()
                    .is_some_and(|label| ui.button(label).clicked())
            };
            let (stop, retry) = if stacked {
                (stop_clicked(ui), primary_button(ui, true, retry).clicked())
            } else {
                let retry = primary_button(ui, true, retry).clicked();
                (stop_clicked(ui), retry)
            };
            if retry {
                Some(Action::Retry)
            } else {
                stop.then_some(Action::Stop)
            }
        })
        .inner
    };

    let scroll = egui::ScrollArea::vertical()
        .auto_shrink([false, true])
        .min_scrolled_height(1.0);
    let body_space = height - footer_height;
    if body_height <= body_space {
        body(&mut child);
    } else if body_space >= heading_height {
        scroll.max_height(body_space).show(&mut child, body);
    } else {
        return scroll
            .show(&mut child, |ui| {
                body(ui);
                footer(ui)
            })
            .inner;
    }
    footer(&mut child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::TreeUpdate;

    fn widget_rect(tree: &TreeUpdate, text: &str) -> egui::Rect {
        let bounds = tree
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.label() == Some(text) || node.value() == Some(text))
                    .then(|| node.bounds())
                    .flatten()
            })
            .unwrap_or_else(|| panic!("missing widget {text}"));
        egui::Rect::from_min_max(
            egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
            egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
        )
    }

    fn click(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn recovery_buttons_stay_in_their_panes_and_only_trigger_the_clicked_one() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        super::super::configure_style(&ctx, &Default::default());
        let palette = axssh_config::config::AppSettings::default()
            .appearance
            .theme
            .dark_palette();
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 500.0));
        let left = viewport.with_max_x(445.0);
        let right = viewport.with_min_x(455.0);
        let backoff = Offer::Backoff {
            until: tokio::time::Instant::now() + Duration::from_secs(16),
            attempt: 1,
        };
        let frame = |events| {
            let mut actions = (None, None);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    events,
                    ..Default::default()
                },
                |ui| {
                    actions.0 = show(ui, 1, left, "Terminal connection lost", backoff, &palette);
                    actions.1 = show(ui, 2, right, "SFTP connection lost", Offer::Retry, &palette);
                },
            );
            output.textures_delta.clear();
            (actions, output.platform_output.accesskit_update)
        };
        frame(Vec::new());
        let (actions, tree) = frame(Vec::new());
        assert!(actions.0.is_none() && actions.1.is_none());
        let tree = tree.unwrap();
        let stop = widget_rect(&tree, "Stop automatic retries");
        let retry_now = widget_rect(&tree, "Reconnect now");
        let retry = widget_rect(&tree, "Reconnect");
        assert!(left.contains_rect(stop) && left.contains_rect(retry_now));
        assert!(right.contains_rect(retry));
        assert!(widget_rect(&tree, "Terminal connection lost").bottom() < stop.top());
        assert!(widget_rect(&tree, "SFTP connection lost").bottom() < retry.top());
        assert!(stop.right() < retry_now.left());
        assert!((stop.center().y - retry_now.center().y).abs() <= 1.0);
        assert!(retry.right() >= right.right() - 18.0);
        for (pos, expected) in [
            (stop.center(), (Some(Action::Stop), None)),
            (retry.center(), (None, Some(Action::Retry))),
        ] {
            frame(vec![egui::Event::PointerMoved(pos), click(pos, true)]);
            assert!(frame(vec![click(pos, false)]).0 == expected);
        }
    }

    #[test]
    fn scrolling_a_long_reason_keeps_stacked_actions_clickable() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        super::super::configure_style(&ctx, &Default::default());
        let palette = axssh_config::config::AppSettings::default()
            .appearance
            .theme
            .dark_palette();
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(220.0, 210.0));
        let reason = "Network is unreachable.\n".repeat(24);
        let backoff = Offer::Backoff {
            until: tokio::time::Instant::now() + Duration::from_secs(16),
            attempt: 1,
        };
        let frame = |events| {
            let mut action = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    events,
                    ..Default::default()
                },
                |ui| action = show(ui, 1, viewport, &reason, backoff, &palette),
            );
            output.textures_delta.clear();
            (action, output.platform_output.accesskit_update.unwrap())
        };
        frame(Vec::new());
        let (_, before) = frame(Vec::new());
        let title = widget_rect(&before, "Disconnected");
        let stop = widget_rect(&before, "Stop automatic retries");
        let retry = widget_rect(&before, "Reconnect now");
        assert!(stop.bottom() < retry.top());
        assert!((stop.right() - retry.right()).abs() <= 1.0);
        assert!(viewport.contains_rect(stop) && viewport.contains_rect(retry));

        frame(vec![
            egui::Event::PointerMoved(title.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -80.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            },
        ]);
        let (_, after) = frame(Vec::new());
        assert!(widget_rect(&after, &reason).top() < widget_rect(&before, &reason).top());
        assert_eq!(widget_rect(&after, "Stop automatic retries"), stop);
        assert_eq!(widget_rect(&after, "Reconnect now"), retry);
        for (pos, action) in [
            (stop.center(), Action::Stop),
            (retry.center(), Action::Retry),
        ] {
            frame(vec![egui::Event::PointerMoved(pos), click(pos, true)]);
            assert!(frame(vec![click(pos, false)]).0 == Some(action));
        }
    }
}
