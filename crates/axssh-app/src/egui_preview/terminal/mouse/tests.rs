use super::*;
use crate::egui_preview::session::Session;
use axssh_terminal::terminal::TerminalModel;
use egui::{Context, MouseWheelUnit, RawInput, Rect, TouchPhase, pos2, vec2};

const LEFT: Pos2 = pos2(30.0, 40.0);
const RIGHT: Pos2 = pos2(430.0, 80.0);

struct Fixture {
    ctx: Context,
    settings: AppearanceSettings,
    panes: [(TerminalView, mpsc::Receiver<Intent>); 2],
    time: f64,
}

impl Fixture {
    fn new(mode: &[u8]) -> Self {
        let mut fixture = Self {
            ctx: Context::default(),
            settings: AppearanceSettings::default(),
            panes: std::array::from_fn(|index| {
                let mut terminal = TerminalModel::new(40, 16, 100);
                terminal.process(mode);
                let (session, _, intents) = Session::fixture(Frame {
                    revision: 1,
                    terminal: terminal.snapshot(),
                    exited: false,
                    notice: None,
                    title: None,
                });
                let mut view =
                    TerminalView::new(index as u64, None, "Terminal".into(), session, None);
                view.focus_on_show = index == 0;
                (view, intents)
            }),
            time: 0.0,
        };
        fixture.run(true, vec![Event::PointerMoved(LEFT)]);
        fixture.drain(0);
        fixture.drain(1);
        fixture
    }

    fn run(&mut self, focused: bool, events: Vec<Event>) {
        self.time += 0.05;
        let palette = self.settings.theme.dark_palette();
        let mut output = self.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 360.0))),
                focused,
                time: Some(self.time),
                events,
                ..Default::default()
            },
            |ui| {
                for (index, (view, _)) in self.panes.iter_mut().enumerate() {
                    let bounds =
                        Rect::from_min_size(pos2(index as f32 * 400.0, 0.0), vec2(395.0, 360.0));
                    let mut child =
                        ui.new_child(egui::UiBuilder::new().id_salt(index).max_rect(bounds));
                    child.shrink_clip_rect(bounds);
                    view.show(&mut child, &self.settings, &palette, false, true);
                }
            },
        );
        output.textures_delta.clear();
    }

    fn drain(&mut self, pane: usize) -> Vec<Intent> {
        std::iter::from_fn(|| self.panes[pane].1.try_recv().ok())
            .filter(|intent| !matches!(intent, Intent::Focus(_) | Intent::Resize(_)))
            .collect()
    }

    fn menu_open(&self, pane: usize) -> bool {
        self.panes[pane]
            .0
            .input_id
            .and_then(|id| self.ctx.read_response(id))
            .is_some_and(|response| response.context_menu_opened())
    }
}

fn wheel(x: f32, y: f32, modifiers: Modifiers) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(x, y),
        phase: TouchPhase::Move,
        modifiers,
    }
}

fn click(button: PointerButton, pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        button,
        pos,
        pressed,
        modifiers,
    }
}

#[test]
fn wheels_follow_the_pointer_at_each_event_in_a_split() {
    let mut fixture = Fixture::new(b"");
    fixture.run(
        true,
        vec![
            wheel(0.0, 3.0, Modifiers::NONE),
            Event::PointerMoved(RIGHT),
            wheel(0.0, -2.0, Modifiers::NONE),
        ],
    );
    assert!(matches!(fixture.drain(0).as_slice(), [Intent::Scroll(3)]));
    assert!(matches!(fixture.drain(1).as_slice(), [Intent::Scroll(-2)]));
}

#[test]
fn wheel_reporting_supports_both_axes_and_shift_uses_local_history() {
    let mut fixture = Fixture::new(b"\x1b[?1002h\x1b[?1006h");
    fixture.run(
        true,
        vec![
            wheel(-2.0, 3.0, Modifiers::CTRL),
            wheel(0.0, -1.0, Modifiers::SHIFT),
        ],
    );
    let intents = fixture.drain(0);
    assert!(matches!(
        intents.as_slice(),
        [
            Intent::Mouse {
                event: TerminalMouseEvent {
                    button: Button::WheelRight,
                    kind: Kind::Press,
                    ..
                },
                steps: 2,
                ..
            },
            Intent::Mouse {
                event: TerminalMouseEvent {
                    button: Button::WheelUp,
                    kind: Kind::Press,
                    modifiers: TerminalMouseModifiers { control: true, .. },
                    ..
                },
                steps: 3,
                ..
            },
            Intent::Scroll(-1),
        ]
    ));

    let mut alternate = Fixture::new(b"\x1b[?1049h");
    alternate.run(true, vec![wheel(0.0, 1.0, Modifiers::NONE)]);
    assert!(matches!(
        alternate.drain(0).as_slice(),
        [Intent::Mouse {
            event: TerminalMouseEvent {
                button: Button::WheelUp,
                ..
            },
            steps: 1,
            ..
        }]
    ));
}

#[test]
fn release_stays_with_the_pane_that_accepted_the_press() {
    let mut fixture = Fixture::new(b"\x1b[?1002h\x1b[?1006h");
    let button = PointerButton::Primary;
    fixture.run(true, vec![click(button, LEFT, true, Modifiers::NONE)]);
    fixture.run(
        true,
        vec![
            Event::PointerMoved(RIGHT),
            click(button, RIGHT, false, Modifiers::SHIFT),
        ],
    );
    assert!(matches!(
        fixture.drain(0).as_slice(),
        [
            Intent::Mouse {
                event: TerminalMouseEvent {
                    button: Button::Left,
                    kind: Kind::Press,
                    ..
                },
                ..
            },
            Intent::Mouse {
                event: TerminalMouseEvent {
                    button: Button::Left,
                    kind: Kind::Motion,
                    ..
                },
                ..
            },
            Intent::Mouse {
                event: TerminalMouseEvent {
                    button: Button::Left,
                    kind: Kind::Release,
                    modifiers: TerminalMouseModifiers { shift: true, .. },
                    ..
                },
                ..
            },
        ]
    ));
    assert!(fixture.drain(1).is_empty());

    fixture.run(true, vec![click(button, RIGHT, true, Modifiers::NONE)]);
    fixture.run(false, vec![Event::WindowFocused(false)]);
    assert!(matches!(
        fixture.drain(1).as_slice(),
        [
            Intent::Mouse {
                event: TerminalMouseEvent {
                    kind: Kind::Press,
                    ..
                },
                ..
            },
            Intent::Mouse {
                event: TerminalMouseEvent {
                    kind: Kind::Release,
                    ..
                },
                ..
            },
        ]
    ));
}

#[test]
fn right_click_uses_the_program_or_local_menu() {
    let mut fixture = Fixture::new(b"\x1b[?1000h");
    let button = PointerButton::Secondary;
    for pressed in [true, false] {
        fixture.run(true, vec![click(button, LEFT, pressed, Modifiers::NONE)]);
    }
    assert!(!fixture.menu_open(0));
    assert!(matches!(
        fixture.drain(0).as_slice(),
        [
            Intent::Mouse {
                event: TerminalMouseEvent {
                    kind: Kind::Press,
                    button: Button::Right,
                    ..
                },
                ..
            },
            Intent::Mouse {
                event: TerminalMouseEvent {
                    kind: Kind::Release,
                    button: Button::Right,
                    ..
                },
                ..
            },
        ]
    ));
    for pressed in [true, false] {
        fixture.run(true, vec![click(button, LEFT, pressed, Modifiers::SHIFT)]);
    }
    assert!(fixture.menu_open(0));
    assert!(fixture.drain(0).is_empty());
}

#[test]
fn local_drag_and_multiple_clicks_select_text() {
    let mut fixture = Fixture::new(b"\x1b[?1002h");
    fixture.settings.terminal_mouse_local_selection_priority = true;
    let button = PointerButton::Primary;
    let end = LEFT + vec2(40.0, 20.0);
    fixture.run(true, vec![click(button, LEFT, true, Modifiers::NONE)]);
    fixture.run(
        true,
        vec![
            Event::PointerMoved(end),
            click(button, end, false, Modifiers::NONE),
        ],
    );
    let selection = fixture.panes[0].0.selection.expect("select dragged cells");
    assert_ne!(selection.start, selection.end);
    assert!(fixture.drain(0).is_empty());

    for count in 1..=3 {
        fixture.run(true, vec![click(button, end, true, Modifiers::NONE)]);
        fixture.run(true, vec![click(button, end, false, Modifiers::NONE)]);
        let intents = fixture.drain(0);
        if count == 1 {
            assert!(intents.is_empty());
        } else {
            assert!(
                matches!(intents.as_slice(), [Intent::Select { line, .. }] if *line == (count == 3))
            );
        }
    }

    fixture.run(true, vec![click(button, end, true, Modifiers::ALT)]);
    fixture.run(true, vec![click(button, end, false, Modifiers::NONE)]);
    for intent in fixture.drain(0) {
        assert!(matches!(
            intent,
            Intent::Mouse {
                event: TerminalMouseEvent {
                    button: Button::Left,
                    modifiers: TerminalMouseModifiers { alt: false, .. },
                    ..
                },
                ..
            }
        ));
    }
}
