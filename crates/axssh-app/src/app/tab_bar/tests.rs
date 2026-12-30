use axssh_config::config::{AppSettings, SessionProfile, SessionStore};
use eframe::egui::{Event, RawInput};

use super::*;

const TAB_WIDTH: u16 = 172;

#[test]
fn typical_connected_title_fits_at_fractional_display_scales() {
    let mut preview = Preview::new(&SessionStore::default());
    let mut entries = tabs(2);
    entries[0].title = "Build gateway".into();
    entries[1].state = Some(State::Connecting);
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(520.0, 360.0))),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&input.viewport_id)
            .unwrap()
            .native_pixels_per_point = Some(scale);
        let mut output = preview.context.run_ui(input, |ui| {
            preview.bar.show(
                ui,
                &entries,
                &preview.sidebar,
                Options {
                    palette: &preview.palette,
                    active: Some(1),
                    width: TAB_WIDTH,
                    reveal_active: true,
                    can_open: true,
                    can_detach: true,
                    split: Some(true),
                },
            );
        });
        output.textures_delta.clear();
        let status_dots: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Circle(circle) if circle.radius == TAB_STATUS_RADIUS => Some(circle),
                _ => None,
            })
            .collect();
        assert_eq!(status_dots.len(), 1);
        for (entry, elided) in entries.iter().zip([false, true]) {
            let (galley, clip) = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == entry.title() => {
                        Some((&text.galley, shape.clip_rect))
                    }
                    _ => None,
                })
                .unwrap();
            assert_eq!(galley.pixels_per_point, scale);
            assert_eq!(
                galley.elided,
                elided,
                "{} at {scale}, available width {}",
                entry.title(),
                clip.width()
            );
            if matches!(entry.state, Some(State::Connected)) {
                let dot = status_dots[0];
                assert!(dot.center.x - dot.radius >= clip.right() + TAB_CONTENT_GAP);
                assert_eq!(dot.center.y, clip.center().y);
            }
        }
    }
}

#[test]
fn rtt_status_uses_the_slint_bands_and_stale_text_replaces_the_reading() {
    let preview = Preview::new(&SessionStore::default());
    let colors = Colors::new(&preview.palette, egui::Theme::Dark);
    let mut latency = ConnectionLatencySnapshot {
        state: "good",
        milliseconds: 42,
        updated_at: "15:30:10".into(),
    };
    let locale = Localizer::new("en").unwrap();
    assert_eq!(
        latency_text(&locale, &latency),
        "Connected · SSH RTT: 42 ms\nUpdated: 15:30:10"
    );
    for (state, color) in [
        ("good", colors.success),
        ("moderate", colors.latency_moderate),
        ("high", colors.latency_high),
        ("poor", colors.danger),
        ("timeout", colors.danger),
        ("measuring", colors.muted),
        ("stale", colors.muted),
        ("unavailable", colors.muted),
    ] {
        latency.state = state;
        assert_eq!(colors.status_dot(Some(&latency)), color);
    }
    latency.state = "stale";
    assert_eq!(
        latency_text(&locale, &latency),
        "Connected · SSH latency data expired"
    );
    assert_eq!(colors.status_dot(None), colors.success);
}

#[test]
fn x11_failure_appears_only_in_its_tab_tooltip() {
    let mut preview = Preview::new(&SessionStore::default());
    preview
        .context
        .style_mut_of(preview.context.theme(), |style| {
            style.interaction.show_tooltips_only_when_still = false;
            style.interaction.tooltip_delay = 0.0;
        });
    let reason = "The SSH server rejected X11 forwarding";
    let mut entries = tabs(2);
    entries[0].x11_statuses = vec![X11Status::Enabled];
    entries[1].x11_statuses = vec![X11Status::Unavailable(reason.into())];
    let mut time = 0.0;
    let mut draw = |events| {
        time += 0.2;
        let mut output = preview.context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640.0, 360.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                preview.bar.show(
                    ui,
                    &entries,
                    &preview.sidebar,
                    Options {
                        palette: &preview.palette,
                        active: Some(1),
                        width: TAB_WIDTH,
                        reveal_active: false,
                        can_open: true,
                        can_detach: true,
                        split: None,
                    },
                );
            },
        );
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let displays_failure = |labels: &[String]| labels.iter().any(|label| label.contains(reason));
    assert!(!displays_failure(&draw(vec![])));
    draw(vec![Event::PointerMoved(pos2(LEADING + 45.0, 17.0))]);
    draw(vec![]);
    let labels = draw(vec![]);
    assert!(
        labels.iter().any(|label| label == "X11 forwarding enabled"),
        "{labels:?}"
    );
    assert!(!displays_failure(&labels));
    let second_tab = pos2(LEADING + f32::from(TAB_WIDTH) + 45.0, 17.0);
    draw(vec![Event::PointerMoved(second_tab)]);
    draw(vec![]);
    let labels = draw(vec![]);
    assert!(displays_failure(&labels), "{labels:?}");
}

fn tabs(count: u64) -> Vec<Entry<'static>> {
    (1..=count)
        .map(|id| Entry {
            id,
            title: "Long tab title with an ellipsis".into(),
            window_title: None,
            close_label: "Close tab".into(),
            icon: None,
            system_release: None,
            state: Some(State::Connected),
            latency: None,
            x11_statuses: Vec::new(),
            sftp: false,
            detachable: true,
        })
        .collect()
}

struct Preview {
    context: egui::Context,
    palette: ThemePalette,
    sidebar: Sidebar,
    bar: TabBar,
    moved_window: bool,
    split: Option<bool>,
}

impl Preview {
    fn new(store: &SessionStore) -> Self {
        let settings = AppSettings::default();
        let context = egui::Context::default();
        context.enable_accesskit();
        super::super::configure_style(&context, &settings);
        Self {
            context,
            palette: settings.appearance.theme.dark_palette(),
            sidebar: Sidebar::new(store),
            bar: TabBar::default(),
            moved_window: false,
            split: None,
        }
    }

    fn frame(
        &mut self,
        width: f32,
        tabs: &[Entry<'_>],
        active: u64,
        reveal: bool,
        events: Vec<Event>,
    ) -> Option<Action> {
        let mut action = None;
        let mut output = self.context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 360.0))),
                events,
                ..Default::default()
            },
            |ui| {
                action = self.bar.show(
                    ui,
                    tabs,
                    &self.sidebar,
                    Options {
                        palette: &self.palette,
                        active: Some(active),
                        width: TAB_WIDTH,
                        reveal_active: reveal,
                        can_open: true,
                        can_detach: true,
                        split: self.split,
                    },
                );
            },
        );
        self.moved_window = output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::StartDrag);
        output.textures_delta.clear();
        action
    }
}

fn primary(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn detached_title_bar_keeps_controls_outside_the_window_drag_region() {
    let preview = Preview::new(&SessionStore::default());
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(520.0, 360.0));
    let icon = DetachedIcon {
        image: None,
        system_release: None,
    };
    let title = "Long terminal or SFTP title ".repeat(20);
    let frame = |split, events| {
        let mut action = None;
        let mut output = preview.context.run_ui(
            RawInput {
                screen_rect: Some(bounds),
                events,
                ..Default::default()
            },
            |ui| {
                action = detached_title_bar(
                    ui,
                    &preview.palette,
                    &title,
                    &icon,
                    DetachedStatus {
                        latency: None,
                        x11: &[],
                    },
                    split,
                    true,
                );
                assert_eq!(ui.available_rect_before_wrap().top(), HEIGHT);
            },
        );
        output.textures_delta.clear();
        let mut commands = output
            .viewport_output
            .remove(&egui::ViewportId::ROOT)
            .unwrap()
            .commands;
        commands.retain(|command| !matches!(command, egui::ViewportCommand::SetTheme(_)));
        (action, commands)
    };
    let click = |split, point, action, commands: Vec<egui::ViewportCommand>| {
        assert_eq!(frame(split, vec![]), (None, vec![]));
        assert_eq!(
            frame(
                split,
                vec![Event::PointerMoved(point), primary(point, true)]
            ),
            (None, vec![])
        );
        assert_eq!(
            frame(split, vec![primary(point, false)]),
            (action, commands)
        );
    };
    let y = HEIGHT * 0.5;
    let right = bounds.right();
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let right = {
        use super::super::desktop_titlebar::CONTROL_WIDTH;
        for (index, cmd) in [
            egui::ViewportCommand::Minimized(true),
            egui::ViewportCommand::Maximized(true),
            egui::ViewportCommand::Close,
        ]
        .into_iter()
        .enumerate()
        {
            click(
                Some(true),
                pos2(right - CONTROL_WIDTH * (2.5 - index as f32), y),
                None,
                vec![cmd],
            );
        }
        right - 3.0 * CONTROL_WIDTH
    };
    click(
        Some(true),
        pos2(right - SPLIT_BUTTON_WIDTH * 2.5, y),
        Some(DetachedAction::Split(Direction::Right)),
        vec![],
    );
    let previous_split = pos2(right - SPLIT_BUTTON_WIDTH * 1.5, y);
    click(
        Some(true),
        previous_split,
        Some(DetachedAction::Split(Direction::Down)),
        vec![],
    );
    click(
        None,
        pos2(right - SPLIT_BUTTON_WIDTH * 0.5, y),
        Some(DetachedAction::Return),
        vec![],
    );
    assert_eq!(
        frame(
            None,
            vec![
                Event::PointerMoved(previous_split),
                primary(previous_split, true)
            ]
        ),
        (
            None,
            if cfg!(target_os = "macos") {
                vec![egui::ViewportCommand::StartDrag]
            } else {
                vec![]
            }
        )
    );
}

#[test]
fn detach_button_clicks_without_reordering_or_moving_the_window() {
    let mut preview = Preview::new(&SessionStore::default());
    let mut tabs = tabs(2);
    tabs[1].detachable = false;
    let first = pos2(
        LEADING + f32::from(TAB_WIDTH) - CLOSE_WIDTH / 2.0 - WINDOW_BUTTON_OFFSET,
        15.0,
    );
    let second = first + vec2(f32::from(TAB_WIDTH), 0.0);
    let mut frame = |events| preview.frame(840.0, &tabs, 2, false, events);
    frame(vec![]);
    assert_eq!(
        frame(vec![Event::PointerMoved(second), primary(second, true)]),
        None
    );
    assert_eq!(frame(vec![primary(second, false)]), None);
    assert_eq!(
        frame(vec![Event::PointerMoved(first), primary(first, true)]),
        None
    );
    assert_eq!(
        frame(vec![primary(first, false)]),
        Some(Action::Detach(1, None))
    );
    assert!(!preview.moved_window);
    assert!(preview.bar.drag.is_none());
}

#[test]
fn reorder_and_close_use_distinct_hit_regions() {
    let mut preview = Preview::new(&SessionStore::default());
    let tabs = tabs(3);
    let body = pos2(LEADING + 45.0, 16.0);
    let close = pos2(LEADING + f32::from(TAB_WIDTH) - 14.0, 15.0);
    let second = body + vec2(f32::from(TAB_WIDTH), 0.0);
    let mut frame = |events| preview.frame(840.0, &tabs, 2, false, events);

    assert_eq!(frame(vec![]), None);
    assert_eq!(
        frame(vec![Event::PointerMoved(close), primary(close, true)]),
        None
    );
    assert_eq!(frame(vec![primary(close, false)]), Some(Action::Close(1)));
    assert_eq!(
        frame(vec![Event::PointerMoved(body), primary(body, true)]),
        None
    );
    assert_eq!(frame(vec![primary(body, false)]), Some(Action::Select(1)));
    assert_eq!(frame(vec![primary(body, true)]), None);
    assert_eq!(frame(vec![Event::PointerMoved(second)]), None);
    assert_eq!(
        frame(vec![primary(second, false)]),
        Some(Action::Move(1, 1))
    );
    assert!(preview.bar.drag.is_none());
    assert!(!preview.moved_window);
}

#[test]
fn only_blank_bar_space_starts_native_window_drag() {
    let mut preview = Preview::new(&SessionStore::default());
    let tabs = tabs(8);
    let blank = pos2(840.0 - HEIGHT - TRAILING / 2.0, 16.0);
    let tab = pos2(LEADING + 42.0, 16.0);
    let add = pos2(840.0 - HEIGHT / 2.0, 16.0);
    preview.frame(840.0, &tabs, 1, false, vec![]);
    for (pos, expects_drag) in [(tab, false), (add, false), (blank, true)] {
        preview.frame(
            840.0,
            &tabs,
            1,
            false,
            vec![Event::PointerMoved(pos), primary(pos, true)],
        );
        assert_eq!(preview.moved_window, expects_drag, "pressed {pos:?}");
        preview.frame(
            840.0,
            &tabs,
            1,
            false,
            vec![
                Event::PointerMoved(pos + vec2(0.0, 16.0)),
                primary(pos + vec2(0.0, 16.0), false),
            ],
        );
    }
}

#[test]
fn tab_drag_keeps_ownership_when_crossing_the_window_drag_area() {
    let mut preview = Preview::new(&SessionStore::default());
    let tabs = tabs(3);
    let start = pos2(LEADING + 42.0, 16.0);
    let blank = pos2(840.0 - HEIGHT - TRAILING / 2.0, 16.0);
    preview.frame(840.0, &tabs, 1, false, vec![]);
    for events in [
        vec![Event::PointerMoved(start), primary(start, true)],
        vec![Event::PointerMoved(blank)],
    ] {
        assert_eq!(preview.frame(840.0, &tabs, 1, false, events), None);
        assert!(!preview.moved_window);
    }
    assert_eq!(
        preview.frame(840.0, &tabs, 1, false, vec![primary(blank, false)]),
        Some(Action::Move(1, 2))
    );
    assert!(!preview.moved_window);
}

#[test]
fn split_buttons_keep_their_own_hit_regions() {
    let mut preview = Preview::new(&SessionStore::default());
    preview.split = Some(true);
    let tabs = tabs(8);
    let controls = 840.0 - HEIGHT - SPLIT_CONTROLS_WIDTH;
    preview.frame(840.0, &tabs, 1, false, vec![]);
    for (index, direction) in [Direction::Right, Direction::Down].into_iter().enumerate() {
        let point = pos2(controls + (index as f32 + 0.5) * SPLIT_BUTTON_WIDTH, 16.0);
        assert_eq!(
            preview.frame(
                840.0,
                &tabs,
                1,
                false,
                vec![Event::PointerMoved(point), primary(point, true)]
            ),
            None,
        );
        assert!(!preview.moved_window);
        assert_eq!(
            preview.frame(840.0, &tabs, 1, false, vec![primary(point, false)]),
            Some(Action::Split(direction)),
        );
    }
    let blank = pos2(controls - TRAILING / 2.0, 16.0);
    preview.frame(
        840.0,
        &tabs,
        1,
        false,
        vec![Event::PointerMoved(blank), primary(blank, true)],
    );
    assert!(preview.moved_window);
}

#[test]
fn release_outside_bar_detaches_live_tabs_and_escape_cancels() {
    let mut preview = Preview::new(&SessionStore::default());
    let mut tabs = tabs(2);
    tabs[1].detachable = false;
    let body = pos2(LEADING + 42.0, 16.0);
    let second = body + vec2(f32::from(TAB_WIDTH), 0.0);
    let below = pos2(340.0, 110.0);
    let mut frame = |events| preview.frame(840.0, &tabs, 1, false, events);
    frame(vec![]);
    for (start, stop, expected) in [
        (body, below, Some(Action::Detach(1, None))),
        (second, below, None),
        (body, pos2(body.x, HEIGHT + 4.0), None),
    ] {
        frame(vec![Event::PointerMoved(start), primary(start, true)]);
        assert_eq!(frame(vec![Event::PointerMoved(stop)]), None);
        assert_eq!(frame(vec![primary(stop, false)]), expected);
    }

    frame(vec![Event::PointerMoved(body), primary(body, true)]);
    frame(vec![Event::PointerMoved(below)]);
    frame(vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert_eq!(frame(vec![primary(below, false)]), None);
    assert!(preview.bar.drag.is_none());
}

#[test]
fn active_tab_is_revealed_on_selection_and_when_the_window_narrows() {
    let mut preview = Preview::new(&SessionStore::default());
    let tabs = tabs(8);
    preview.frame(1380.0, &tabs, 8, true, vec![]);
    let old = preview.bar.scroll.offset;
    preview.frame(520.0, &tabs, 8, false, vec![]);
    assert!(preview.bar.scroll.offset > old);
    assert_eq!(
        preview.bar.scroll.offset + preview.bar.scroll.viewport_width,
        8.0 * f32::from(TAB_WIDTH)
    );
    preview.frame(520.0, &tabs, 1, true, vec![]);
    assert_eq!(preview.bar.scroll.offset, 0.0);

    let wheel = |delta| Event::MouseWheel {
        source: egui::MouseWheelSource::Unknown,
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    };
    preview.frame(
        520.0,
        &tabs,
        1,
        false,
        vec![
            Event::PointerMoved(pos2(LEADING + 50.0, 16.0)),
            wheel(vec2(0.0, -50.0)),
        ],
    );
    let after_vertical = preview.bar.scroll.offset;
    assert!(after_vertical > 0.0);
    preview.frame(520.0, &tabs, 1, false, vec![wheel(vec2(-50.0, 0.0))]);
    assert!(preview.bar.scroll.offset > after_vertical);
    let after_horizontal = preview.bar.scroll.offset;
    preview.frame(
        520.0,
        &tabs,
        1,
        false,
        vec![
            Event::PointerMoved(pos2(504.0, 16.0)),
            wheel(vec2(-50.0, 0.0)),
        ],
    );
    assert_eq!(preview.bar.scroll.offset, after_horizontal);
}

#[test]
fn plus_search_enter_returns_the_saved_profile_id() {
    let profile = SessionProfile::new("Archive server", "archive.example.test", "tester");
    let id = profile.id;
    let mut preview = Preview::new(&SessionStore {
        sessions: vec![profile],
        ..Default::default()
    });
    let plus = pos2(784.0, 16.0);
    let mut frame = |events| preview.frame(800.0, &[], 0, false, events);
    frame(vec![]);
    frame(vec![Event::PointerMoved(plus), primary(plus, true)]);
    assert_eq!(frame(vec![primary(plus, false)]), None);
    assert_eq!(frame(vec![Event::Text("archive".into())]), None);
    assert_eq!(
        frame(vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]),
        Some(Action::Connect(id))
    );
}
