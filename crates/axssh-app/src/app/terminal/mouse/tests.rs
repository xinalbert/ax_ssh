use super::*;
use crate::app::session::Session;
use axssh_terminal::terminal::TerminalModel;
use egui::{Context, MouseWheelUnit, RawInput, Rect, TouchPhase, pos2, vec2};

const LEFT: Pos2 = pos2(30.0, 40.0);
const RIGHT: Pos2 = pos2(430.0, 80.0);
const LINK: Pos2 = pos2(20.0, 12.0);
const LINK_MODIFIER: Modifiers = if cfg!(target_os = "macos") {
    Modifiers::MAC_CMD
} else {
    Modifiers::CTRL
};

struct Fixture {
    ctx: Context,
    settings: AppearanceSettings,
    panes: [(TerminalView, mpsc::Receiver<Intent>); 2],
    frames: [tokio::sync::watch::Sender<Option<std::sync::Arc<Frame>>>; 2],
    copied: Option<String>,
    requested_paste: bool,
    time: f64,
}

impl Fixture {
    fn new(mode: &[u8]) -> Self {
        let [
            (left, left_intents, left_frame),
            (right, right_intents, right_frame),
        ] = std::array::from_fn(|index| {
            let (session, frames, intents) = Session::fixture(terminal_frame(1, mode));
            let mut view = TerminalView::new(index as u64, None, "Terminal".into(), session, None);
            view.focus_on_show = index == 0;
            (view, intents, frames)
        });
        let mut fixture = Self {
            ctx: Context::default(),
            settings: AppearanceSettings::default(),
            panes: [(left, left_intents), (right, right_intents)],
            frames: [left_frame, right_frame],
            copied: None,
            requested_paste: false,
            time: 0.0,
        };
        crate::app::configure_fonts(&fixture.ctx);
        fixture.run(true, vec![Event::PointerMoved(LEFT)]);
        fixture.drain(0);
        fixture.drain(1);
        fixture
    }

    fn run(&mut self, focused: bool, events: Vec<Event>) {
        self.run_with_modifiers(focused, Modifiers::NONE, events);
    }

    fn run_with_modifiers(&mut self, focused: bool, modifiers: Modifiers, mut events: Vec<Event>) {
        self.time += 0.05;
        events.insert(0, Event::ModifiersChanged(modifiers));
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
        self.requested_paste = output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::RequestPaste);
        self.copied =
            output
                .platform_output
                .commands
                .into_iter()
                .find_map(|command| match command {
                    egui::OutputCommand::CopyText(text) => Some(text),
                    _ => None,
                });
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

fn terminal_frame(revision: u64, output: &[u8]) -> Frame {
    let mut terminal = TerminalModel::new(40, 16, 100);
    terminal.process(output);
    snapshot_frame(revision, &mut terminal)
}

fn snapshot_frame(revision: u64, terminal: &mut TerminalModel) -> Frame {
    let snapshot = terminal.snapshot();
    let links = crate::app::session::links::Links::from_terminal(
        terminal,
        &snapshot,
        crate::app::session::links::Files::Ssh("example.test"),
    );
    Frame {
        revision,
        attempt: 1,
        terminal: snapshot,
        links,
        end: None,
        notice: None,
        recovery: None,
        paste_failure: None,
        forwarding: Default::default(),
        title: None,
    }
}

#[test]
fn image_only_paste_reaches_only_the_focused_terminal() {
    let mut fixture = Fixture::new(b"");
    fixture.run(true, vec![Event::Paste(String::new())]);
    assert!(matches!(
        fixture.drain(0).as_slice(),
        [Intent::PasteClipboard(None)]
    ));
    assert!(fixture.drain(1).is_empty());
}

#[test]
fn modifier_click_on_remote_path_uses_the_link_route_with_mouse_reporting() {
    let mut fixture = Fixture::new(b"\x1b[?1000h\x1b[?1006h/srv/project/src/main.rs:42:7");
    for pressed in [true, false] {
        fixture.run_with_modifiers(
            true,
            LINK_MODIFIER,
            vec![click(PointerButton::Primary, LINK, pressed, LINK_MODIFIER)],
        );
    }
    assert!(matches!(
        fixture.drain(0).as_slice(),
        [Intent::OpenLink { revision: 1, .. }]
    ));
    assert!(fixture.drain(1).is_empty());
    for (local_first, mods) in [(false, Modifiers::NONE), (true, Modifiers::ALT)] {
        fixture.settings.terminal_mouse_local_selection_priority = local_first;
        for pressed in [true, false] {
            fixture.run_with_modifiers(
                true,
                mods,
                vec![click(PointerButton::Primary, LINK, pressed, mods)],
            );
        }
        assert!(matches!(
            fixture.drain(0).as_slice(),
            [Intent::Mouse { .. }, Intent::Mouse { .. }]
        ));
        assert!(fixture.drain(1).is_empty());
    }
}

const OSC8_SOURCE_LINK: &[u8] = b"\x1b[?1049h\x1b[?1002h\x1b[?1006h\
    \x1b]8;id=source;file:///srv/project/src/main.rs#L42\x1b\\main.rs:42\x1b]8;;\x1b\\";

#[test]
fn plain_click_opens_an_explicit_source_link_in_both_mouse_modes() {
    let markdown_link =
        b"\x1b]7;file://example.test/srv/project\x07\x1b[?1049h\x1b[?1002h\x1b[?1006h\
        \x1b]8;;src/main.rs#L42\x1b\\source\x1b]8;;\x1b\\";
    for (stream, local_first) in [
        (OSC8_SOURCE_LINK, false),
        (OSC8_SOURCE_LINK, true),
        (markdown_link.as_slice(), false),
        (markdown_link.as_slice(), true),
    ] {
        let mut fixture = Fixture::new(stream);
        fixture.settings.terminal_mouse_local_selection_priority = local_first;
        fixture.run(true, vec![Event::PointerMoved(LINK)]);
        assert!(fixture.panes[0].0.mouse.link_hover.is_some());
        assert!(fixture.panes[1].0.mouse.link_hover.is_none());

        let button = PointerButton::Primary;
        fixture.run(true, vec![click(button, LINK, true, Modifiers::NONE)]);
        assert!(fixture.drain(0).is_empty());
        fixture.run(true, vec![click(button, LINK, false, Modifiers::NONE)]);
        assert!(matches!(
            fixture.drain(0).as_slice(),
            [Intent::OpenLink { revision: 1, .. }]
        ));
        assert!(fixture.drain(1).is_empty());
    }
}

#[test]
fn plain_drag_from_an_explicit_link_selects_text_without_opening_it() {
    let mut fixture = Fixture::new(OSC8_SOURCE_LINK);
    let button = PointerButton::Primary;
    let end = pos2(68.0, LINK.y);
    fixture.run(true, vec![click(button, LINK, true, Modifiers::NONE)]);
    fixture.run(true, vec![Event::PointerMoved(end)]);
    assert!(fixture.panes[0].0.selection.is_some());
    assert!(fixture.panes[0].0.mouse.link_hover.is_none());
    fixture.run(true, vec![click(button, end, false, Modifiers::NONE)]);
    assert!(fixture.panes[0].0.selection.is_some());
    assert!(fixture.drain(0).is_empty());
    assert!(fixture.drain(1).is_empty());
}

#[test]
fn plain_click_on_an_inactive_file_link_still_reaches_the_program() {
    let mut fixture = Fixture::new(
        b"\x1b[?1002h\x1b]8;;file://other.test/srv/main.rs#L42\x07main.rs:42\x1b]8;;\x07",
    );
    fixture.run(true, vec![Event::PointerMoved(LINK)]);
    assert!(fixture.panes[0].0.mouse.link_hover.is_none());
    for pressed in [true, false] {
        fixture.run(
            true,
            vec![click(
                PointerButton::Primary,
                LINK,
                pressed,
                Modifiers::NONE,
            )],
        );
    }
    assert!(matches!(
        fixture.drain(0).as_slice(),
        [Intent::Mouse { .. }, Intent::Mouse { .. }]
    ));
    assert!(fixture.drain(1).is_empty());
}

#[test]
fn unrelated_output_between_press_and_release_keeps_the_link_click() {
    let button = PointerButton::Primary;
    for (update, accepted) in [
        (b"https://example.test/\r\nmore output".as_slice(), true),
        (b"https://changed.test/\r\nmore output".as_slice(), false),
    ] {
        let mut fixture = Fixture::new(b"https://example.test/");
        fixture.run(true, vec![Event::PointerMoved(LINK)]);
        fixture.run_with_modifiers(
            true,
            LINK_MODIFIER,
            vec![click(button, LINK, true, LINK_MODIFIER)],
        );
        fixture.frames[0].send_replace(Some(std::sync::Arc::new(terminal_frame(2, update))));
        fixture.run_with_modifiers(
            true,
            LINK_MODIFIER,
            vec![click(button, LINK, false, LINK_MODIFIER)],
        );
        let intents = fixture.drain(0);
        if accepted {
            assert!(matches!(
                intents.as_slice(),
                [Intent::OpenLink { revision: 2, .. }]
            ));
        } else {
            assert!(intents.is_empty());
        }
    }
}

#[test]
fn link_hover_and_activation_take_priority_only_with_the_platform_modifier() {
    let mut fixture = Fixture::new(b"\x1b[?1002h\x1b[?1006hhttps://example.test/");
    fixture.run(true, vec![Event::PointerMoved(LINK)]);
    assert!(fixture.panes[0].0.mouse.link_hover.is_none());
    fixture.run_with_modifiers(true, LINK_MODIFIER, vec![]);
    assert!(fixture.panes[0].0.mouse.link_hover.is_some());
    assert!(fixture.panes[1].0.mouse.link_hover.is_none());
    let button = PointerButton::Primary;
    fixture.run_with_modifiers(
        true,
        LINK_MODIFIER,
        vec![click(button, LINK, true, LINK_MODIFIER)],
    );
    fixture.run_with_modifiers(
        true,
        LINK_MODIFIER,
        vec![click(button, LINK, false, LINK_MODIFIER)],
    );
    assert!(matches!(
        fixture.drain(0).as_slice(),
        [Intent::OpenLink {
            revision: 1,
            cell: (0, _),
            ..
        }]
    ));
    assert!(fixture.drain(1).is_empty());

    fixture.run(true, vec![click(button, LINK, true, Modifiers::NONE)]);
    fixture.run(true, vec![click(button, LINK, false, Modifiers::NONE)]);
    assert!(fixture.panes[0].0.mouse.link_hover.is_none());
    assert!(matches!(
        fixture.drain(0).as_slice(),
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
fn link_press_cancels_after_drag_or_modifier_release() {
    let mut fixture = Fixture::new(b"\x1b[?1002hhttps://example.test/");
    let button = PointerButton::Primary;
    fixture.run(true, vec![Event::PointerMoved(LINK)]);
    fixture.run_with_modifiers(
        true,
        LINK_MODIFIER,
        vec![click(button, LINK, true, LINK_MODIFIER)],
    );
    fixture.run_with_modifiers(
        true,
        LINK_MODIFIER,
        vec![Event::PointerMoved(RIGHT), Event::PointerMoved(LINK)],
    );
    fixture.run_with_modifiers(
        true,
        LINK_MODIFIER,
        vec![click(button, LINK, false, LINK_MODIFIER)],
    );
    assert!(fixture.drain(0).is_empty());
    assert!(fixture.drain(1).is_empty());

    fixture.run_with_modifiers(
        true,
        LINK_MODIFIER,
        vec![click(button, LINK, true, LINK_MODIFIER)],
    );
    fixture.run(true, vec![]);
    fixture.run_with_modifiers(
        true,
        LINK_MODIFIER,
        vec![click(button, LINK, false, LINK_MODIFIER)],
    );
    assert!(fixture.drain(0).is_empty());
}

#[test]
fn shift_and_alt_keep_the_existing_terminal_mouse_routes_over_links() {
    let mut fixture = Fixture::new(b"\x1b[?1002hhttps://example.test/");
    fixture.settings.terminal_mouse_local_selection_priority = true;
    let button = PointerButton::Primary;
    for (extra, expected) in [(Modifiers::SHIFT, 0), (Modifiers::ALT, 2)] {
        let mods = LINK_MODIFIER | extra;
        fixture.run_with_modifiers(true, mods, vec![Event::PointerMoved(LINK)]);
        assert!(fixture.panes[0].0.mouse.link_hover.is_none());
        fixture.run_with_modifiers(true, mods, vec![click(button, LINK, true, mods)]);
        fixture.run_with_modifiers(true, mods, vec![click(button, LINK, false, mods)]);
        let intents = fixture.drain(0);
        assert_eq!(intents.len(), expected);
        assert!(
            intents
                .iter()
                .all(|intent| matches!(intent, Intent::Mouse { .. }))
        );
    }
}

fn wheel(x: f32, y: f32, modifiers: Modifiers) -> Event {
    Event::MouseWheel {
        source: egui::MouseWheelSource::Unknown,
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
fn mouse_release_position_updates_do_not_turn_clicks_into_drags() {
    let modes: [(&[u8], &[Kind]); 2] = [
        (b"\x1b[?1003h\x1b[?1006h", &[Kind::Press, Kind::Release]),
        (
            b"\x1b[?1003h\x1b[?1006h\x1b[?1016h",
            &[Kind::Press, Kind::Motion, Kind::Release],
        ),
    ];
    for (mode, expected) in modes {
        let mut fixture = Fixture::new(mode);
        fixture.settings.terminal_mouse_local_selection_priority = true;
        let view = &fixture.panes[0].0;
        let rect = fixture
            .ctx
            .read_response(view.input_id.unwrap())
            .unwrap()
            .rect;
        let cell_width = view.metrics.unwrap().cell_width() as f32 / fixture.ctx.pixels_per_point();
        let start = rect.left_top() + vec2(8.0 + 2.5 * cell_width, 40.0);
        let same_cell = start + vec2(1.0, 0.0);
        let mods = Modifiers::ALT;
        let button = PointerButton::Primary;
        fixture.run_with_modifiers(true, mods, vec![click(button, start, true, mods)]);
        fixture.run_with_modifiers(
            true,
            mods,
            vec![
                Event::PointerMoved(same_cell),
                Event::PointerMoved(same_cell),
                click(button, same_cell, false, mods),
            ],
        );
        let kinds = fixture
            .drain(0)
            .into_iter()
            .map(|intent| match intent {
                Intent::Mouse { event, .. } => {
                    assert_eq!(event.button, Button::Left);
                    assert!(!event.modifiers.alt);
                    event.kind
                }
                _ => panic!("expected a terminal mouse event"),
            })
            .collect::<Vec<_>>();
        assert_eq!(kinds, expected);
    }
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
fn right_click_copies_selection_and_pastes_in_the_clicked_pane() {
    let mut fixture = Fixture::new(b"terminal output");
    fixture.settings.right_click_copy_or_paste = true;
    let selection = Selection {
        start: (0, 0),
        end: (0, 8),
    };
    fixture.panes[0].0.selection = Some(selection);
    let button = PointerButton::Secondary;
    for pressed in [true, false] {
        fixture.run(true, vec![click(button, LEFT, pressed, Modifiers::NONE)]);
    }
    assert!(!fixture.menu_open(0));
    assert!(!fixture.requested_paste);
    assert!(matches!(
        fixture.drain(0).as_slice(),
        [Intent::Copy { selection: copied, .. }] if copied.start == selection.start && copied.end == selection.end
    ));
    assert!(fixture.panes[0].0.selection.is_none());

    fixture.run(true, vec![Event::PointerMoved(RIGHT)]);
    for pressed in [true, false] {
        fixture.run(true, vec![click(button, RIGHT, pressed, Modifiers::NONE)]);
    }
    assert!(!fixture.requested_paste);
    assert!(!fixture.menu_open(1));
    fixture.run(true, Vec::new());
    assert!(fixture.drain(0).is_empty());
    assert!(matches!(
        fixture.drain(1).as_slice(),
        [Intent::PasteClipboard(None)]
    ));
}

#[test]
fn copy_on_select_pastes_with_a_selection_and_shift_keeps_the_menu() {
    let mut fixture = Fixture::new(b"terminal output");
    fixture.settings.copy_selection_on_select = true;
    fixture.panes[0].0.select_visible_from_menu(true);
    assert!(matches!(fixture.drain(0).as_slice(), [Intent::Copy { .. }]));
    assert!(fixture.panes[0].0.selection.is_some());

    let button = PointerButton::Secondary;
    for pressed in [true, false] {
        fixture.run(true, vec![click(button, LEFT, pressed, Modifiers::NONE)]);
    }
    assert!(!fixture.requested_paste);
    assert!(fixture.panes[0].0.selection.is_none());
    assert!(matches!(
        fixture.drain(0).as_slice(),
        [Intent::PasteClipboard(None)]
    ));

    for pressed in [true, false] {
        fixture.run(true, vec![click(button, LEFT, pressed, Modifiers::SHIFT)]);
    }
    assert!(fixture.menu_open(0));
    assert!(!fixture.requested_paste);
    assert!(fixture.drain(0).is_empty());
}

#[test]
fn right_click_clipboard_respects_mouse_reporting_and_the_press_origin() {
    let mut fixture = Fixture::new(b"\x1b[?1000h");
    fixture.settings.right_click_copy_or_paste = true;
    let button = PointerButton::Secondary;
    for (local_first, mods) in [(false, Modifiers::NONE), (true, Modifiers::ALT)] {
        fixture.settings.terminal_mouse_local_selection_priority = local_first;
        fixture.run(true, vec![click(button, LEFT, true, mods)]);
        fixture.run(true, vec![click(button, LEFT, false, Modifiers::NONE)]);
        assert!(!fixture.requested_paste);
        assert!(matches!(
            fixture.drain(0).as_slice(),
            [Intent::Mouse { .. }, Intent::Mouse { .. }]
        ));
    }
    fixture.run(true, vec![click(button, LEFT, true, Modifiers::NONE)]);
    fixture.run(
        true,
        vec![
            Event::PointerMoved(RIGHT),
            click(button, RIGHT, false, Modifiers::NONE),
        ],
    );
    assert!(!fixture.requested_paste);
    assert!(!fixture.menu_open(1));
    assert!(fixture.drain(0).is_empty());
    assert!(fixture.drain(1).is_empty());

    for pressed in [true, false] {
        fixture.run(true, vec![click(button, RIGHT, pressed, Modifiers::NONE)]);
    }
    assert!(!fixture.requested_paste);
    assert!(!fixture.menu_open(1));
    assert!(matches!(
        fixture.drain(1).as_slice(),
        [Intent::PasteClipboard(None)]
    ));
}

#[test]
fn terminal_output_preserves_selection_until_its_rows_change() {
    let mut fixture = Fixture::new(b"");
    let mut terminal = TerminalModel::new(40, 16, 100);
    terminal.process(b"select this text");
    fixture.frames[0].send_replace(Some(std::sync::Arc::new(snapshot_frame(2, &mut terminal))));
    fixture.run(true, vec![Event::PointerMoved(LINK)]);

    let button = PointerButton::Primary;
    let end = LINK + vec2(55.0, 0.0);
    fixture.run(true, vec![click(button, LINK, true, Modifiers::NONE)]);
    fixture.run(true, vec![Event::PointerMoved(end)]);
    fixture.run(true, vec![click(button, end, false, Modifiers::NONE)]);
    let selected = fixture.panes[0]
        .0
        .selection
        .expect("drag selected the first row");
    assert_eq!((selected.start.0, selected.end.0), (0, 0));

    terminal.process(b"\r\nnew output on a different row");
    fixture.frames[0].send_replace(Some(std::sync::Arc::new(snapshot_frame(3, &mut terminal))));
    fixture.run(true, vec![Event::Copy]);
    assert!(matches!(
        fixture.drain(0).as_slice(),
        [Intent::Copy { selection, .. }]
            if selection.start == selected.start && selection.end == selected.end
    ));
    assert!(fixture.panes[0].0.selection.is_some());

    terminal.process(b"\x1b[1;1Hoverwritten");
    let _skipped = snapshot_frame(4, &mut terminal);
    terminal.process(b"\x1b[3;1Hmore output");
    let latest = snapshot_frame(5, &mut terminal);
    assert!(!latest.terminal.dirty_rows.contains(&0));
    fixture.frames[0].send_replace(Some(std::sync::Arc::new(latest)));
    fixture.run(true, vec![Event::Copy]);
    assert!(fixture.panes[0].0.selection.is_none());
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

#[test]
fn click_sequence_requires_consecutive_local_primary_clicks_in_one_cell() {
    let mut fixture = Fixture::new(b"one two three");
    let view = &fixture.panes[0].0;
    let rect = fixture
        .ctx
        .read_response(view.input_id.unwrap())
        .unwrap()
        .rect;
    let cell_width = view.metrics.unwrap().cell_width() as f32 / fixture.ctx.pixels_per_point();
    let boundary = rect.left_top() + vec2(8.0 + cell_width, 10.0);
    let left = boundary - vec2(1.0, 0.0);
    let adjacent = boundary + vec2(1.0, 0.0);
    let cases = [
        (PointerButton::Primary, left, None),
        (PointerButton::Primary, adjacent, None),
        (PointerButton::Primary, adjacent, Some(false)),
        (PointerButton::Secondary, adjacent, None),
        (PointerButton::Primary, adjacent, None),
        (PointerButton::Primary, adjacent, Some(false)),
        (PointerButton::Primary, adjacent, Some(true)),
        (PointerButton::Primary, adjacent, None),
        (PointerButton::Primary, RIGHT, None),
        (PointerButton::Primary, adjacent, None),
    ];
    fixture.settings.right_click_copy_or_paste = true;
    for (button, pos, expected) in cases {
        fixture.run(
            true,
            vec![
                click(button, pos, true, Modifiers::NONE),
                click(button, pos, false, Modifiers::NONE),
            ],
        );
        let intents: Vec<_> = fixture
            .drain(0)
            .into_iter()
            .filter_map(|intent| match intent {
                Intent::Select { line, .. } => Some(line),
                _ => None,
            })
            .collect();
        assert_eq!(intents, expected.into_iter().collect::<Vec<_>>(), "{pos}");
        assert!(fixture.drain(1).is_empty());
    }
}

#[test]
fn drag_and_copy_event_both_write_clipboard_output() {
    let mut fixture = Fixture::new(b"select this text");
    fixture.settings.copy_selection_on_select = true;
    let button = PointerButton::Primary;
    let end = LINK + vec2(55.0, 0.0);
    fixture.run(true, vec![click(button, LINK, true, Modifiers::NONE)]);
    fixture.run(true, vec![Event::PointerMoved(end)]);
    fixture.time += 0.25;
    fixture.run(true, vec![click(button, end, false, Modifiers::NONE)]);
    for text in ["automatic", "shortcut"] {
        if text == "shortcut" {
            fixture.run_with_modifiers(true, Modifiers::COMMAND, vec![Event::Copy]);
        }
        let mut intents = fixture.drain(0).into_iter();
        let Some(Intent::Copy { reply, .. }) = intents.next() else {
            panic!("missing {text} copy request");
        };
        reply.send(text.to_owned()).unwrap();
        fixture.run(true, vec![]);
        assert_eq!(fixture.copied.as_deref(), Some(text));
    }
}

#[test]
fn quick_drag_preserves_clipboard_and_allows_explicit_copy() {
    let mut fixture = Fixture::new(b"select this text");
    fixture.settings.copy_selection_on_select = true;
    let button = PointerButton::Primary;
    let end = LINK + vec2(55.0, 0.0);
    fixture.run(true, vec![click(button, LINK, true, Modifiers::NONE)]);
    fixture.run(true, vec![Event::PointerMoved(end)]);
    fixture.run(true, vec![click(button, end, false, Modifiers::NONE)]);
    assert!(fixture.panes[0].0.selection.is_some());
    assert!(fixture.drain(0).is_empty());
    for text in ["", " \t\n", "  keep spacing  "] {
        fixture.run(true, vec![Event::Copy]);
        let Some(Intent::Copy { reply, .. }) = fixture.drain(0).into_iter().next() else {
            panic!("missing manual copy request");
        };
        reply.send(text.to_owned()).unwrap();
        fixture.run(true, vec![]);
        assert_eq!(
            fixture.copied.as_deref(),
            (!text.trim().is_empty()).then_some(text)
        );
    }
}
