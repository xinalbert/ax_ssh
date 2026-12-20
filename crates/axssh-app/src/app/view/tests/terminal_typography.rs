use super::*;
use crate::app::panes::PanePlacement;
use crate::app::window_router::WindowTerminalPane;
use ax_ssh::terminal::TerminalModel;
use i_slint_core::item_tree::ItemRc;
use i_slint_core::items::{ComplexText, StyledTextItem, TextWrap};
use i_slint_core::window::WindowInner;
use slint::platform::WindowAdapter;
use std::ops::ControlFlow;
use std::sync::Arc;

fn publish(ui: &AppWindow, terminal: &mut TerminalModel) {
    let id = Uuid::from_u128(1);
    apply_terminal_panes(
        ui,
        vec![WindowTerminalPane {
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
        }],
        vec![],
    );
    ui.window().request_redraw();
}

fn text_item(ui: &AppWindow, expected: &str) -> ItemRc {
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
                ControlFlow::Break(item.clone())
            } else {
                ControlFlow::Continue(())
            }
        })
        .expect("visible terminal text")
}

fn terminal_text_items(ui: &AppWindow, expected: &str) -> Vec<ItemRc> {
    let mut matches = Vec::new();
    ItemRc::new_root(WindowInner::from_pub(ui.window()).component()).visit_descendants(|item| {
        if item.is_visible()
            && let Some(text) = item.downcast::<StyledTextItem>()
        {
            let styled_text = StyledTextItem::FIELD_OFFSETS
                .text()
                .apply_pin(text.as_pin_ref())
                .get();
            if i_slint_core::styled_text::get_raw_text(&styled_text) == expected {
                matches.push(item.clone());
            }
        }
        if item.is_visible()
            && let Some(text) = item.downcast::<ComplexText>()
        {
            let value = ComplexText::FIELD_OFFSETS
                .text()
                .apply_pin(text.as_pin_ref())
                .get();
            if value.trim_end() == expected {
                matches.push(item.clone());
            }
        }
        ControlFlow::<ItemRc>::Continue(())
    });
    matches
}

fn text_family(item: &ItemRc) -> SharedString {
    let text = item.downcast::<ComplexText>().unwrap();
    ComplexText::FIELD_OFFSETS
        .font_family()
        .apply_pin(text.as_pin_ref())
        .get()
}

fn text_width(harness: &LayoutTestHarness, item: &ItemRc) -> f32 {
    let text = item.downcast::<ComplexText>().unwrap();
    harness
        .window
        .renderer()
        .text_size(text.as_pin_ref(), item, None, TextWrap::NoWrap)
        .width
}

fn terminal_item_text_width(harness: &LayoutTestHarness, item: &ItemRc) -> f32 {
    if let Some(text) = item.downcast::<StyledTextItem>() {
        harness
            .window
            .renderer()
            .text_size(text.as_pin_ref(), item, None, TextWrap::NoWrap)
            .width
    } else {
        text_width(harness, item)
    }
}

#[cfg(target_os = "macos")]
fn complex_script_glyphs(
    ui: &AppWindow,
    item: &ItemRc,
    text: &str,
    color_spans: &[(&str, u32)],
) -> Vec<(
    i_slint_core::textlayout::sharedparley::parley::FontData,
    u32,
)> {
    use i_slint_core::item_rendering::HasFont as _;
    use i_slint_core::textlayout::sharedparley::parley;

    let request = if let Some(styled) = item.downcast::<StyledTextItem>() {
        styled.as_pin_ref().font_request(item)
    } else {
        item.downcast::<ComplexText>()
            .unwrap()
            .as_pin_ref()
            .font_request(item)
    };
    let family = request.family.expect("terminal font family");
    let ctx = WindowInner::from_pub(ui.window()).context();
    let mut fonts = ctx.font_context().borrow_mut();
    let mut layouts = parley::LayoutContext::<u32>::new();
    let mut builder = layouts.ranged_builder(&mut fonts.inner, text, 1.0, false);
    let families = [
        parley::FontFamilyName::named(family.as_str()),
        parley::FontFamilyName::Generic(parley::GenericFamily::SansSerif),
        parley::FontFamilyName::Generic(parley::GenericFamily::SystemUi),
    ];
    builder.push_default(parley::StyleProperty::FontFamily(parley::FontFamily::List(
        std::borrow::Cow::Borrowed(&families),
    )));
    builder.push_default(parley::StyleProperty::FontSize(
        request.pixel_size.expect("terminal font size").get(),
    ));
    let mut start = 0;
    for &(span, color) in color_spans {
        let end = start + span.len();
        assert_eq!(&text[start..end], span);
        builder.push(parley::StyleProperty::Brush(color), start..end);
        start = end;
    }
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    let mut painted_colors = std::collections::BTreeSet::new();
    let mut glyphs = Vec::new();
    for item in layout.lines().flat_map(|line| line.items()) {
        let parley::PositionedLayoutItem::GlyphRun(run) = item else {
            continue;
        };
        let font = run.run().font();
        for glyph in run.glyphs() {
            assert_ne!(glyph.id, 0, "missing glyph for {text:?} with {family}");
            assert!(
                font.data.as_ref()
                    != include_bytes!(concat!(
                        env!("AXSSH_REPO_ROOT"),
                        "/assets/fonts/JetBrainsMono-Regular.ttf"
                    )),
                "expected platform fallback for {text:?}"
            );
            painted_colors.insert(run.style().brush);
            glyphs.push((font.clone(), glyph.id));
        }
    }
    assert!(!glyphs.is_empty(), "no glyphs for {text:?}");
    if !color_spans.is_empty() {
        assert!(
            painted_colors.len() > 1
                && painted_colors
                    .iter()
                    .all(|color| color_spans.iter().any(|&(_, expected)| *color == expected)),
            "expected distinct ANSI glyph colors for {text:?}, got {painted_colors:?}"
        );
    }
    glyphs
}

fn assert_probe_family(ui: &AppWindow, family: &str) {
    let mut count = 0;
    ItemRc::new_root(WindowInner::from_pub(ui.window()).component()).visit_descendants(|item| {
        if let Some(text) = item.downcast::<ComplexText>()
            && ComplexText::FIELD_OFFSETS
                .text()
                .apply_pin(text.as_pin_ref())
                .get()
                .chars()
                .count()
                == 1001
        {
            assert_eq!(text_family(item), family);
            count += 1;
        }
        ControlFlow::<()>::Continue(())
    });
    assert_eq!(
        count, 5,
        "all actual advance probes must follow the selection"
    );
}

fn setup(harness: &LayoutTestHarness, detached: bool, terminal: &mut TerminalModel) {
    let ui = &harness.ui;
    apply_settings_to_component(ui, &AppSettings::default());
    let mut fonts = font_bridge::FontRegistry::new();
    for family in [
        "Maple Mono NF CN",
        "Iosevka Term",
        "AxSSH Nerd Font Fallback",
    ] {
        let font = fonts
            .resources()
            .load_bundled_font(family)
            .unwrap()
            .unwrap();
        fonts.register_loaded_font(font).unwrap();
    }
    set_font_registry_generation(ui, fonts.generation_as_slint_int());
    ui.set_detached_window(detached);
    ui.set_active_tab_kind("terminal".into());
    ui.set_active_tab_id(Uuid::from_u128(1).to_string().into());
    publish(ui, terminal);
    ui.show().unwrap();
    harness.window.set_size(slint::PhysicalSize::new(1100, 720));
    harness.settle();
}

#[test]
fn main_and_detached_terminals_render_symbol_batches_on_the_fixed_grid() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(
                concat!(
                    "⇐⇑⇒\x1b[31m⏺\x1b[0m⏺\u{fe0f}中\r\n┌──┐\r\n█\u{e0b0}\r\n⏺\u{fe0e}\r\n",
                    "ℹ ⓘ ℹ\u{fe0f}\r\n◾ ◽ ◾\u{fe0e} ◽\u{fe0e}\x1b[1;4H"
                )
                .as_bytes(),
            );
            setup(&harness, detached, &mut terminal);
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                publish(ui, &mut terminal);
                harness.settle();
                let arrows = text_item(ui, "⇐⇑⇒");
                assert_eq!(text_family(&arrows), "Iosevka Term");
                let measured = text_width(&harness, &arrows);
                assert!(
                    (measured - arrows.geometry().size.width).abs() <= 1.1,
                    "batched symbols must match their allocated cells: {measured} vs {:?}",
                    arrows.geometry()
                );
                assert!(terminal_text_items(ui, "⏺").is_empty());
                let pane = ui.get_terminal_panes().row_data(0).unwrap();
                let runs = pane.terminal.render_lines.row_data(0).unwrap().runs;
                let record = runs.iter().find(|run| run.text == "⏺").unwrap();
                let cursor = pane.terminal.cursor_state.row_data(0).unwrap();
                assert!(!record.symbol_path.is_empty());
                assert_eq!(cursor.symbol_path, record.symbol_path);
                let explicit_text = pane.terminal.render_lines.row_data(3).unwrap().runs;
                assert_eq!(
                    explicit_text.row_data(0).unwrap().symbol_path,
                    record.symbol_path
                );
                let emoji = text_item(ui, "⏺\u{fe0f}");
                let family = font_bridge::terminal_emoji_font_family();
                if !family.is_empty() {
                    assert_eq!(text_family(&emoji), family);
                    assert_eq!(text_family(&text_item(ui, "ℹ\u{fe0f}")), family);
                    assert_eq!(text_family(&text_item(ui, "◾")), family);
                    assert_eq!(text_family(&text_item(ui, "◽")), family);
                }
                for symbol in ["ℹ", "ⓘ", "◾\u{fe0e}", "◽\u{fe0e}"] {
                    let item = text_item(ui, symbol);
                    assert_eq!(text_family(&item), "Iosevka Term");
                    assert_text_shaping(ui, &item, "Iosevka Term", ui.get_terminal_font_size());
                }
                assert_eq!(text_family(&text_item(ui, "中")), "JetBrains Mono");
                let border = pane.terminal.render_lines.row_data(1).unwrap();
                assert!(border.runs.iter().any(|run| !run.light_path.is_empty()));
                let blocks = pane.terminal.render_lines.row_data(2).unwrap();
                assert!(blocks.runs.iter().any(|run| !run.fill_path.is_empty()));
            }
            let before = ui.get_terminal_panes().row_data(0).unwrap();
            let lines = before.terminal.render_lines;
            let runs = lines.row_data(0).unwrap().runs;
            let focus = WindowInner::from_pub(ui.window())
                .focus_item
                .borrow()
                .upgrade();
            terminal.process("\x1b[1;1H\x1b[2K\x1b[32m┏━┓\x1b[0m".as_bytes());
            publish(ui, &mut terminal);
            harness.settle();
            let updated = ui.get_terminal_panes().row_data(0).unwrap();
            assert_eq!(updated.terminal.render_lines, lines);
            assert_eq!(lines.row_data(0).unwrap().runs, runs);
            assert!(runs.iter().any(|run| !run.heavy_path.is_empty()));
            terminal.process(b"\x1b[1;1H\x1b[2Kplain");
            publish(ui, &mut terminal);
            harness.settle();
            assert!(runs.iter().all(|run| run.light_path.is_empty()
                && run.fill_path.is_empty()
                && run.heavy_path.is_empty()
                && run.symbol_path.is_empty()));
            assert!(text_item(ui, "plain").is_visible());
            assert_eq!(
                focus,
                WindowInner::from_pub(ui.window())
                    .focus_item
                    .borrow()
                    .upgrade()
            );
            ui.hide().unwrap();
        })
        .join()
        .expect("terminal typography regression");
    }
}

#[test]
fn terminal_block_and_box_paths_reach_the_full_cell_edges() {
    std::thread::spawn(|| {
        use i_slint_core::graphics::PathData;
        use i_slint_core::items::Path;

        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        let mut terminal = TerminalModel::new(80, 24, 10);
        terminal.process("█ │ ┃".as_bytes());
        setup(&harness, false, &mut terminal);
        let pane = ui.get_terminal_panes().row_data(0).unwrap();
        let runs = pane.terminal.render_lines.row_data(0).unwrap().runs;
        let block = runs.iter().find(|run| run.text == "█").unwrap().fill_path;
        let light = runs.iter().find(|run| run.text == "│").unwrap().light_path;
        let heavy = runs.iter().find(|run| run.text == "┃").unwrap().heavy_path;
        let mut checked = 0;
        ItemRc::new_root(WindowInner::from_pub(ui.window()).component()).visit_descendants(
            |item| {
                if item.is_visible()
                    && let Some(path) = item.downcast::<Path>()
                    && let PathData::Commands(commands) = path.as_pin_ref().elements()
                    && (commands == block || commands == light || commands == heavy)
                {
                    let (offset, events) = path.as_pin_ref().fitted_path_events(item).unwrap();
                    let fitted = events.to_fitted_path(offset);
                    let size = item.geometry().size;
                    if commands == block {
                        let (top_left, _) = fitted.sample_at(0.0).unwrap();
                        let (bottom_right, _) = fitted.sample_at(0.5).unwrap();
                        assert!(top_left.x.abs() < 0.01 && top_left.y.abs() < 0.01);
                        assert!((bottom_right.x - size.width).abs() < 0.01);
                        assert!((bottom_right.y - size.height).abs() < 0.01);
                    } else {
                        let (top, _) = fitted.sample_at(0.49999).unwrap();
                        let (bottom, _) = fitted.sample_at(1.0).unwrap();
                        assert!(top.y.abs() < 0.01);
                        assert!((bottom.y - size.height).abs() < 0.01);
                        assert!((top.x - size.width / 2.0).abs() <= 0.5);
                        assert!((bottom.x - top.x).abs() < 0.01);
                        assert!(path.as_pin_ref().clip());
                    }
                    checked += 1;
                }
                ControlFlow::<()>::Continue(())
            },
        );
        assert_eq!(checked, 3);
        ui.hide().unwrap();
    })
    .join()
    .unwrap();
}

#[test]
fn terminal_tables_join_at_every_row_boundary_across_dpi_and_text_modes() {
    std::thread::spawn(|| {
        use i_slint_core::graphics::PathData;
        use i_slint_core::items::Path;
        use slint::platform::WindowEvent;

        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        let mut terminal = TerminalModel::new(80, 24, 10);
        setup(&harness, false, &mut terminal);

        let tables = [
            (
                [
                    "┌──────┬─\x1b[36m─────┐\x1b[0m  ┏━━━━━━┳━━━━━━┓",
                    "│ 12   │ 34   │  ┃ 56   ┃ 78   ┃",
                    "├──────┼──────┤  ┣━━━━━━╋━━━━━━┫",
                    "└──────┴──────┘  ┗━━━━━━┻━━━━━━┛",
                ],
                6,
                1,
            ),
            (
                [
                    "╔══════╦═\x1b[36m═════╗\x1b[0m  ╭──────┬──────╮",
                    "║ 12   ║ 34   ║  │ 56   │ 78   │",
                    "╠══════╬══════╣  ├──────┼──────┤",
                    "╚══════╩══════╝  ╰──────┴──────╯",
                ],
                9,
                2,
            ),
            (
                [
                    "╒══════╤═\x1b[36m═════╕\x1b[0m  ╔══════╤══════╗",
                    "│ 12   │ 34   │  ║ 56   │ 78   ║",
                    "├──────┼──────┤  ╟──────┼──────╢",
                    "╘══════╧══════╛  ╚══════╧══════╝",
                ],
                8,
                2,
            ),
        ];
        for (table, vertical_rails, horizontal_rails) in tables {
            terminal.process(b"\x1b[2J\x1b[H");
            terminal.process(table.join("\r\n").as_bytes());
            publish(ui, &mut terminal);
            for scale_factor in [1.0, 1.25, 2.0] {
                ui.window().dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
                harness.window.set_size(slint::PhysicalSize::new(
                    (1100.0 * scale_factor) as u32,
                    (720.0 * scale_factor) as u32,
                ));
                for compact in [false, true] {
                    ui.set_terminal_compact_rendering(compact);
                    harness.settle();
                    let pane = ui.get_terminal_panes().row_data(0).unwrap();
                    let mut previous_bottom = Vec::<(f32, f32)>::new();
                    for row in 0..4 {
                        let runs = pane.terminal.render_lines.row_data(row).unwrap().runs;
                        let commands: Vec<_> = runs.iter()
                            .flat_map(|run| [run.light_path, run.heavy_path])
                            .filter(|path| !path.is_empty())
                            .collect();
                        let color_seam = (row == 0).then(|| {
                            let left = runs.iter().find(|run| run.column == 0).unwrap();
                            let right = runs.iter().find(|run| run.column == 9).unwrap();
                            assert_ne!(left.foreground, right.foreground);
                            [left.light_path, right.light_path]
                        });
                        let mut seam_endpoints = [Vec::new(), Vec::new()];
                        let mut top = Vec::new();
                        let mut bottom = Vec::new();
                        ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
                            .visit_descendants(|item| {
                                if item.is_visible()
                                    && let Some(path) = item.downcast::<Path>()
                                    && let PathData::Commands(data) = path.as_pin_ref().elements()
                                    && commands.contains(&data)
                                {
                                    let origin = item.map_to_window(Default::default());
                                    let size = item.geometry().size;
                                    let (offset, events) =
                                        path.as_pin_ref().fitted_path_events(item).unwrap();
                                    let seam_side = color_seam.as_ref().and_then(|paths| {
                                        paths.iter().position(|commands| *commands == data)
                                    });
                                    for edge in events.iter().filter(|event| event.is_edge()) {
                                        for endpoint in [edge.from(), edge.to()] {
                                            let x = offset.x + endpoint.x;
                                            let y = offset.y + endpoint.y;
                                            let position = (origin.x + x, origin.y + y);
                                            if y.abs() < 0.01 {
                                                top.push(position);
                                            }
                                            if (y - size.height).abs() < 0.01 {
                                                bottom.push(position);
                                            }
                                            if let Some(side) = seam_side {
                                                // The clip snaps by at most half a physical pixel.
                                                let clip_edge = if side == 0 { size.width } else { 0.0 };
                                                if (x - clip_edge).abs() * scale_factor <= 0.51 {
                                                    seam_endpoints[side].push(position);
                                                }
                                            }
                                        }
                                    }
                                }
                                ControlFlow::<()>::Continue(())
                            });
                        top.sort_by(|a, b| a.0.total_cmp(&b.0));
                        bottom.sort_by(|a, b| a.0.total_cmp(&b.0));
                        assert_eq!(top.len(), if row == 0 { 0 } else { vertical_rails });
                        assert_eq!(bottom.len(), if row == 3 { 0 } else { vertical_rails });
                        let assert_join = |&(ax, ay): &(f32, f32), &(bx, by): &(f32, f32)| {
                            assert!(
                                (ax - bx).abs() < 0.01 && (ay - by).abs() < 0.01,
                                "row {row}, scale {scale_factor}, compact {compact}: ({ax}, {ay}) != ({bx}, {by})"
                            );
                        };
                        for (before, after) in previous_bottom.iter().zip(&top) {
                            assert_join(before, after);
                        }
                        previous_bottom = bottom;

                        if color_seam.is_some() {
                            for endpoints in &mut seam_endpoints {
                                assert_eq!(endpoints.len(), horizontal_rails);
                                endpoints.sort_by(|a, b| a.1.total_cmp(&b.1));
                            }
                            for (left, right) in seam_endpoints[0].iter().zip(&seam_endpoints[1]) {
                                assert_join(left, right);
                            }
                        }
                    }
                }
            }
        }
        ui.hide().unwrap();
    })
    .join()
    .expect("terminal box-drawing joins");
}

#[test]
fn terminal_arrows_fit_the_cell_with_distinct_lengths_and_heads() {
    use i_slint_core::graphics::PathData;
    use i_slint_core::items::Path;

    let outlined = "←↑→↓↔↕⟵⟶⟷⟸⟹⟺⤴⤵⟳⟲";
    let filled = "➜➝➞➟➠➧➨";
    let source = format!("{outlined}{filled}A");
    let cells = source.chars().count();
    for detached in [false, true] {
        let source = source.clone();
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(format!("\x1b[2 q\x1b[36m{source}\x1b[0m\r").as_bytes());
            setup(&harness, detached, &mut terminal);
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                harness.settle();
                let pane = ui.get_terminal_panes().row_data(0).unwrap();
                let line = pane.terminal.render_lines.row_data(0).unwrap();
                let runs: Vec<_> = line.runs.iter().take(cells).collect();
                assert_eq!(runs.len(), cells);
                for (column, (scalar, run)) in source.chars().zip(&runs).enumerate() {
                    assert_eq!(run.text, scalar.to_string());
                    assert_eq!((run.column, run.cells), (column as i32, 1));
                    if scalar != 'A' {
                        assert_eq!(run.foreground, runs[0].foreground);
                        assert_eq!(run.symbol_stroke, outlined.contains(scalar));
                        assert!(!run.symbol_path.is_empty());
                    }
                }
                assert_eq!(terminal.selection_text(0, 0, 0, cells - 1), source);
                let cursor = pane.terminal.cursor_state.row_data(0).unwrap();
                assert_eq!(cursor.symbol_path, runs[0].symbol_path);

                let mut drawn = vec![0; cells - 1];
                ItemRc::new_root(WindowInner::from_pub(ui.window()).component()).visit_descendants(
                    |item| {
                        if item.is_visible()
                            && let Some(path) = item.downcast::<Path>()
                            && let PathData::Commands(commands) = path.as_pin_ref().elements()
                            && !commands.is_empty()
                            && let Some(index) =
                                runs.iter().position(|run| run.symbol_path == commands)
                        {
                            let (offset, events) =
                                path.as_pin_ref().fitted_path_events(item).unwrap();
                            let mut edges = events.iter().filter(|event| event.is_edge());
                            let first = edges.next().expect("an arrow must have drawable edges");
                            let size = item.geometry().size;
                            let stroke = path.as_pin_ref().stroke_width().get();
                            assert_eq!(stroke > 0.0, runs[index].symbol_stroke);
                            for edge in std::iter::once(first).chain(edges) {
                                for point in [edge.from(), edge.to()] {
                                    assert!((0.0..=size.width).contains(&(offset.x + point.x)));
                                    assert!((0.0..=size.height).contains(&(offset.y + point.y)));
                                }
                            }
                            let shaft_span = match runs[index].text.as_str() {
                                "←" | "↑" | "→" | "↓" | "↔" | "↕" => Some(96.0),
                                "⟵" | "⟶" | "⟷" => Some(116.0),
                                _ => None,
                            };
                            if let Some(span) = shaft_span {
                                let shaft = first.to() - first.from();
                                let expected = (size.width - stroke) * span / 128.0;
                                assert!((shaft.length() - expected).abs() < 0.01);
                            }
                            drawn[index] += 1;
                        }
                        ControlFlow::<()>::Continue(())
                    },
                );
                assert_eq!(drawn[0], 2, "left arrow and its block cursor overlay");
                assert!(drawn[1..].iter().all(|&count| count == 1), "{drawn:?}");
            }
            ui.hide().unwrap();
        })
        .join()
        .unwrap();
    }
}

#[test]
fn terminal_symbol_paths_keep_source_characters_colors_and_grid_positions() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"\x1b[2 q");
            setup(&harness, detached, &mut terminal);
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                for (frame, diameter, channel) in [
                    ('•', 76.0, 30),
                    ('•', 76.0, 210),
                    ('◦', 76.0, 30),
                    ('●', 104.0, 210),
                    ('○', 104.0, 30),
                    ('◉', 104.0, 30),
                    ('◎', 104.0, 30),
                    ('◯', 118.0, 30),
                    ('⦿', 118.0, 30),
                ] {
                    terminal.process(
                        format!("\r\x1b[38;2;{channel};80;120m{frame}{frame}\x1b[0m·\r").as_bytes(),
                    );
                    publish(ui, &mut terminal);
                    harness.settle();
                    let pane = ui.get_terminal_panes().row_data(0).unwrap();
                    let runs = pane.terminal.render_lines.row_data(0).unwrap().runs;
                    let text = frame.to_string();
                    let paths = runs.iter().take(2).collect::<Vec<_>>();
                    assert_eq!(paths.len(), 2);
                    for (column, run) in paths.iter().enumerate() {
                        assert_eq!(run.text, text);
                        assert_eq!((run.column, run.cells), (column as i32, 1));
                        assert_eq!(run.foreground, slint::Color::from_rgb_u8(channel, 80, 120));
                    }
                    assert_eq!(runs.row_data(2).unwrap().column, 2);
                    assert!(terminal_text_items(ui, &text).is_empty());
                    assert_eq!(text_family(&text_item(ui, "·")), "JetBrains Mono");
                    let cursor = pane.terminal.cursor_state.row_data(0).unwrap();
                    assert_eq!(cursor.symbol_path, paths[0].symbol_path);
                    let mut drawn = 0;
                    ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
                        .visit_descendants(|item| {
                            use i_slint_core::graphics::PathData;
                            use i_slint_core::items::{FillRule, Path};

                            if item.is_visible()
                                && let Some(path) = item.downcast::<Path>()
                                && path.as_pin_ref().fill_rule() == FillRule::Evenodd
                                && let PathData::Commands(commands) = path.as_pin_ref().elements()
                                && commands == paths[0].symbol_path
                            {
                                let (offset, events) =
                                    path.as_pin_ref().fitted_path_events(item).unwrap();
                                let (outer_left, _) = events
                                    .to_fitted_path(offset)
                                    .sample_at(0.0)
                                    .expect("the renderer must parse a nonempty circular path");
                                let size = item.geometry().size;
                                assert!((size.width - size.height).abs() < 0.01);
                                assert_eq!(path.as_pin_ref().stroke_width().get(), 0.0);
                                assert!(outer_left.x > 0.0);
                                let fitted_diameter = size.width - 2.0 * outer_left.x;
                                let expected_diameter = size.width * (diameter / 128.0);
                                assert!((fitted_diameter - expected_diameter).abs() < 0.01);
                                drawn += 1;
                            }
                            ControlFlow::<()>::Continue(())
                        });
                    assert_eq!(drawn, 3, "two circles and their block cursor overlay");
                    assert_eq!(
                        terminal.selection_text(0, 0, 0, 2),
                        format!("{frame}{frame}·")
                    );
                }
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("terminal circle geometry regression");
    }
}

#[test]
fn complex_script_color_spans_keep_the_real_parley_shaping_advance() {
    use std::fmt::Write as _;

    for detached in [false, true] {
        std::thread::spawn(move || {
            let fixtures = [
                ["س", "لا", "م"],
                ["क", "र्", "म"],
                ["ক", "র্", "ম"],
                ["ਕ੍", "ਰ", "ਮ"],
                ["ક", "ર્", "મ"],
            ];
            let colors = [0xa62738_u32, 0x28b373, 0x346bd6];
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"\x1b[?25l");
            for spans in fixtures {
                let mut input = spans.concat();
                input.push_str("\r\n");
                for (span, color) in spans.into_iter().zip(colors) {
                    let [_, red, green, blue] = color.to_be_bytes();
                    write!(input, "\x1b[38;2;{red};{green};{blue}m{span}").unwrap();
                }
                input.push_str("\x1b[0m\r\n");
                terminal.process(input.as_bytes());
            }
            setup(&harness, detached, &mut terminal);
            ui.set_terminal_font_family("JetBrains Mono".into());
            ui.set_terminal_text_brightness(1.0);

            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                publish(ui, &mut terminal);
                harness.settle();

                for spans in fixtures {
                    let text = spans.concat();
                    let items = terminal_text_items(ui, &text);
                    assert_eq!(
                        items.len(),
                        2,
                        "both style cases should be visible for {text:?}"
                    );
                    let color_spans: [_; 3] =
                        std::array::from_fn(|index| (spans[index], colors[index]));
                    let mut markup = String::new();
                    for (span, color) in color_spans {
                        write!(markup, "<font color=\"#{color:06x}\">{span}</font>").unwrap();
                    }
                    let expected = slint::StyledText::from_markdown(&markup).unwrap();
                    let colored = items[1]
                        .downcast::<StyledTextItem>()
                        .expect("ANSI color runs use StyledText");
                    let styled_text = StyledTextItem::FIELD_OFFSETS
                        .text()
                        .apply_pin(colored.as_pin_ref())
                        .get();
                    assert_eq!(styled_text, expected, "ANSI color spans for {text:?}");
                    #[cfg(target_os = "macos")]
                    {
                        let plain = complex_script_glyphs(ui, &items[0], &text, &[]);
                        let colored = complex_script_glyphs(ui, &items[1], &text, &color_spans);
                        assert!(
                            plain == colored,
                            "ANSI color spans changed fallback faces or glyph IDs for {text:?}"
                        );
                    }
                    let plain_width = terminal_item_text_width(&harness, &items[0]);
                    let colored_width = terminal_item_text_width(&harness, &items[1]);
                    assert!(plain_width > 0.0);
                    assert!(
                        (plain_width - colored_width).abs() < 0.02,
                        "ANSI color spans changed the shaped advance for {text:?} in detached={detached}, compact={compact}: {plain_width} vs {colored_width}"
                    );
                }
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("complex script shaping keeps its advance across ANSI colors");
    }
}

#[test]
fn arrows_braille_and_keyboard_symbols_use_cell_geometry_in_both_terminals() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"\x1b[2 q");
            setup(&harness, detached, &mut terminal);
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                for frame in "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏⣿\u{2800}↴↳⎿⌘⌃⌥⇧⇪↵⏎⌤⎋⌫⌦␣⎵⌨".chars()
                {
                    terminal
                        .process(format!("\r\x1b[38;2;30;210;80m{frame}\x1b[0m A\r").as_bytes());
                    publish(ui, &mut terminal);
                    harness.settle();
                    let frame = frame.to_string();
                    let pane = ui.get_terminal_panes().row_data(0).unwrap();
                    let runs = pane.terminal.render_lines.row_data(0).unwrap().runs;
                    let spinner = runs.row_data(0).unwrap();
                    assert_eq!(spinner.text, frame);
                    assert_eq!((spinner.column, spinner.cells), (0, 1));
                    assert!(!spinner.symbol_path.is_empty());
                    let is_braille = frame
                        .chars()
                        .next()
                        .is_some_and(|character| ('\u{2800}'..='\u{28ff}').contains(&character));
                    assert_eq!(
                        spinner.symbol_stroke,
                        !is_braille && !matches!(frame.as_str(), "⏎" | "⌨")
                    );
                    assert_eq!(spinner.symbol_braille, is_braille);
                    assert_eq!(terminal_text_items(ui, &frame).len(), 0);
                    let cursor = pane.terminal.cursor_state.row_data(0).unwrap();
                    assert_eq!(cursor.symbol_path, spinner.symbol_path);
                    assert_eq!(cursor.symbol_stroke, spinner.symbol_stroke);
                    assert_eq!(cursor.symbol_braille, is_braille);
                    let mut drawn = 0;
                    ItemRc::new_root(WindowInner::from_pub(ui.window()).component())
                        .visit_descendants(|item| {
                            use i_slint_core::graphics::PathData;
                            use i_slint_core::items::{FillRule, Path};

                            if item.is_visible()
                                && let Some(path) = item.downcast::<Path>()
                                && path.as_pin_ref().fill_rule() == FillRule::Evenodd
                                && let PathData::Commands(commands) = path.as_pin_ref().elements()
                                && commands == spinner.symbol_path
                            {
                                assert_eq!(
                                    path.as_pin_ref().viewbox_height(),
                                    if is_braille { 192.0 } else { 128.0 }
                                );
                                let (offset, events) =
                                    path.as_pin_ref().fitted_path_events(item).unwrap();
                                assert_eq!(
                                    events.to_fitted_path(offset).sample_at(0.25).is_some(),
                                    frame != "\u{2800}"
                                );
                                if frame == "⌘" {
                                    // Each lobe extends from the central grid into its corner.
                                    let size = item.geometry().size;
                                    let points: Vec<_> = events
                                        .iter()
                                        .filter(|edge| edge.is_edge())
                                        .flat_map(|edge| [edge.from(), edge.to()])
                                        .collect();
                                    for (x, y) in
                                        [(0.16, 0.16), (0.84, 0.16), (0.16, 0.84), (0.84, 0.84)]
                                    {
                                        assert!(
                                            points.iter().any(|point| {
                                                let px = (offset.x + point.x) / size.width;
                                                let py = (offset.y + point.y) / size.height;
                                                (px - x).abs() < 0.13 && (py - y).abs() < 0.13
                                            }),
                                            "missing Command loop near {x}, {y}"
                                        );
                                    }
                                }
                                drawn += 1;
                            }
                            ControlFlow::<()>::Continue(())
                        });
                    assert_eq!(drawn, 2, "glyph and block cursor share one path");
                    assert_eq!(runs.row_data(1).unwrap().column, 1);
                    assert_eq!(terminal.selection_text(0, 0, 0, 3), format!("{frame} A"));
                }
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("terminal geometry typography regression");
    }
}

#[test]
fn nerd_icons_fit_the_terminal_grid_and_block_cursor() {
    let rows = [
        "      ",
        "        ",
        "      ",
        "      ",
        "   ",
        "        ",
        " ",
        "  ",
        "  ",
        " ",
        "  ",
        "    ",
    ];
    for detached in [false, true] {
        std::thread::spawn(move || {
            use i_slint_core::item_rendering::HasFont as _;
            use i_slint_core::items::TextOverflow;

            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            let sample = rows.join("\r\n");
            terminal.process(sample.as_bytes());
            terminal.process("\r\nX\x1b[1;32m\x1b[0mY\x1b[13;2H".as_bytes());
            setup(&harness, detached, &mut terminal);

            for (compact, primary) in [(false, "JetBrains Mono"), (true, "Iosevka Term")] {
                ui.set_terminal_font_family(primary.into());
                ui.set_terminal_compact_rendering(compact);
                publish(ui, &mut terminal);
                harness.settle();
                let pane = ui.get_terminal_panes().row_data(0).unwrap();
                let lines = &pane.terminal.render_lines;
                for (row, expected) in rows.into_iter().enumerate() {
                    assert_eq!(
                        terminal.selection_text(row, 0, row, expected.chars().count() - 1),
                        expected
                    );
                    let line = lines.row_data(row).unwrap();
                    for (column, character) in expected.chars().enumerate() {
                        if character == ' ' {
                            continue;
                        }
                        let text = character.to_string();
                        let run = line.runs.iter().find(|run| run.text == text).unwrap();
                        assert_eq!((run.column, run.cells), (column as i32, 1));
                        if character != '\u{e725}' {
                            assert!(run.icon_ink_right > run.icon_ink_left, "{character}");
                        }
                    }
                }

                let extra = lines.row_data(12).unwrap();
                for (column, text) in ["X", "", "", "Y"].into_iter().enumerate() {
                    let run = extra.runs.row_data(column).unwrap();
                    assert_eq!(run.column, column as i32);
                    assert_eq!(run.text.trim_end(), text);
                    if column < 3 {
                        assert_eq!(run.cells, 1);
                    }
                }
                let cursor = pane.terminal.cursor_state.row_data(0).unwrap();
                let icon = extra.runs.row_data(1).unwrap();
                assert_eq!(cursor.icon_run, icon);
                assert!(icon.bold);
                assert_eq!(icon.icon_ink_right, 1.154);

                let grid_origin = text_item(ui, "X").map_to_window(Default::default());
                let marker = text_item(ui, "Y").map_to_window(Default::default());
                let cell_width = (marker.x - grid_origin.x) / 3.0;
                for (text, model, column) in
                    [("", icon, 1), ("", extra.runs.row_data(2).unwrap(), 2)]
                {
                    let items = terminal_text_items(ui, text);
                    assert_eq!(items.len(), if column == 1 { 3 } else { 2 });
                    let on_last_row = items
                        .iter()
                        .filter(|item| {
                            let point = item.map_to_window(Default::default());
                            point.y >= grid_origin.y - 1.0
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(on_last_row.len(), if column == 1 { 2 } else { 1 });
                    for item in on_last_row {
                        let glyph = item.downcast::<ComplexText>().unwrap();
                        let glyph = glyph.as_pin_ref();
                        let request = glyph.font_request(item);
                        let size = request.pixel_size.unwrap().get();
                        assert_eq!(request.family.unwrap(), "Maple Mono NF CN");
                        assert_eq!(request.weight, Some(700));
                        assert_eq!(glyph.overflow(), TextOverflow::Elide);
                        let x = item.map_to_window(Default::default()).x - grid_origin.x;
                        let left = x + model.icon_ink_left * size;
                        let right = x + model.icon_ink_right * size;
                        let width = item.geometry().size.width;
                        assert!(left >= column as f32 * cell_width - 0.5, "{text} {left}");
                        assert!(
                            right <= (column + 1) as f32 * cell_width + 0.5,
                            "{text} {right}"
                        );
                        assert!(width >= text_width(&harness, item));
                        assert!(width >= model.icon_ink_right * size);
                    }
                }
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("Nerd Font grid typography regression");
    }
}

#[test]
fn nerd_font_fallback_draws_missing_icons_and_the_block_cursor() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            use i_slint_core::item_rendering::HasFont as _;

            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            const TEXT: &str = "X\u{ec80}\u{f0388}Y";
            terminal.process(b"\x1b[1;32m");
            terminal.process(TEXT.as_bytes());
            terminal.process(b"\x1b[0m\x1b[1;2H");
            setup(&harness, detached, &mut terminal);

            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                publish(ui, &mut terminal);
                harness.settle();
                assert_eq!(terminal.selection_text(0, 0, 0, 3), TEXT);

                let pane = ui.get_terminal_panes().row_data(0).unwrap();
                let line = pane.terminal.render_lines.row_data(0).unwrap();
                let cursor = pane.terminal.cursor_state.row_data(0).unwrap();
                let origin = text_item(ui, "X").map_to_window(Default::default()).x;
                let end = text_item(ui, "Y").map_to_window(Default::default()).x;
                let cell_width = (end - origin) / 3.0;
                assert!(cell_width > 0.0);
                for (column, text) in [(1, "\u{ec80}"), (2, "\u{f0388}")] {
                    let run = line.runs.row_data(column).unwrap();
                    assert_eq!(
                        (run.text.as_str(), run.column, run.cells),
                        (text, column as i32, 1)
                    );
                    assert!(run.icon_uses_fallback);
                    assert!(run.bold);
                    if column == 1 {
                        assert_eq!(cursor.icon_run, run);
                        assert!(run.icon_ink_left < 0.0);
                    }

                    let items = terminal_text_items(ui, text);
                    assert_eq!(items.len(), if column == 1 { 2 } else { 1 });
                    for item in &items {
                        let glyph = item.downcast::<ComplexText>().unwrap();
                        let request = glyph.as_pin_ref().font_request(item);
                        assert_eq!(request.family.unwrap(), "AxSSH Nerd Font Fallback");
                        assert_eq!(request.weight, Some(400));
                        let size = request.pixel_size.unwrap().get();
                        let x = item.map_to_window(Default::default()).x - origin;
                        assert!(x + run.icon_ink_left * size >= column as f32 * cell_width - 0.5);
                        assert!(
                            x + run.icon_ink_right * size <= (column + 1) as f32 * cell_width + 0.5
                        );
                    }
                }
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("fallback icon grid typography regression");
    }
}

#[test]
fn hermes_nested_output_uses_single_cell_geometry_in_both_terminal_windows() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(
                "  \x1b[38;2;230;190;70m⎿\x1b[0m  Other domestic mirrors for these exact files:\r\n  ↳ 中文 Thought for 4s\r\n  ⎿  raw.githubusercontent.com / fastly.jsdelivr.net\x1b[1;3H"
                    .as_bytes(),
            );
            let copy = terminal.selection_text(0, 0, 2, 60);
            setup(&harness, detached, &mut terminal);
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                publish(ui, &mut terminal);
                harness.settle();
                let pane = ui.get_terminal_panes().row_data(0).unwrap();
                let runs = pane.terminal.render_lines.row_data(0).unwrap().runs;
                let prefix = runs.iter().find(|run| run.text == "⎿").unwrap();
                assert_eq!((prefix.column, prefix.cells), (2, 1));
                assert!(!prefix.symbol_path.is_empty());
                assert!(prefix.symbol_stroke);
                assert_eq!(prefix.foreground, slint::Color::from_rgb_u8(230, 190, 70));
                let branch = pane.terminal.render_lines.row_data(1).unwrap().runs;
                let branch = branch.iter().find(|run| run.text == "↳").unwrap();
                assert!(!branch.symbol_path.is_empty());
                assert!(branch.symbol_stroke);
                assert!(terminal_text_items(ui, "↳").is_empty());
                assert_eq!(terminal.selection_text(0, 0, 2, 60), copy);
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("Hermes nested-output typography regression");
    }
}

fn register_advance_fixture(family: &str, character: char, extra_advance: u16) {
    use slint::fontique_012::fontique;
    let mut collection = slint::fontique_012::shared_collection();
    let mut cache = fontique::SourceCache::default();
    let mut glyph = None;
    {
        let mut query = collection.query(&mut cache);
        query.set_families(["JetBrains Mono"]);
        query.matches_with(|font| {
            glyph = font.charmap().and_then(|map| map.map(character as u32));
            fontique::QueryStatus::Stop
        });
    }
    let mut data = include_bytes!(concat!(
        env!("AXSSH_REPO_ROOT"),
        "/assets/fonts/JetBrainsMono-Regular.ttf"
    ))
    .to_vec();
    let u16_at =
        |data: &[u8], offset| u16::from_be_bytes(data[offset..offset + 2].try_into().unwrap());
    let u32_at =
        |data: &[u8], offset| u32::from_be_bytes(data[offset..offset + 4].try_into().unwrap());
    let table = |tag: &[u8]| {
        (0..usize::from(u16_at(&data, 4)))
            .find_map(|index| {
                let offset = 12 + index * 16;
                (&data[offset..offset + 4] == tag).then(|| u32_at(&data, offset + 8) as usize)
            })
            .unwrap()
    };
    let metrics = table(b"hmtx");
    let count = usize::from(u16_at(&data, table(b"hhea") + 34));
    let glyph = glyph.unwrap() as usize;
    assert!(glyph < count);
    let offset = metrics + 4 * glyph;
    let advance = u16_at(&data, offset) + extra_advance;
    data[offset..offset + 2].copy_from_slice(&advance.to_be_bytes());
    // This fixture retains the monospace metadata but has a deliberately
    // different real advance; the UI must measure rather than trust the flag.
    collection.register_fonts(
        fontique::Blob::new(Arc::new(data)),
        Some(fontique::FontInfoOverride {
            family_name: Some(family),
            ..Default::default()
        }),
    );
}

#[test]
fn proportional_terminal_fonts_fall_back_without_mutating_the_selected_family() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(b"monospace-fixture");
            setup(&harness, detached, &mut terminal);
            assert_eq!(
                text_family(&text_item(ui, "monospace-fixture")),
                "JetBrains Mono"
            );
            register_advance_fixture("AxSSH Proportional Fixture", 'i', 200);
            ui.set_terminal_font_family("AxSSH Proportional Fixture".into());
            publish(ui, &mut terminal);
            harness.settle();
            assert_eq!(ui.get_terminal_font_family(), "AxSSH Proportional Fixture");
            assert_probe_family(ui, "AxSSH Proportional Fixture");
            assert_eq!(
                text_family(&text_item(ui, "monospace-fixture")),
                "JetBrains Mono"
            );
            ui.set_terminal_font_family("Maple Mono NF CN".into());
            publish(ui, &mut terminal);
            harness.settle();
            assert_probe_family(ui, "Maple Mono NF CN");
            assert_eq!(
                ui.get_terminal_panes()
                    .row_data(0)
                    .unwrap()
                    .terminal
                    .font_family,
                "Maple Mono NF CN"
            );
            assert_eq!(
                text_family(&text_item(ui, "monospace-fixture")),
                "Maple Mono NF CN"
            );
            ui.hide().unwrap();
        })
        .join()
        .expect("actual monospace measurement regression");
    }
}

// Shape the item's actual properties in its real Slint font context and inspect
// font bytes, collection index and glyph IDs, not just the requested family.
fn assert_text_shaping(ui: &AppWindow, item: &ItemRc, expected: &str, size: i32) {
    use i_slint_core::textlayout::sharedparley::parley;
    use slint::fontique_012::fontique;
    let text = item.downcast::<ComplexText>().unwrap();
    let text = text.as_pin_ref();
    let value = ComplexText::FIELD_OFFSETS.text().apply_pin(text).get();
    let pixel_size = ComplexText::FIELD_OFFSETS.font_size().apply_pin(text).get();
    assert!(
        (pixel_size.get() - size as f32).abs() < 0.001,
        "expected the configured terminal font size"
    );
    let weight = ComplexText::FIELD_OFFSETS
        .font_weight()
        .apply_pin(text)
        .get();
    let italic = ComplexText::FIELD_OFFSETS
        .font_italic()
        .apply_pin(text)
        .get();
    let ctx = WindowInner::from_pub(ui.window()).context();
    let mut fonts = ctx.font_context().borrow_mut();
    let mut expected_font = None;
    {
        let fonts = &mut fonts.inner;
        let mut query = fonts.collection.query(&mut fonts.source_cache);
        query.set_families([expected]);
        query.set_attributes(fontique::Attributes {
            weight: fontique::FontWeight::new(weight as f32),
            style: if italic {
                fontique::FontStyle::Italic
            } else {
                fontique::FontStyle::Normal
            },
            ..Default::default()
        });
        query.matches_with(|font| {
            expected_font = Some(font.clone());
            fontique::QueryStatus::Stop
        });
    }
    let expected_font = expected_font.unwrap();
    let mut layouts = parley::LayoutContext::<()>::new();
    let family = text_family(item);
    let mut builder = layouts.ranged_builder(&mut fonts.inner, value.as_str(), 1.0, false);
    builder.push_default(parley::StyleProperty::FontFamily(
        parley::FontFamily::Single(parley::FontFamilyName::named(family.as_str())),
    ));
    builder.push_default(parley::StyleProperty::FontSize(pixel_size.get()));
    builder.push_default(parley::StyleProperty::FontWeight(parley::FontWeight::new(
        weight as f32,
    )));
    builder.push_default(parley::StyleProperty::FontStyle(if italic {
        parley::FontStyle::Italic
    } else {
        parley::FontStyle::Normal
    }));
    let mut layout = builder.build(value.as_str());
    layout.break_all_lines(None);
    let runs = layout
        .lines()
        .flat_map(|line| line.runs())
        .collect::<Vec<_>>();
    assert_eq!(runs.len(), 1);
    assert!(
        runs[0].font().data.as_ref() == expected_font.blob.as_ref(),
        "actual font must be {expected}, requested {family}"
    );
    assert_eq!(runs[0].font().index, expected_font.index);
    assert!(
        runs[0]
            .clusters()
            .all(|cluster| cluster.glyphs().all(|glyph| glyph.id != 0))
    );
}

#[test]
fn osc_sized_shortcut_modifiers_use_selected_fonts_without_changing_cells() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            setup(&harness, detached, &mut terminal);
            register_advance_fixture("AxSSH Selected Shortcut Fixture", '⌘', 600);
            for (family, cell_advance) in [("JetBrains Mono", 0.6), ("AxSSH Selected Shortcut Fixture", 0.6)] {
                ui.set_terminal_font_family(family.into());
                for size in [12, 24] {
                    ui.set_terminal_font_size(size);
                    for compact in [false, true] {
                        ui.set_terminal_compact_rendering(compact);
                        for sgr in ["0", "1", "3", "1;3"] {
                            terminal.process(format!("\x1b[H\x1b[{sgr}m\x1b]66;n=1:d=2:w=1;⌘\x07S\x1b[0m\r\n\x1b[{sgr}m\x1b]66;n=1:d=2:w=1;⌃\x07g\x1b[0m\x1b[2 q\x1b[3;1H").as_bytes());
                            publish(ui, &mut terminal);
                            harness.settle();
                            let cell_width = size as f32 * cell_advance;
                            for (glyph, letter) in [("⌘", "S"), ("⌃", "g")] {
                                let item = text_item(ui, glyph);
                                assert_text_shaping(ui, &item, family, size / 2);
                                let text = item.downcast::<ComplexText>().unwrap();
                                let advance = harness.window.renderer().text_size(
                                    text.as_pin_ref(), &item, None, TextWrap::NoWrap,
                                ).width;
                                assert!(item.geometry().size.width + 0.02 >= advance, "native advance must not be clipped to one cell");
                                let next = text_item(ui, letter).map_to_window(Default::default()).x;
                                assert!((next - item.map_to_window(Default::default()).x - cell_width).abs() < 0.02);
                            }
                            let pane = ui.get_terminal_panes().row_data(0).unwrap();
                            for row in [0, 1] {
                                let run = pane.terminal.render_lines.row_data(row).unwrap().runs.row_data(0).unwrap();
                                assert_eq!((run.column, run.cells), (0, 1));
                                assert!(run.fill_path.is_empty() && run.light_path.is_empty() && run.heavy_path.is_empty());
                            }
                            assert_eq!(terminal.selection_text(0, 0, 1, 1), "⌘S\n⌃g");
                            assert_eq!(terminal.snapshot().cursor_column, 0);
                        }
                    }
                }
            }
            ui.hide().unwrap();
        }).join().expect("selected shortcut typography regression");
    }
}

#[test]
fn shortcut_font_choices_refresh_after_registration_without_replacing_text_models() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(
                "\x1b]66;n=1:d=2:w=1;⌘\x07S\r\n\x1b]66;n=1:d=2:w=1;⌃\x07g\x1b[2 q\x1b[3;1H"
                    .as_bytes(),
            );
            setup(&harness, detached, &mut terminal);
            ui.set_terminal_font_family("AxSSH Late Shortcut Fixture".into());
            ui.set_terminal_font_size(24);
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                publish(ui, &mut terminal);
                harness.settle();
                assert_ne!(
                    text_family(&text_item(ui, "⌘")),
                    "AxSSH Late Shortcut Fixture"
                );
            }
            let before = ui
                .get_terminal_panes()
                .row_data(0)
                .unwrap()
                .terminal
                .render_lines;
            register_advance_fixture("AxSSH Late Shortcut Fixture", '⌘', 600);
            set_font_registry_generation(ui, ui.get_font_registry_generation() + 1);
            publish(ui, &mut terminal);
            for size in [12, 24] {
                ui.set_terminal_font_size(size);
                for compact in [false, true] {
                    ui.set_terminal_compact_rendering(compact);
                    publish(ui, &mut terminal);
                    harness.settle();
                    assert_text_shaping(
                        ui,
                        &text_item(ui, "⌘"),
                        "AxSSH Late Shortcut Fixture",
                        size / 2,
                    );
                    assert_text_shaping(
                        ui,
                        &text_item(ui, "⌃"),
                        "AxSSH Late Shortcut Fixture",
                        size / 2,
                    );
                    assert_eq!(
                        ui.get_terminal_panes()
                            .row_data(0)
                            .unwrap()
                            .terminal
                            .render_lines,
                        before
                    );
                }
            }
            assert_eq!(terminal.selection_text(0, 0, 1, 1), "⌘S\n⌃g");
            ui.hide().unwrap();
        })
        .join()
        .expect("shortcut registration invalidation");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn shortcut_native_fonts_keep_selected_menlo_and_use_platform_fallbacks_in_both_windows() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            use slint::fontique_012::fontique;
            // Inspect an untouched system collection, not AxSSH's overridden
            // Common/Han list. Fontique's native generic is not always Menlo.
            let mut native = fontique::Collection::new(fontique::CollectionOptions {
                shared: false,
                system_fonts: true,
            });
            let mut ids = native
                .generic_families(fontique::GenericFamily::Monospace)
                .collect::<Vec<_>>();
            for script in [*b"Zyyy", *b"Hani"] {
                ids.extend(native.fallback_families(fontique::FallbackKey::new(
                    fontique::Script::from_bytes(script),
                    None,
                )));
            }
            let mut cache = fontique::SourceCache::default();
            let mut expected = Vec::new();
            for character in ['⌃', '⌘'] {
                let mut family_id = None;
                {
                    let mut query = native.query(&mut cache);
                    query.set_families(ids.iter().copied());
                    query.matches_with(|font| {
                        if font
                            .charmap()
                            .and_then(|map| map.map(character as u32))
                            .is_some_and(|glyph| glyph != 0)
                        {
                            family_id = Some(font.family.0);
                            fontique::QueryStatus::Stop
                        } else {
                            fontique::QueryStatus::Continue
                        }
                    });
                }
                expected.push(
                    family_id
                        .and_then(|id| native.family_name(id).map(str::to_owned))
                        .unwrap_or_else(|| "JetBrains Mono".to_owned()),
                );
            }
            println!("shortcut native fallback before background discovery: {expected:?}");
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process(
                "\x1b]66;n=1:d=2:w=1;⌘\x07S\r\n\x1b]66;n=1:d=2:w=1;⌃\x07g\x1b[2 q\x1b[3;1H"
                    .as_bytes(),
            );
            setup(&harness, detached, &mut terminal);
            for family in ["Menlo", "Iosevka Term"] {
                ui.set_terminal_font_family(family.into());
                for size in [12, 24] {
                    ui.set_terminal_font_size(size);
                    for compact in [false, true] {
                        ui.set_terminal_compact_rendering(compact);
                        publish(ui, &mut terminal);
                        harness.settle();
                        for (index, glyph) in ["⌃", "⌘"].iter().enumerate() {
                            let expected_family = if family == "Menlo" {
                                "Menlo"
                            } else {
                                &expected[index]
                            };
                            assert_text_shaping(
                                ui,
                                &text_item(ui, glyph),
                                expected_family,
                                size / 2,
                            );
                        }
                    }
                }
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("native shortcut fallback in main/detached windows");
    }
}

#[test]
fn fallback_glyph_paint_bounds_follow_shaping_without_changing_terminal_columns() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process("🖥  A\r\n⚠  B\r\nΩ  C\r\n!".as_bytes());
            setup(&harness, detached, &mut terminal);
            // Ω is a primary-font glyph with no production special case. Its
            // doubled advance exercises the same generic path on every OS,
            // even when a CI image has no system emoji font installed.
            register_advance_fixture("AxSSH Wide Glyph Fixture", 'Ω', 600);
            let copy = terminal.selection_text(0, 0, 3, 3);
            let cursor = terminal.snapshot();
            let mut exercised_wide_fixture = false;
            for family in ["JetBrains Mono", "AxSSH Wide Glyph Fixture"] {
                ui.set_terminal_font_family(family.into());
                for size in [12, 24] {
                    ui.set_terminal_font_size(size);
                    for compact in [false, true] {
                        ui.set_terminal_compact_rendering(compact);
                        publish(ui, &mut terminal);
                        harness.settle();
                        let pane = ui.get_terminal_panes().row_data(0).unwrap();
                        for (row, glyph, marker) in
                            [(0, "🖥", "  A"), (1, "⚠", "  B"), (2, "Ω", "  C")]
                        {
                            let item = text_item(ui, glyph);
                            let advance = text_width(&harness, &item);
                            let allocated = item.geometry().size.width;
                            let marker_item = text_item(ui, marker);
                            let cell_width = marker_item.map_to_window(Default::default()).x
                                - item.map_to_window(Default::default()).x;
                            assert!((cell_width - size as f32 * 0.6).abs() < 0.02,
                                "following text must keep its protocol column");
                            let run = pane.terminal.render_lines.row_data(row).unwrap()
                                .runs.row_data(0).unwrap();
                            assert_eq!((run.column, run.cells), (0, 1), "{glyph}");
                            assert!(allocated + 0.01 >= advance,
                                "{glyph}: glyph advance {advance} exceeds paint width {allocated}; \
                                 logical cell width {cell_width}, family {family}, size {size}, compact {compact}");
                            assert!(allocated <= cell_width + advance.ceil() + 0.01);
                            if family == "AxSSH Wide Glyph Fixture" && glyph == "Ω" {
                                assert_eq!(text_family(&item), family);
                                assert!(advance > 1.9 * cell_width);
                                exercised_wide_fixture = true;
                            }
                        }
                        let after = terminal.snapshot();
                        assert_eq!((after.cursor_row, after.cursor_column),
                            (cursor.cursor_row, cursor.cursor_column));
                        assert_eq!(terminal.selection_text(0, 0, 3, 3), copy);
                    }
                }
            }
            assert!(exercised_wide_fixture);
            ui.hide().unwrap();
        }).join().expect("generic fallback paint bounds regression");
    }
}

#[test]
fn late_font_registration_refreshes_existing_text_metrics_and_paint_bounds() {
    for detached in [false, true] {
        std::thread::spawn(move || {
            let harness = LayoutTestHarness::new();
            let ui = &harness.ui;
            let mut terminal = TerminalModel::new(80, 24, 10);
            terminal.process("Ω  A".as_bytes());
            setup(&harness, detached, &mut terminal);
            ui.set_terminal_font_family("AxSSH Late Wide Fixture".into());
            ui.set_terminal_font_size(12);
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                publish(ui, &mut terminal);
                harness.settle();
                // Populate both the renderer's shaping cache and the item's
                // preferred-width binding before the requested face exists.
                let item = text_item(ui, "Ω");
                assert!(text_width(&harness, &item) > 0.0);
            }
            let generation = ui.get_font_registry_generation();
            register_advance_fixture("AxSSH Late Wide Fixture", 'Ω', 600);
            set_font_registry_generation(ui, generation + 1);
            // Match the loader's completion refresh; the snapshot text is
            // unchanged and stable run models remain reusable.
            publish(ui, &mut terminal);
            for compact in [false, true] {
                ui.set_terminal_compact_rendering(compact);
                harness.settle();
                let item = text_item(ui, "Ω");
                assert_eq!(text_family(&item), "AxSSH Late Wide Fixture");
                let width = text_width(&harness, &item);
                assert!((width - 14.4).abs() < 0.02, "cached advance: {width}");
                assert!(item.geometry().size.width + 0.01 >= width);
            }
            ui.hide().unwrap();
        })
        .join()
        .expect("late font registration must refresh existing items");
    }
}

#[test]
fn osc_extensions_fractional_size_reaches_slint_without_merging_cells() {
    std::thread::spawn(|| {
        let harness = LayoutTestHarness::new();
        let ui = &harness.ui;
        let mut terminal = TerminalModel::new(20, 3, 10);
        terminal.process(b"a\x1b]66;n=1:d=2:w=1:h=2:v=1;bc\x07d");
        publish(ui, &mut terminal);
        let pane = ui.get_terminal_panes().row_data(0).unwrap();
        let row = pane.terminal.render_lines.row_data(0).unwrap();
        assert_eq!(row.runs.row_count(), 3);
        let run = row.runs.row_data(1).unwrap();
        assert_eq!((run.column, run.cells, run.text.as_str()), (1, 1, "bc"));
        assert!(run.sized_text);
        assert_eq!(
            (run.text_scale, run.text_offset_x, run.text_offset_y),
            (0.5, 0.25, 0.5)
        );
        let following = row.runs.row_data(2).unwrap();
        assert_eq!((following.column, following.text.trim_end()), (2, "d"));
    })
    .join()
    .expect("fractional terminal size presentation");
}
