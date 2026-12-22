use axssh_config::config::{AppSettings, SessionProfile, SessionStore};
use eframe::egui::{Event, RawInput};

use super::*;

const TAB_WIDTH: u16 = 172;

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
            sftp: false,
        })
        .collect()
}

struct Preview {
    context: egui::Context,
    palette: ThemePalette,
    sidebar: Sidebar,
    bar: TabBar,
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
                    },
                );
            },
        );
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
