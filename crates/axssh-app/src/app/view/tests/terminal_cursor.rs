use super::*;
use crate::app::panes::PanePlacement;
use crate::app::window_router::WindowTerminalPane;
use ax_ssh::terminal::{
    TerminalModel, TerminalMouseButton, TerminalMouseEvent, TerminalMouseEventKind,
    TerminalMouseModifiers,
};
use i_slint_core::cursor::MouseCursorInner;
use i_slint_core::input::{InternalKeyEvent, KeyEventType};
use i_slint_core::item_tree::{ItemRc, ParentItemTraversalMode};
use i_slint_core::items::{
    BasicBorderRectangle, BorderRectangle, BuiltInMouseCursor, Clip, ComplexText, KeyEvent,
    StyledTextItem, TextInput, Transform,
};
use i_slint_core::window::WindowInner;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;
use std::time::Duration;

fn window_pane(id: Uuid, terminal: &mut TerminalModel) -> WindowTerminalPane {
    WindowTerminalPane {
        placement: PanePlacement {
            tab_id: id,
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            focused: true,
        },
        snapshot: ActiveTabSnapshot {
            id: Some(id),
            kind: "terminal",
            connected: true,
            terminal: Some(terminal.snapshot()),
            ..Default::default()
        },
        closable: false,
    }
}

fn mount(harness: &LayoutTestHarness, detached: bool, id: Uuid, terminal: &mut TerminalModel) {
    let ui = &harness.ui;
    apply_settings_to_component(ui, &AppSettings::default());
    ui.set_detached_window(detached);
    ui.set_active_tab_kind("terminal".into());
    ui.set_active_tab_id(id.to_string().into());
    apply_terminal_panes(ui, vec![window_pane(id, terminal)], vec![]);
    ui.show().expect("terminal cursor window");
    harness.window.set_size(slint::PhysicalSize::new(900, 600));
    harness.settle();
}

#[test]
fn osc22_pointer_only_snapshot_updates_the_terminal_pane() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let id = Uuid::from_u128(22);
            let mut terminal = TerminalModel::new(20, 4, 10);
            mount(&harness, detached, id, &mut terminal);
            let pane = || ui.get_terminal_panes().row_data(0).unwrap().terminal;
            let initial = pane();
            assert_eq!(
                initial.pointer_shape,
                MouseCursorInner::BuiltIn(BuiltInMouseCursor::Text)
            );
            terminal.process(b"\x1b]22;crosshair\x07");
            let update = window_pane(id, &mut terminal);
            assert!(
                update
                    .snapshot
                    .terminal
                    .as_ref()
                    .unwrap()
                    .dirty_rows
                    .is_empty()
            );
            apply_terminal_panes(ui, vec![update], vec![]);
            let changed = pane();
            assert_eq!(
                changed.pointer_shape,
                MouseCursorInner::BuiltIn(BuiltInMouseCursor::Crosshair)
            );
            assert_eq!(changed.render_lines, initial.render_lines);
        })
        .join()
        .expect("OSC 22 view thread");
    }
}

#[test]
fn local_selection_alt_override_reports_an_unmodified_mouse_gesture() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let id = Uuid::from_u128(46);
            let color = slint::Color::from_rgb_u8(0x12, 0x78, 0x9a);
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"\x1b]12;#12789a\x07\x1b[?12l\x1b[?1002h\x1b[?1006h");
            mount(&harness, detached, id, &mut terminal);
            let cursor = cursor_item(&harness, color);
            let geometry = cursor.geometry();
            let origin = cursor.map_to_window(geometry.origin);
            let point = |column: f32| {
                slint::LogicalPosition::new(
                    origin.x + (column + 0.25) * geometry.size.width,
                    origin.y + geometry.size.height / 2.0,
                )
            };
            let reports = Rc::new(RefCell::new(Vec::new()));
            let captured = reports.clone();
            ui.on_terminal_pointer_input(move |_, event| {
                if event.button == 0 {
                    captured.borrow_mut().push(event);
                }
            });

            let ordinary_drag = b"\x1b[<0;1;1M\x1b[<32;2;1M\x1b[<0;2;1m";
            let alt_drag = b"\x1b[<8;1;1M\x1b[<40;2;1M\x1b[<8;2;1m";
            for (local_priority, alt, expected) in [
                (false, false, ordinary_drag.as_slice()),
                (false, true, alt_drag.as_slice()),
                (true, true, ordinary_drag.as_slice()),
                (true, false, b"".as_slice()),
            ] {
                ui.set_terminal_mouse_local_selection_priority(local_priority);
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                let window = ui.window();
                if alt {
                    window.dispatch_event(WindowEvent::KeyPressed {
                        text: Key::Alt.into(),
                    });
                }
                window.dispatch_event(WindowEvent::PointerPressed {
                    position: point(0.0),
                    button: PointerEventButton::Left,
                });
                window.dispatch_event(WindowEvent::PointerMoved {
                    position: point(1.0),
                });
                window.dispatch_event(WindowEvent::PointerReleased {
                    position: point(1.0),
                    button: PointerEventButton::Left,
                });
                if alt {
                    window.dispatch_event(WindowEvent::KeyReleased {
                        text: Key::Alt.into(),
                    });
                }
                let mut bytes = Vec::new();
                for event in reports.borrow_mut().drain(..) {
                    let kind = match event.kind {
                        0 => TerminalMouseEventKind::Press,
                        1 => TerminalMouseEventKind::Release,
                        2 => TerminalMouseEventKind::Motion,
                        _ => panic!("unexpected mouse event kind {}", event.kind),
                    };
                    bytes.extend(
                        terminal
                            .encode_mouse_event(TerminalMouseEvent {
                                kind,
                                button: TerminalMouseButton::Left,
                                row: event.row as usize,
                                column: event.column as usize,
                                modifiers: TerminalMouseModifiers {
                                    shift: event.shift,
                                    alt: event.alt,
                                    control: event.control,
                                },
                            })
                            .expect("SGR mouse report"),
                    );
                }
                assert_eq!(
                    bytes, expected,
                    "local priority {local_priority}, Alt {alt}"
                );
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("terminal mouse reporting test thread");
    }
}

#[test]
fn recognized_terminal_targets_require_the_primary_modifier() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            use crate::app::{MAIN_WINDOW_ID, terminal_bridge, window_router::WindowRouter};
            use ax_ssh::config::{ConfigStore, SessionStore};

            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let color = slint::Color::from_rgb_u8(0x12, 0x78, 0x9a);
            let mut app = crate::app::AppState::new(
                ConfigStore::new(
                    std::env::temp_dir().join(format!("axssh-links-{}.json", Uuid::new_v4())),
                ),
                SessionStore::default(),
            );
            let id = app.open_local_shell_tab();
            let tab = app.terminal_mut(id).unwrap();
            tab.connected = true;
            let terminal = tab.terminal.as_mut().unwrap();
            terminal.process(
                b"https://example.test/\x1b[H\x1b]12;#12789a\x07\x1b[?12l\x1b[?1000h\x1b[?1006h",
            );
            mount(&harness, detached, id, terminal);
            let router = WindowRouter::new(ui.as_weak());
            assert!(router.activate_tab(MAIN_WINDOW_ID, id, &mut app));
            // The current-thread runtime stays idle so URL handler tasks are never run.
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            terminal_bridge::wire_terminal(
                ui,
                Arc::new(std::sync::Mutex::new(app)),
                runtime.handle().clone(),
                Arc::new(std::sync::Mutex::new(font_bridge::FontRegistry::new())),
                Arc::default(),
                router,
                MAIN_WINDOW_ID,
            );
            let cursor = cursor_item(&harness, color);
            let geometry = cursor.geometry();
            let origin = cursor.map_to_window(geometry.origin);
            let point = slint::LogicalPosition::new(
                origin.x + geometry.size.width / 4.0,
                origin.y + geometry.size.height / 2.0,
            );
            let target_previews = Rc::new(Cell::new(0));
            let previews = target_previews.clone();
            ui.on_terminal_target_at_cell(move |_, _, _, control, _| {
                if control {
                    previews.set(previews.get() + 1);
                }
                TerminalTargetHighlight::default()
            });
            let pointer_inputs = Rc::new(RefCell::new(Vec::new()));
            let inputs = pointer_inputs.clone();
            ui.on_terminal_pointer_input(move |_, event| inputs.borrow_mut().push(event));

            ui.window().dispatch_event(WindowEvent::PointerPressed {
                position: point,
                button: PointerEventButton::Left,
            });
            ui.window().dispatch_event(WindowEvent::PointerReleased {
                position: point,
                button: PointerEventButton::Left,
            });
            assert_eq!(
                pointer_inputs
                    .borrow_mut()
                    .drain(..)
                    .filter(|event| event.button == 0 && event.kind != 2)
                    .map(|event| event.kind)
                    .collect::<Vec<_>>(),
                [0, 1]
            );

            ui.window().dispatch_event(WindowEvent::KeyPressed {
                text: Key::Control.into(),
            });
            assert_eq!(target_previews.get(), 1);
            let next_point = slint::LogicalPosition::new(point.x + geometry.size.width, point.y);
            ui.window().dispatch_event(WindowEvent::PointerMoved {
                position: next_point,
            });
            assert_eq!(target_previews.get(), 2);
            ui.window().dispatch_event(WindowEvent::PointerPressed {
                position: next_point,
                button: PointerEventButton::Left,
            });
            ui.window().dispatch_event(WindowEvent::PointerReleased {
                position: next_point,
                button: PointerEventButton::Left,
            });
            ui.window().dispatch_event(WindowEvent::KeyReleased {
                text: Key::Control.into(),
            });

            assert!(pointer_inputs.borrow().iter().all(|event| event.kind == 2));
            ui.hide().unwrap();
        })
        .join()
        .expect("terminal target routing test thread");
    }
}

#[test]
fn terminal_click_selection_survives_crossing_the_cell_midpoint() {
    assert_terminal_click_selection(false);
}

#[test]
fn shift_terminal_click_selection_bypasses_targets_and_mouse_reporting() {
    assert_terminal_click_selection(true);
}

fn assert_terminal_click_selection(shift: bool) {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let id = Uuid::from_u128(48);
            let color = slint::Color::from_rgb_u8(0x12, 0x78, 0x9a);
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"hello world\x1b]12;#12789a\x07\x1b[?12l\x1b[1;3H");
            if shift {
                terminal.process(b"\x1b[?1000h\x1b[?1006h");
            }
            mount(&harness, detached, id, &mut terminal);
            ui.set_copy_selection_on_select(true);
            apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
            harness.settle();

            let cursor = cursor_item(&harness, color);
            let geometry = cursor.geometry();
            let origin = cursor.map_to_window(geometry.origin);
            let point = |fraction: f32| {
                slint::LogicalPosition::new(
                    origin.x + geometry.size.width * fraction,
                    origin.y + geometry.size.height / 2.0,
                )
            };

            let target_clicks = Rc::new(Cell::new(0));
            let clicked = target_clicks.clone();
            ui.on_activate_terminal_target(move |_, _, _, _, _| {
                clicked.set(clicked.get() + 1);
                shift
            });
            let pointer_reports = Rc::new(Cell::new(0));
            let reports = pointer_reports.clone();
            ui.on_terminal_pointer_input(move |_, _| reports.set(reports.get() + 1));

            let selection = |row, column, focus_column| {
                assert_eq!((row, column), (0, 2));
                TerminalSemanticSelection {
                    active: true,
                    anchor_row: 0,
                    anchor_column: 0,
                    focus_row: 0,
                    focus_column,
                }
            };
            ui.on_terminal_semantic_selection_range(move |_, row, column| {
                selection(row, column, 4)
            });
            ui.on_terminal_line_selection_range(move |_, row, column| selection(row, column, 10));
            ui.on_terminal_selection_text(
                move |_, first_row, first_column, last_row, last_column| {
                    terminal
                        .selection_text(
                            first_row as usize,
                            first_column as usize,
                            last_row as usize,
                            last_column as usize,
                        )
                        .into()
                },
            );
            let clipboard = Rc::new(RefCell::new(Vec::new()));
            let copied = clipboard.clone();
            ui.on_write_clipboard(move |text| copied.borrow_mut().push(text));

            if shift {
                ui.window().dispatch_event(WindowEvent::KeyPressed {
                    text: Key::Shift.into(),
                });
            }
            let click = |fraction| {
                let position = point(fraction);
                ui.window()
                    .dispatch_event(WindowEvent::PointerMoved { position });
                ui.window().dispatch_event(WindowEvent::PointerPressed {
                    position,
                    button: PointerEventButton::Left,
                });
                ui.window().dispatch_event(WindowEvent::PointerReleased {
                    position,
                    button: PointerEventButton::Left,
                });
            };
            click(0.4);
            assert!(clipboard.borrow().is_empty());
            click(if shift { 0.4 } else { 0.6 });
            assert_eq!(*clipboard.borrow(), [slint::SharedString::from("hello")]);
            click(0.4);
            assert_eq!(
                *clipboard.borrow(),
                ["hello", "hello world"].map(slint::SharedString::from)
            );
            assert_eq!(pointer_reports.get(), 0);
            assert_eq!(target_clicks.get(), if shift { 0 } else { 3 });
            ui.hide().unwrap();
        })
        .join()
        .expect("terminal double- and triple-click selection");
    }
}

#[test]
fn bidi_terminal_pointer_and_selection_use_logical_columns() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let color = slint::Color::from_rgb_u8(0x12, 0x78, 0x9a);
            let id = Uuid::from_u128(45);
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process("abc אבג 123".as_bytes());
            terminal.process(b"\x1b]12;#12789a\x07\x1b[?12l\x1b[?1000h\x1b[1;5H");
            mount(&harness, detached, id, &mut terminal);
            let view = ui.get_terminal_panes().row_data(0).unwrap().terminal;
            assert_eq!(view.cursor_state.row_data(0).unwrap().column, 10);
            let cursor = cursor_item(&harness, color);
            let geometry = cursor.geometry();
            let origin = cursor.map_to_window(geometry.origin);
            let width = geometry.size.width;
            let point = |column: f32| {
                slint::LogicalPosition::new(
                    origin.x + (column - 10.0) * width,
                    origin.y + geometry.size.height / 2.0,
                )
            };

            let reports = Rc::new(RefCell::new(Vec::new()));
            let captured = reports.clone();
            ui.on_terminal_pointer_input(move |_, event| captured.borrow_mut().push(event));
            let left = slint::platform::PointerEventButton::Left;
            ui.window().dispatch_event(WindowEvent::PointerPressed {
                position: point(8.25),
                button: left,
            });
            ui.window().dispatch_event(WindowEvent::PointerReleased {
                position: point(8.25),
                button: left,
            });
            assert!(reports.borrow().iter().any(|event| {
                event.kind == 0
                    && event.row == 0
                    && event.column == 6
                    && (event.x - width * 6.25).abs() < 0.1
            }));

            terminal.process(b"\x1b[?1000l");
            ui.set_copy_selection_on_select(true);
            apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
            harness.settle();
            ui.on_terminal_selection_text(
                move |_, first_row, first_column, last_row, last_column| {
                    terminal
                        .selection_text(
                            first_row as usize,
                            first_column as usize,
                            last_row as usize,
                            last_column as usize,
                        )
                        .into()
                },
            );
            let clipboard = Rc::new(RefCell::new(Vec::new()));
            let captured = clipboard.clone();
            ui.on_write_clipboard(move |text| captured.borrow_mut().push(text));
            ui.window().dispatch_event(WindowEvent::PointerPressed {
                position: point(2.25),
                button: left,
            });
            ui.window().dispatch_event(WindowEvent::PointerMoved {
                position: point(10.25),
            });
            ui.window().dispatch_event(WindowEvent::PointerReleased {
                position: point(10.25),
                button: left,
            });
            assert_eq!(
                clipboard.borrow().last().map(|text| text.as_str()),
                Some("c א")
            );
            ui.hide().unwrap();
        })
        .join()
        .expect("Bidi cursor, mouse, and selection geometry");
    }
}

#[test]
fn line_size_keeps_cursor_pointer_and_transforms_aligned_in_both_windows_and_modes() {
    for detached in [false, true] {
        for compact in [false, true] {
            std::thread::spawn(move || {
                let harness = LayoutTestHarness::new();
                let ui = &harness.ui;
                let id = Uuid::from_u128(43);
                let color = slint::Color::from_rgb_u8(0x12, 0x78, 0x9a);
                let mut terminal = TerminalModel::new(80, 24, 10);
                terminal.process(b"\x1b]12;#12789a\x07\x1b[?12l\x1b[?1000h\x1b[1;3HX\x1b[1;3H");
                mount(&harness, detached, id, &mut terminal);
                ui.set_terminal_compact_rendering(compact);
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                let cursor = cursor_item(&harness, color);
                let normal_width = cursor.geometry().size.width;
                let normal_position = cursor.map_to_window(cursor.geometry().origin);
                let lines = ui
                    .get_terminal_panes()
                    .row_data(0)
                    .unwrap()
                    .terminal
                    .render_lines;
                let runs = lines.row_data(0).unwrap().runs;
                for (sequence, mode) in [(b"\x1b#6".as_slice(), 1), (b"\x1b#3", 2), (b"\x1b#4", 3)]
                {
                    terminal.process(sequence);
                    apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                    harness.settle();
                    let view = ui.get_terminal_panes().row_data(0).unwrap().terminal;
                    assert_eq!(view.render_lines, lines);
                    assert_eq!(lines.row_data(0).unwrap().runs, runs);
                    assert_eq!(lines.row_data(0).unwrap().line_size, mode);
                    let cursor = cursor_item(&harness, color);
                    let position = cursor.map_to_window(cursor.geometry().origin);
                    assert!((cursor.geometry().size.width - normal_width * 2.0).abs() < 0.1);
                    assert!((position.x - normal_position.x - normal_width * 2.0).abs() < 0.1);
                    assert!((position.y - normal_position.y).abs() < 0.1);
                    let has_transform =
                        ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
                            .visit_descendants(|item| {
                                let Some(transform) = item.downcast::<Transform>() else {
                                    return ControlFlow::Continue(());
                                };
                                let transform = transform.as_pin_ref();
                                let x = Transform::FIELD_OFFSETS
                                    .transform_scale_x()
                                    .apply_pin(transform)
                                    .get();
                                let y = Transform::FIELD_OFFSETS
                                    .transform_scale_y()
                                    .apply_pin(transform)
                                    .get();
                                if x == 2.0 && y == if mode == 1 { 1.0 } else { 2.0 } {
                                    ControlFlow::Break(())
                                } else {
                                    ControlFlow::Continue(())
                                }
                            })
                            .is_some();
                    assert!(
                        has_transform,
                        "line mode {mode} must transform glyph geometry"
                    );
                    let inputs = Rc::new(RefCell::new(Vec::new()));
                    let captured = inputs.clone();
                    ui.on_terminal_pointer_input(move |_, event| captured.borrow_mut().push(event));
                    let point = slint::LogicalPosition::new(
                        position.x + cursor.geometry().size.width / 2.0,
                        position.y + cursor.geometry().size.height / 2.0,
                    );
                    ui.window()
                        .dispatch_event(WindowEvent::PointerMoved { position: point });
                    ui.window().dispatch_event(WindowEvent::PointerPressed {
                        position: point,
                        button: slint::platform::PointerEventButton::Left,
                    });
                    ui.window().dispatch_event(WindowEvent::PointerReleased {
                        position: point,
                        button: slint::platform::PointerEventButton::Left,
                    });
                    assert!(
                        inputs
                            .borrow()
                            .iter()
                            .any(|event| event.row == 0 && event.column == 2)
                    );
                    preedit(ui, "拼");
                    harness.settle();
                    assert!(visible_text(ui, "拼"));
                    preedit(ui, "");
                }
                terminal.process(b"\x1b#5");
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                assert!(
                    (cursor_item(&harness, color).geometry().size.width - normal_width).abs() < 0.1
                );
                assert_eq!(terminal.selection_text(0, 2, 0, 2), "X");
                ui.hide().unwrap();
            })
            .join()
            .expect("DEC line size geometry regression");
        }
    }
}

#[test]
fn fixed_columns_keep_last_cell_cursor_visible_in_both_windows_and_render_modes() {
    for detached in [false, true] {
        for compact in [false, true] {
            std::thread::spawn(move || {
                let harness = LayoutTestHarness::new();
                let ui = &harness.ui;
                let id = Uuid::from_u128(42);
                let mut terminal = TerminalModel::new(96, 24, 10);
                terminal.process(b"\x1b[?3h\x1b[?12l\x1b[?1000h\x1b[1;132HX");
                mount(&harness, detached, id, &mut terminal);
                ui.set_terminal_compact_rendering(compact);
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                let view = ui.get_terminal_panes().row_data(0).unwrap().terminal;
                assert_eq!((view.content_columns, view.fixed_columns), (132, 132));
                assert_eq!(view.cursor_state.row_data(0).unwrap().column, 131);
                let cursor = cursor_item(&harness, slint::Color::from_rgb_u8(0xcc, 0xcc, 0xcc));
                let right_position = cursor.map_to_window(cursor.geometry().origin);
                assert!(
                    right_position.x > 0.0
                        && right_position.x + cursor.geometry().size.width <= 900.0,
                    "{right_position:?}"
                );
                assert_eq!(terminal.selection_text(0, 131, 0, 131), "X");
                let pointer_inputs = Rc::new(RefCell::new(Vec::new()));
                let captured = pointer_inputs.clone();
                ui.on_terminal_pointer_input(move |_, event| captured.borrow_mut().push(event));
                let position = slint::LogicalPosition::new(
                    right_position.x + cursor.geometry().size.width / 2.0,
                    right_position.y + cursor.geometry().size.height / 2.0,
                );
                ui.window()
                    .dispatch_event(WindowEvent::PointerMoved { position });
                ui.window().dispatch_event(WindowEvent::PointerPressed {
                    position,
                    button: slint::platform::PointerEventButton::Left,
                });
                ui.window().dispatch_event(WindowEvent::PointerReleased {
                    position,
                    button: slint::platform::PointerEventButton::Left,
                });
                assert!(
                    pointer_inputs
                        .borrow()
                        .iter()
                        .any(|event| event.column == 131 && event.row == 0),
                    "scrolled pointer must use page coordinates"
                );

                terminal.process(b"\rY");
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                let left_cursor =
                    cursor_item(&harness, slint::Color::from_rgb_u8(0xcc, 0xcc, 0xcc));
                let left_position = left_cursor.map_to_window(left_cursor.geometry().origin);
                assert!(left_position.x < right_position.x);
                terminal.process(b"\x1b[?25l\x1b[1;132H");
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                preedit(ui, "拼");
                harness.settle();
                let focused = WindowInner::from_pub(ui.window())
                    .focus_item
                    .borrow()
                    .upgrade()
                    .expect("terminal input focus");
                assert!(focused.downcast::<TextInput>().is_some());
                let ime_position = focused.map_to_window(focused.geometry().origin);
                assert!(ime_position.x > 0.0 && ime_position.x < 900.0);
                assert!(visible_text(ui, "拼"));
                preedit(ui, "");
                terminal.process(b"\x1b[?25h");
                terminal.process(b"\x1b[?3l\x1b[1;80HZ");
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                let view = ui.get_terminal_panes().row_data(0).unwrap().terminal;
                assert_eq!((view.content_columns, view.fixed_columns), (80, 80));
                terminal.process(b"\x1bc");
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                assert_eq!(
                    ui.get_terminal_panes()
                        .row_data(0)
                        .unwrap()
                        .terminal
                        .fixed_columns,
                    0
                );
                ui.hide().unwrap();
            })
            .join()
            .expect("fixed column geometry regression");
        }
    }
}

#[test]
fn text_blink_ticks_without_replacing_models_or_hiding_backgrounds_and_copy() {
    for detached in [false, true] {
        for compact in [false, true] {
            std::thread::spawn(move || {
                let harness = LayoutTestHarness::new();
                let ui = &harness.ui;
                let id = Uuid::from_u128(20);
                let mut terminal = TerminalModel::new(80, 24, 10);
                terminal.process(b"\x1b[41;4;5mslow\x1b[6mfast\x1b[25msteady\x1b[0m\x1b[?25l");
                mount(&harness, detached, id, &mut terminal);
                ui.set_terminal_compact_rendering(compact);
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();

                let panes = ui.get_terminal_panes();
                let view = panes.row_data(0).unwrap().terminal;
                let lines = view.render_lines.clone();
                let line = lines.row_data(0).unwrap();
                let original_runs = line.runs.clone();
                let original_backgrounds = line.backgrounds.clone();
                let count_visible = |expected: &str| {
                    let mut count = 0;
                    ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
                        .visit_descendants(|item| {
                            if item.is_visible()
                                && let Some(text) = item.downcast::<ComplexText>()
                                && ComplexText::FIELD_OFFSETS
                                    .text()
                                    .apply_pin(text.as_pin_ref())
                                    .get()
                                    .trim_end()
                                    == expected
                            {
                                count += 1;
                            }
                            ControlFlow::<()>::Continue(())
                        });
                    count
                };
                let mut phases = Vec::new();
                for _ in 0..8 {
                    harness
                        .time
                        .set(harness.time.get() + Duration::from_millis(250));
                    slint::platform::update_timers_and_animations();
                    phases.push((count_visible("slow"), count_visible("fast")));
                    assert_eq!(count_visible("steady"), 1);
                }
                assert!(phases.iter().any(|&(slow, _)| slow == 0), "{phases:?}");
                assert!(phases.iter().any(|&(slow, _)| slow == 1), "{phases:?}");
                for pair in phases.windows(2) {
                    assert_ne!(pair[0].1, pair[1].1, "rapid blink switches every tick");
                }
                assert_eq!(phases.iter().filter(|phase| phase.0 == 1).count(), 4);
                let updated = ui.get_terminal_panes().row_data(0).unwrap().terminal;
                assert_eq!(updated.render_lines, lines);
                let updated_line = updated.render_lines.row_data(0).unwrap();
                assert_eq!(updated_line.runs, original_runs);
                assert_eq!(updated_line.backgrounds, original_backgrounds);
                assert_eq!(updated_line.backgrounds.row_count(), 1);
                assert_eq!(updated_line.backgrounds.row_data(0).unwrap().cells, 14);
                assert_eq!(terminal.selection_text(0, 0, 0, 13), "slowfaststeady");

                let mut disconnected = window_pane(id, &mut terminal);
                disconnected.snapshot.connected = false;
                apply_terminal_panes(ui, vec![disconnected], vec![]);
                harness.settle();
                for _ in 0..4 {
                    harness
                        .time
                        .set(harness.time.get() + Duration::from_millis(500));
                    slint::platform::update_timers_and_animations();
                    assert_eq!((count_visible("slow"), count_visible("fast")), (1, 1));
                }
                ui.hide().unwrap();
            })
            .join()
            .expect("text blink lifecycle regression");
        }
    }
}

#[test]
fn screen_reverse_and_soft_reset_refresh_both_windows_with_stable_models() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let id = Uuid::from_u128(30);
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"plain\x1b[?25l");
            mount(&harness, detached, id, &mut terminal);
            terminal.set_query_palette(super::super::terminal::terminal_query_palette(ui));
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                terminal.process(b"\x1b[?5l\x1b[?25l");
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                let panes = ui.get_terminal_panes();
                let before = panes.row_data(0).unwrap().terminal;
                let rows = before.render_lines.clone();
                let runs = rows.row_data(0).unwrap().runs;
                terminal.process(b"\x1b[?5h\x1b[!p");
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                let after = ui.get_terminal_panes().row_data(0).unwrap().terminal;
                assert_eq!(after.background, before.foreground);
                assert_eq!(after.foreground, before.background);
                assert!(after.cursor_state.row_data(0).unwrap().visible);
                assert_eq!(after.render_lines, rows);
                assert_eq!(after.render_lines.row_data(0).unwrap().runs, runs);
                assert_eq!(runs.row_data(0).unwrap().foreground, before.background);
                assert_eq!(terminal.selection_text(0, 0, 0, 4), "plain");
                terminal.process(b"\x1b[?5l");
                apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                harness.settle();
                assert_eq!(
                    ui.get_terminal_panes()
                        .row_data(0)
                        .unwrap()
                        .terminal
                        .background,
                    before.background
                );
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("screen mode refresh regression");
    }
}

fn cursor_item(harness: &LayoutTestHarness, color: slint::Color) -> ItemRc {
    let expected = slint::Brush::SolidColor(color);
    ItemRc::new_root(WindowInner::from_pub(harness.ui.window()).component())
        .visit_descendants(|item| {
            let border = if let Some(rect) = item.downcast::<BasicBorderRectangle>() {
                BasicBorderRectangle::FIELD_OFFSETS
                    .border_color()
                    .apply_pin(rect.as_pin_ref())
                    .get()
            } else if let Some(rect) = item.downcast::<BorderRectangle>() {
                BorderRectangle::FIELD_OFFSETS
                    .border_color()
                    .apply_pin(rect.as_pin_ref())
                    .get()
            } else {
                return ControlFlow::Continue(());
            };
            if border == expected {
                ControlFlow::Break(item.clone())
            } else {
                ControlFlow::Continue(())
            }
        })
        .expect("cursor with protocol-selected color")
}

#[test]
fn block_cursor_clips_the_joined_text_at_the_visual_cell() {
    for (detached, incremental) in [(false, false), (false, true), (true, false), (true, true)] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let id = Uuid::from_u128(46);
            let color = slint::Color::from_rgb_u8(0x12, 0x78, 0x9a);
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"\x1b]12;#12789a\x07\x1b[2 q");
            terminal.process("a \x1b[1;3;31mس\x1b[32mلا\x1b[34mم\x1b[0m\r\n".as_bytes());
            terminal.process("\x1b#6b \x1b[31mક\x1b[32mર્\x1b[34mમ\x1b[0m".as_bytes());
            terminal.process(b"\x1b[1;4H");
            mount(&harness, detached, id, &mut terminal);

            let publish = |terminal: &mut TerminalModel| {
                let pane = window_pane(id, terminal);
                if incremental {
                    assert_eq!(apply_terminal_pane_updates(ui, vec![pane]), 1);
                } else {
                    apply_terminal_panes(ui, vec![pane], vec![]);
                }
                harness.settle();
            };
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                publish(&mut terminal);
                let cursor = cursor_item(&harness, color);
                let view = ui.get_terminal_panes().row_data(0).unwrap().terminal;
                let original = view.render_lines.row_data(0).unwrap().shaped_runs;
                let cursor_text = || {
                    cursor.visit_descendants(|item| {
                        if item.is_visible() && item.downcast::<StyledTextItem>().is_some() {
                            ControlFlow::Break(item.clone())
                        } else {
                            ControlFlow::Continue(())
                        }
                    })
                };

                for (command, row, column, markup) in [
                    (b"\x1b[1;4H", 0, 4, "***سلام***"),
                    (b"\x1b[1;5H", 0, 3, "***سلام***"),
                    (b"\x1b[2;3H", 1, 2, "કર્મ"),
                ] {
                    terminal.process(command);
                    publish(&mut terminal);
                    let state = view.cursor_state.row_data(0).unwrap();
                    assert_eq!((state.row, state.column, state.cells), (row, column, 1));
                    let item = cursor_text().unwrap_or_else(|| {
                        panic!("expected joined text at row {row}, column {column}")
                    });
                    let styled = item.downcast::<StyledTextItem>().unwrap();
                    assert_eq!(
                        StyledTextItem::FIELD_OFFSETS
                            .text()
                            .apply_pin(styled.as_pin_ref())
                            .get(),
                        slint::StyledText::from_markdown(markup).unwrap()
                    );
                    let mut ancestor = item.parent_item(ParentItemTraversalMode::StopAtPopups);
                    assert!(
                        std::iter::from_fn(|| {
                            let item = ancestor.take()?;
                            ancestor = item.parent_item(ParentItemTraversalMode::StopAtPopups);
                            Some(item)
                        })
                        .take_while(|item| *item != cursor)
                        .any(|item| {
                            item.downcast::<Clip>().is_some_and(|clip| {
                                Clip::FIELD_OFFSETS
                                    .clip()
                                    .apply_pin(clip.as_pin_ref())
                                    .get()
                                    && item.geometry().size == cursor.geometry().size
                            })
                        })
                    );
                    let line = view.render_lines.row_data(row as usize).unwrap();
                    let expected = line.shaped_runs.row_data(0).unwrap().text;
                    let body = ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
                        .visit_descendants(|item| {
                            if item.is_visible()
                                && let Some(styled) = item.downcast::<StyledTextItem>()
                                && StyledTextItem::FIELD_OFFSETS
                                    .text()
                                    .apply_pin(styled.as_pin_ref())
                                    .get()
                                    == expected
                            {
                                ControlFlow::Break(item.clone())
                            } else {
                                ControlFlow::Continue(())
                            }
                        })
                        .expect("colored text in the terminal row");
                    let paint_origin = item.map_to_window(item.geometry().origin);
                    let body_origin = body.map_to_window(body.geometry().origin);
                    assert!(
                        (paint_origin.x - body_origin.x).abs() < 0.1
                            && (paint_origin.y - body_origin.y).abs() < 0.1,
                        "cursor text at {paint_origin:?}, expected row text origin {body_origin:?}"
                    );
                }

                terminal.process(b"\x1b[1;1H");
                publish(&mut terminal);
                assert_eq!(view.render_lines.row_data(0).unwrap().shaped_runs, original);
                assert!(cursor_text().is_none());
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("block cursor preserves complex text shaping");
    }
}

#[test]
fn cursor_only_protocol_updates_reach_the_grid_without_replacing_models_or_focus() {
    for (detached, incremental) in [(false, false), (false, true), (true, false), (true, true)] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let id = Uuid::from_u128(1);
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"\x1b]12;#123456\x07\x1b[2 q");
            mount(&harness, detached, id, &mut terminal);
            let publish = |terminal: &mut TerminalModel| {
                let pane = window_pane(id, terminal);
                if incremental {
                    assert_eq!(apply_terminal_pane_updates(ui, vec![pane]), 1);
                } else {
                    apply_terminal_panes(ui, vec![pane], vec![]);
                }
                harness.settle();
            };
            let before = ui.get_terminal_panes().row_data(0).expect("pane");
            let focused = WindowInner::from_pub(ui.window())
                .focus_item
                .borrow()
                .upgrade();
            let cursor = cursor_item(&harness, slint::Color::from_rgb_u8(0x12, 0x34, 0x56));
            let block = cursor.geometry().size;
            let origin = cursor.geometry().origin;
            assert!(cursor.is_visible());

            terminal.process(b"\x1b[4 q");
            publish(&mut terminal);
            assert!(
                cursor.geometry().size.height < block.height / 2.0,
                "underline height"
            );

            terminal.process(b"\x1b[6 q");
            publish(&mut terminal);
            assert!(
                cursor.geometry().size.width < block.width / 2.0,
                "beam width"
            );
            assert_eq!(cursor.geometry().size.height, block.height);

            terminal.process(b"\x1b]12;#654321\x07");
            publish(&mut terminal);
            let recolored = cursor_item(&harness, slint::Color::from_rgb_u8(0x65, 0x43, 0x21));
            assert_eq!(cursor, recolored, "cursor item identity stays stable");

            terminal.process(b"\x1b[?12h");
            publish(&mut terminal);
            let visibility = cursor.is_visible();
            harness
                .time
                .set(harness.time.get() + Duration::from_millis(540));
            slint::platform::update_timers_and_animations();
            assert_ne!(
                cursor.is_visible(),
                visibility,
                "protocol blink request reaches timer"
            );
            terminal.process(b"\x1b[?12l");
            publish(&mut terminal);
            assert!(
                cursor.is_visible(),
                "steady cursor is visible at either old blink phase"
            );

            terminal.process(b"\x1b[?25l");
            publish(&mut terminal);
            assert!(!cursor.is_visible(), "protocol hides the same cursor item");

            terminal.process("\x1b[?25h\x1b[3;5H中\x1b[3;5H\x1b[2 q".as_bytes());
            publish(&mut terminal);
            assert!(cursor.is_visible());
            assert!(cursor.geometry().origin.x > origin.x);
            assert!(cursor.geometry().origin.y > origin.y);
            assert_eq!(cursor.geometry().size.width, block.width * 2.0);
            let current = ui.get_terminal_panes().row_data(0).expect("pane");
            assert_eq!(current.terminal.cursor_state.row_count(), 1);
            let state = current.terminal.cursor_state.row_data(0).expect("cursor");
            assert_eq!((state.row, state.column, state.cells), (2, 4, 2));
            assert_eq!(state.text.as_str(), "中");

            let after = ui.get_terminal_panes().row_data(0).expect("pane");
            assert_eq!(before.terminal.cursor_state, after.terminal.cursor_state);
            assert_eq!(before.terminal.render_lines, after.terminal.render_lines);
            assert_eq!(
                focused,
                WindowInner::from_pub(ui.window())
                    .focus_item
                    .borrow()
                    .upgrade()
            );
            ui.hide().expect("hide cursor window");
        })
        .join()
        .expect("cursor protocol update regression");
    }
}

#[test]
fn disabling_cursor_blink_keeps_the_protocol_cursor_steady() {
    std::thread::spawn(|| {
        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        let id = Uuid::from_u128(2);
        let mut terminal = TerminalModel::new(80, 24, 10);
        terminal.process(b"\x1b[?12hinput");
        mount(&harness, false, id, &mut terminal);
        let cursor = cursor_item(&harness, slint::Color::from_rgb_u8(0xcc, 0xcc, 0xcc));
        assert!(cursor.is_visible());

        ui.set_terminal_cursor_blink(false);
        harness.settle();
        let visible = cursor.is_visible();
        harness
            .time
            .set(harness.time.get() + Duration::from_millis(1_060));
        slint::platform::update_timers_and_animations();

        assert!(visible, "disabling blink must not hide the protocol cursor");
        assert_eq!(cursor.is_visible(), visible);
        ui.hide().expect("hide steady cursor window");
    })
    .join()
    .expect("steady cursor setting regression");
}

fn visible_text(ui: &AppWindow, expected: &str) -> bool {
    ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
        .visit_descendants(|item| {
            if item.is_visible()
                && let Some(text) = item.downcast::<ComplexText>()
                && ComplexText::FIELD_OFFSETS
                    .text()
                    .apply_pin(text.as_pin_ref())
                    .get()
                    == expected
            {
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        })
        .is_some()
}

fn preedit(ui: &AppWindow, text: &str) {
    ui.window()
        .dispatch_event(WindowEvent::internal(InternalKeyEvent {
            event_type: KeyEventType::UpdateComposition,
            preedit_text: text.into(),
            preedit_selection: Some(0..text.len() as i32),
            ..Default::default()
        }));
}

#[test]
fn local_preedit_stays_visible_with_a_hidden_remote_cursor_and_only_commits_send_text() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let id = Uuid::from_u128(1);
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"\x1b[?25l\x1b[3;5H");
            mount(&harness, detached, id, &mut terminal);
            let received = Rc::new(RefCell::new(Vec::new()));
            let sent = received.clone();
            ui.on_terminal_key(move |request| {
                sent.borrow_mut().push(request.event.text.to_string());
                true
            });
            let focused = WindowInner::from_pub(ui.window())
                .focus_item
                .borrow()
                .upgrade()
                .expect("terminal input focus");
            let input = focused.downcast::<TextInput>().expect("IME proxy");
            preedit(ui, "zhong");
            harness.settle();
            assert_eq!(input.as_pin_ref().preedit_text().as_str(), "zhong");
            assert!(
                visible_text(ui, "zhong"),
                "local pinyin remains visible with DECTCEM off"
            );
            assert!(
                received.borrow().is_empty(),
                "preedit never reaches the terminal worker"
            );
            preedit(ui, "");
            harness.settle();
            assert!(!visible_text(ui, "zhong"), "cancel removes the overlay");
            assert!(received.borrow().is_empty());

            preedit(ui, "zhong");
            let mut commit = KeyEvent::default();
            commit.text = "中".into();
            ui.window()
                .dispatch_event(WindowEvent::internal(InternalKeyEvent {
                    event_type: KeyEventType::CommitComposition,
                    key_event: commit,
                    ..Default::default()
                }));
            harness.settle();
            assert_eq!(&*received.borrow(), &["中"]);
            assert!(!visible_text(ui, "zhong"));
            assert!(input.as_pin_ref().text().is_empty());
            assert!(
                !terminal.cursor_visibility_requested(),
                "local IME leaves remote cursor hidden"
            );
            ui.hide().expect("hide preedit window");
        })
        .join()
        .expect("hidden cursor preedit regression");
    }
}

#[test]
fn preedit_changes_repaint_the_previous_overlay_over_styled_cjk_cells() {
    use i_slint_core::item_tree::ParentItemTraversalMode;
    use i_slint_core::lengths::LogicalRect;
    use slint::platform::software_renderer::Rgb565Pixel;

    // Compare only numerical damage rectangles and item/model state. The
    // framebuffer is used to execute the renderer, never inspected or saved.
    fn assert_repainted(
        harness: &LayoutTestHarness,
        pixels: &mut [Rgb565Pixel],
        previous: LogicalRect,
    ) {
        let mut rectangles = Vec::new();
        harness.ui.window().request_redraw();
        harness.window.draw_if_needed(|renderer| {
            rectangles.extend(
                renderer
                    .render(pixels, harness.ui.window().size().width as usize)
                    .iter(),
            );
        });
        let scale = harness.ui.window().scale_factor();
        let left = (previous.min_x() * scale).ceil() as i32;
        let top = (previous.min_y() * scale).ceil() as i32;
        let right = (previous.max_x() * scale).floor() as i32;
        let bottom = (previous.max_y() * scale).floor() as i32;
        assert!(right > left && bottom > top, "nonempty old overlay");
        for y in top..bottom {
            for x in left..right {
                assert!(
                    rectangles.iter().any(|(origin, size)| {
                        x >= origin.x
                            && y >= origin.y
                            && x < origin.x + size.width as i32
                            && y < origin.y + size.height as i32
                    }),
                    "old overlay point ({x}, {y}) was not repainted: {rectangles:?}"
                );
            }
        }
    }

    fn overlay_bounds(ui: &AppWindow, expected: &str) -> LogicalRect {
        let text = ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
            .visit_descendants(|item| {
                if item.is_visible()
                    && let Some(text) = item.downcast::<ComplexText>()
                    && text.as_pin_ref().text().as_str() == expected
                {
                    ControlFlow::Break(item.clone())
                } else {
                    ControlFlow::Continue(())
                }
            })
            .expect("visible preedit text");
        let overlay = text
            .parent_item(ParentItemTraversalMode::FindAllParents)
            .expect("preedit background");
        LogicalRect::new(
            overlay.map_to_window(overlay.geometry().origin),
            overlay.geometry().size,
        )
    }

    for detached in [false, true] {
        for compact in [false, true] {
            for incremental in [false, true] {
                std::thread::spawn(move || {
                    let harness = LayoutTestHarness::new();
                    let ui = &harness.ui;
                    let mut fonts = font_bridge::FontRegistry::new();
                    let font = fonts
                        .resources()
                        .load_bundled_font("Maple Mono NF CN")
                        .unwrap()
                        .unwrap();
                    fonts.register_loaded_font(font).unwrap();
                    set_font_registry_generation(ui, fonts.generation_as_slint_int());
                    let id = Uuid::from_u128(1);
                    let mut terminal = TerminalModel::new(80, 24, 10);
                    terminal.process(
                        "\x1b[48;2;58;58;58m还有写内容做些提示打发附近阿什坎迪   \
                         \x1b[0m\x1b[?25l\x1b[1;19H"
                            .as_bytes(),
                    );
                    mount(&harness, detached, id, &mut terminal);
                    ui.set_terminal_compact_rendering(compact);
                    harness.settle();
                    let source = terminal.contents();
                    let before = ui.get_terminal_panes().row_data(0).unwrap().terminal;
                    let background = before.render_lines.row_data(0).unwrap().backgrounds;
                    let expected_background = background.iter().collect::<Vec<_>>();
                    assert_eq!(expected_background.len(), 1);
                    assert_eq!(expected_background[0].column, 0);
                    assert!(expected_background[0].cells >= 34);
                    let size = ui.window().size();
                    let mut pixels =
                        vec![Rgb565Pixel::default(); size.width as usize * size.height as usize];

                    for _ in 0..3 {
                        preedit(ui, "zhongwen");
                        ui.window().request_redraw();
                        harness.window.draw_if_needed(|renderer| {
                            renderer.render(&mut pixels, size.width as usize);
                        });
                        let long = overlay_bounds(ui, "zhongwen");
                        preedit(ui, "i");
                        assert_repainted(&harness, &mut pixels, long);
                        let narrow = overlay_bounds(ui, "i");
                        assert!(narrow.width() < long.width());

                        // Move a live composition to a different wide cell,
                        // including a protocol cursor on its continuation.
                        terminal.process(b"\x1b[1;26H");
                        let pane = window_pane(id, &mut terminal);
                        if incremental {
                            assert_eq!(apply_terminal_pane_updates(ui, vec![pane]), 1);
                        } else {
                            apply_terminal_panes(ui, vec![pane], vec![]);
                        }
                        assert_repainted(&harness, &mut pixels, narrow);
                        let moved = overlay_bounds(ui, "i");
                        assert!(moved.min_x() > narrow.min_x());
                        preedit(ui, "");
                        assert_repainted(&harness, &mut pixels, moved);
                        assert!(!visible_text(ui, "i"));
                        assert_eq!(terminal.contents(), source);
                        let after = ui.get_terminal_panes().row_data(0).unwrap().terminal;
                        assert_eq!(after.render_lines, before.render_lines);
                        assert_eq!(
                            after
                                .render_lines
                                .row_data(0)
                                .unwrap()
                                .backgrounds
                                .iter()
                                .collect::<Vec<_>>(),
                            expected_background
                        );

                        terminal.process(b"\x1b[1;19H");
                        apply_terminal_panes(ui, vec![window_pane(id, &mut terminal)], vec![]);
                        harness.settle();
                    }
                    ui.hide().unwrap();
                })
                .join()
                .expect("styled CJK preedit repaint regression");
            }
        }
    }
}
