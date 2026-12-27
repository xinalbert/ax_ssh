//! Font-independent terminal geometry with a 128-unit cell width.

use std::fmt::Write as _;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct GlyphPaths {
    pub(crate) fill: String,
    pub(crate) light: String,
    pub(crate) heavy: String,
    pub(crate) symbol: String,
    pub(crate) symbol_stroke: bool,
    pub(crate) symbol_braille: bool,
    pub(crate) opacity: f32,
}

impl GlyphPaths {
    pub(crate) fn is_empty(&self) -> bool {
        self.fill.is_empty()
            && self.light.is_empty()
            && self.heavy.is_empty()
            && self.symbol.is_empty()
    }

    pub(super) fn append(&mut self, character: char, column: usize) -> bool {
        let x = column * 128;
        if let Some(edges) = box_edges(character) {
            for (index, (end_x, end_y)) in [(0, 64), (128, 64), (64, 0), (64, 128)]
                .into_iter()
                .enumerate()
            {
                let weight = (edges >> (index * 2)) & 3;
                if weight == 0 {
                    continue;
                }
                let target = if weight == 2 {
                    &mut self.heavy
                } else {
                    &mut self.light
                };
                line(target, x as i32 + 64, 64, x as i32 + end_x, end_y);
            }
            self.opacity = 1.0;
            return true;
        }
        if double_box(character, |points| {
            for (i, &(px, py)) in points.iter().enumerate() {
                let command = if i == 0 { 'M' } else { 'L' };
                let result = write!(self.light, "{command} {} {py} ", x as i32 + px);
                debug_assert!(result.is_ok());
            }
        }) {
            self.opacity = 1.0;
            return true;
        }
        if let Some((right, down)) = match character {
            '╭' => Some((true, true)),
            '╮' => Some((false, true)),
            '╯' => Some((false, false)),
            '╰' => Some((true, false)),
            _ => None,
        } {
            let x = x as i32 + 64;
            let (end_x, bend_x) = if right {
                (x + 64, x + 32)
            } else {
                (x - 64, x - 32)
            };
            let (end_y, bend_y) = if down { (128, 96) } else { (0, 32) };
            let result = write!(
                self.light,
                "M {x} {end_y} V {bend_y} Q {x} 64 {bend_x} 64 H {end_x} "
            );
            debug_assert!(result.is_ok());
            self.opacity = 1.0;
            return true;
        }
        if let Some((count, direction)) = match character {
            '┄'..='┇' => Some((3, character as u32 - '┄' as u32)),
            '┈'..='┋' => Some((4, character as u32 - '┈' as u32)),
            '╌'..='╏' => Some((2, character as u32 - '╌' as u32)),
            _ => None,
        } {
            let heavy = direction & 1 != 0;
            let target = if heavy {
                &mut self.heavy
            } else {
                &mut self.light
            };
            append_dashed_box(target, x as i32, count, direction & 2 != 0, heavy);
            self.opacity = 1.0;
            return true;
        }
        if block_rects(
            character,
            |left: usize, top: usize, width: usize, height: usize| {
                // Formatting into an owned String cannot fail.
                self.fill.push_str(&format!(
                    "M {} {} h {} v {} h -{} Z ",
                    x + left,
                    top,
                    width,
                    height,
                    width
                ));
            },
        ) {
            self.opacity = block_opacity(character);
            return true;
        }

        match character as u32 {
            0xe0b0 => self
                .fill
                .push_str(&format!("M {x} 0 l 128 64 l -128 64 Z ")),
            0xe0b1 => self.light.push_str(&format!("M {x} 0 l 128 64 l -128 64 ")),
            0xe0b2 => self
                .fill
                .push_str(&format!("M {} 0 l -128 64 l 128 64 Z ", x + 128)),
            0xe0b3 => self
                .light
                .push_str(&format!("M {} 0 l -128 64 l 128 64 ", x + 128)),
            0xe0b4 => self.fill.push_str(&format!(
                "M {x} 0 Q {} 0 {} 64 Q {} 128 {x} 128 Z ",
                x + 128,
                x + 128,
                x + 128
            )),
            0xe0b5 => self.light.push_str(&format!(
                "M {x} 0 Q {} 0 {} 64 Q {} 128 {x} 128 ",
                x + 128,
                x + 128,
                x + 128
            )),
            0xe0b6 => self.fill.push_str(&format!(
                "M {} 0 Q {x} 0 {x} 64 Q {x} 128 {} 128 Z ",
                x + 128,
                x + 128
            )),
            0xe0b7 => self.light.push_str(&format!(
                "M {} 0 Q {x} 0 {x} 64 Q {x} 128 {} 128 ",
                x + 128,
                x + 128
            )),
            _ => return false,
        }
        self.opacity = 1.0;
        true
    }

    pub(super) fn set_symbol(&mut self, text: &str) -> bool {
        let character = text.strip_suffix('\u{fe0e}').unwrap_or(text);
        let mut scalars = character.chars();
        let (Some(scalar), None) = (scalars.next(), scalars.next()) else {
            return false;
        };
        if ('\u{2800}'..='\u{28ff}').contains(&scalar) {
            let value = scalar as u32 - 0x2800;
            // In the 128 × 192 view box, the 36-unit dots leave 8 units
            // between columns and 12 units between rows.
            for (bit, (x, y)) in [
                (42, 24),
                (42, 72),
                (42, 120),
                (86, 24),
                (86, 72),
                (86, 120),
                (42, 168),
                (86, 168),
            ]
            .into_iter()
            .enumerate()
            {
                if value & (1 << bit) != 0 {
                    circle(&mut self.symbol, x, y, 18, true);
                }
            }
            if value == 0 {
                self.symbol.push_str("M 64 96 ");
            }
            self.symbol_braille = true;
            self.opacity = 1.0;
            return true;
        }
        if let Some((path, stroke)) = arrow_path(scalar).or_else(|| keyboard_path(scalar)) {
            self.symbol.push_str(path);
            self.symbol_stroke = stroke;
            self.opacity = 1.0;
            return true;
        }
        if let Some(stroke) = geometric_circle(&mut self.symbol, character) {
            self.symbol_stroke = stroke;
            self.opacity = 1.0;
            return true;
        }
        match character {
            "↰" => bent_arrow(
                &mut self.symbol,
                &[(109, 105), (109, 28), (19, 28)],
                (-1, 0),
            ),
            "↱" => bent_arrow(&mut self.symbol, &[(19, 105), (19, 28), (109, 28)], (1, 0)),
            "↲" => bent_arrow(
                &mut self.symbol,
                &[(109, 19), (109, 100), (19, 100)],
                (-1, 0),
            ),
            "⎿" => {
                stroked_path(&mut self.symbol, "M 29 29 L 29 99 L 99 99");
            }
            "↳" => bent_arrow(&mut self.symbol, &[(19, 19), (19, 100), (109, 100)], (1, 0)),
            "↴" => bent_arrow(&mut self.symbol, &[(19, 28), (109, 28), (109, 109)], (0, 1)),
            _ => return false,
        }
        self.symbol_stroke = true;
        self.opacity = 1.0;
        true
    }
}

pub(super) fn keyboard_path(character: char) -> Option<(&'static str, bool)> {
    let outline = match character {
        '⌘' => concat!(
            "M 44 103 V 25 A 19 19 0 1 0 25 44 H 103 A 19 19 0 1 0 84 25 ",
            "V 103 A 19 19 0 1 0 103 84 H 25 A 19 19 0 1 0 44 103 Z",
        ),
        '⌃' => "M 27 90 L 64 34 L 101 90",
        '⌥' => "M 13 22 H 37 L 89 106 H 115 M 80 22 H 115",
        '⇧' => "M 64 13 L 110 57 H 83 V 112 H 45 V 57 H 18 Z",
        '⇪' => "M 64 10 L 110 54 H 83 V 75 H 45 V 54 H 18 Z M 45 96 H 83 V 117 H 45 Z",
        '↵' => "M 105 20 V 77 H 18 M 42 53 L 18 77 L 42 101",
        '⏎' => {
            return Some((
                "M 12 78 L 51 44 V 65 H 83 Q 96 65 96 52 V 23 H 114 V 54 Q 114 91 83 91 H 51 V 112 Z",
                false,
            ));
        }
        '⌤' => "M 10 37 H 34 M 94 37 H 118 M 27 92 L 64 39 L 101 92",
        '⎋' => "M 25 71 A 40 40 0 1 0 70 24 M 59 62 L 30 33 M 30 55 V 33 H 52",
        '⌫' => {
            "M 12 64 L 46 29 H 110 Q 117 29 117 36 V 92 Q 117 99 110 99 H 46 Z M 58 49 L 88 79 M 58 79 L 88 49"
        }
        '⌦' => {
            "M 116 64 L 82 29 H 18 Q 11 29 11 36 V 92 Q 11 99 18 99 H 82 Z M 40 49 L 70 79 M 40 79 L 70 49"
        }
        '␣' => "M 26 87 V 110 H 102 V 87",
        '⎵' => "M 15 61 V 110 H 113 V 61",
        '⌨' => {
            return Some((
                concat!(
                    "M 20 25 H 108 L 122 103 H 6 Z ",
                    "M 29 39 H 47 V 54 H 27 Z M 55 39 H 73 V 54 H 55 Z M 81 39 H 99 L 101 54 H 81 Z ",
                    "M 25 61 H 46 V 76 H 22 Z M 54 61 H 74 V 76 H 54 Z M 82 61 H 103 L 106 76 H 82 Z ",
                    "M 34 84 H 94 V 94 H 34 Z",
                ),
                false,
            ));
        }
        _ => return None,
    };
    Some((outline, true))
}

pub(super) fn arrow_path(character: char) -> Option<(&'static str, bool)> {
    // Keep the basic arrows on the same 96-unit span in both directions.
    let outline = match character {
        '←' => "M 112 64 H 16 M 37 43 L 16 64 L 37 85",
        '↑' => "M 64 112 V 16 M 43 37 L 64 16 L 85 37",
        '→' => "M 16 64 H 112 M 91 43 L 112 64 L 91 85",
        '↓' => "M 64 16 V 112 M 43 91 L 64 112 L 85 91",
        '↔' => "M 16 64 H 112 M 37 43 L 16 64 L 37 85 M 91 43 L 112 64 L 91 85",
        '↕' => "M 64 16 V 112 M 43 37 L 64 16 L 85 37 M 43 91 L 64 112 L 85 91",
        '⟵' => "M 122 64 H 6 M 28 42 L 6 64 L 28 86",
        '⟶' => "M 6 64 H 122 M 100 42 L 122 64 L 100 86",
        '⟷' => "M 6 64 H 122 M 28 42 L 6 64 L 28 86 M 100 42 L 122 64 L 100 86",
        '⟸' => "M 122 53 H 17 M 122 75 H 17 M 28 42 L 6 64 L 28 86",
        '⟹' => "M 6 53 H 111 M 6 75 H 111 M 100 42 L 122 64 L 100 86",
        '⟺' => "M 17 53 H 111 M 17 75 H 111 M 28 42 L 6 64 L 28 86 M 100 42 L 122 64 L 100 86",
        '⤴' => "M 16 92 H 70 Q 90 92 90 72 V 22 M 70 42 L 90 22 L 110 42",
        '⤵' => "M 16 36 H 70 Q 90 36 90 56 V 106 M 70 86 L 90 106 L 110 86",
        '⟳' => "M 101 82 A 42 42 0 1 1 101 46 M 111 25 L 101 46 L 80 39",
        '⟲' => "M 27 82 A 42 42 0 1 0 27 46 M 17 25 L 27 46 L 48 39",
        '➜' => {
            return Some((
                concat!(
                    "M 20 53 H 81 V 38 Q 81 31 87 36 L 117 59 Q 124 64 117 69 ",
                    "L 87 92 Q 81 97 81 90 V 75 H 20 Q 9 75 9 64 Q 9 53 20 53 Z",
                ),
                false,
            ));
        }
        '➝' => return Some(("M 6 59 H 83 V 42 L 122 64 L 83 86 V 69 H 6 Z", false)),
        '➞' => return Some(("M 6 54 H 79 V 36 L 122 64 L 79 92 V 74 H 6 Z", false)),
        '➟' => {
            return Some((
                concat!(
                    "M 6 59 H 19 V 69 H 6 Z M 26 59 H 39 V 69 H 26 Z M 46 59 H 59 V 69 H 46 Z ",
                    "M 66 59 H 83 V 42 L 122 64 L 83 86 V 69 H 66 Z",
                ),
                false,
            ));
        }
        '➠' => {
            return Some((
                concat!(
                    "M 6 54 H 19 V 74 H 6 Z M 26 54 H 39 V 74 H 26 Z M 46 54 H 59 V 74 H 46 Z ",
                    "M 66 54 H 79 V 36 L 122 64 L 79 92 V 74 H 66 Z",
                ),
                false,
            ));
        }
        '➧' => return Some(("M 34 51 H 65 V 28 L 96 64 L 65 100 V 77 H 34 Z", false)),
        '➨' => {
            return Some((
                "M 6 48 H 74 Q 80 42 77 28 Q 95 52 122 64 Q 95 76 77 100 Q 80 86 74 80 H 6 Z",
                false,
            ));
        }
        _ => return None,
    };
    Some((outline, true))
}

fn geometric_circle(target: &mut String, character: &str) -> Option<bool> {
    const OUTER: i32 = 52;
    const INNER: i32 = 40;
    const TOP: (i32, i32) = (64, 64 - INNER);
    const RIGHT: (i32, i32) = (64 + INNER, 64);
    const BOTTOM: (i32, i32) = (64, 64 + INNER);
    const LEFT: (i32, i32) = (64 - INNER, 64);

    let radii: &[i32] = match character {
        "•" => &[38],
        "◦" => &[38, 26],
        "●" => &[OUTER],
        "○" => &[OUTER, INNER],
        "◉" => &[OUTER, INNER, 25],
        "◎" => &[OUTER, INNER, 25, 14],
        "◯" => &[59, 47],
        "⦿" => &[59, 47, 28],
        "⏺" => &[32],
        "◌" => {
            for (x, y) in [
                (64, 18),
                (87, 24),
                (104, 41),
                (110, 64),
                (104, 87),
                (87, 104),
                (64, 110),
                (41, 104),
                (24, 87),
                (18, 64),
                (24, 41),
                (41, 24),
            ] {
                circle(target, x, y, 6, true);
            }
            return Some(false);
        }
        "◍" => {
            circle(target, 64, 64, OUTER, true);
            circle(target, 64, 64, INNER, false);
            target.push_str(
                "M 43 33 h 9 v 62 h -9 Z M 59 25 h 10 v 78 h -10 Z M 76 33 h 9 v 62 h -9 Z ",
            );
            return Some(false);
        }
        "◐" | "◑" | "◒" | "◓" | "◔" | "◕" => {
            // Carve the unfilled sector out of the disk with a counterclockwise arc.
            let (from, to) = match character {
                "◐" => (BOTTOM, TOP),
                "◑" => (TOP, BOTTOM),
                "◒" => (RIGHT, LEFT),
                "◓" => (LEFT, RIGHT),
                "◔" => (TOP, RIGHT),
                _ => (TOP, LEFT),
            };
            circle(target, 64, 64, OUTER, true);
            let large_arc = u8::from(character == "◔");
            let result = write!(
                target,
                "M 64 64 L {} {} A {INNER} {INNER} 0 {large_arc} 0 {} {} Z ",
                from.0, from.1, to.0, to.1
            );
            debug_assert!(result.is_ok());
            return Some(false);
        }
        "◴" | "◵" | "◶" | "◷" => {
            const RADIUS: i32 = 56;
            let (dx, dy) = match character {
                "◴" => (-RADIUS, -RADIUS),
                "◵" => (-RADIUS, RADIUS),
                "◶" => (RADIUS, RADIUS),
                _ => (RADIUS, -RADIUS),
            };
            circle(target, 64, 64, RADIUS, true);
            let result = write!(target, "M {} 64 L 64 64 L 64 {} ", 64 + dx, 64 + dy);
            debug_assert!(result.is_ok());
            return Some(true);
        }
        _ => return None,
    };
    for (index, &radius) in radii.iter().enumerate() {
        // Alternate winding so the holes also work with nonzero fill.
        circle(target, 64, 64, radius, index % 2 == 0);
    }
    Some(false)
}

fn circle(target: &mut String, x: i32, y: i32, radius: i32, clockwise: bool) {
    let diameter = 2 * radius;
    let sweep = u8::from(clockwise);
    let result = write!(
        target,
        "M {} {y} a {radius} {radius} 0 1 {sweep} {diameter} 0 a {radius} {radius} 0 1 {sweep} -{diameter} 0 Z ",
        x - radius
    );
    debug_assert!(result.is_ok());
}

fn stroked_path(target: &mut String, path: &str) {
    target.push_str(path);
    target.push(' ');
}

fn bent_arrow(target: &mut String, points: &[(i32, i32)], direction: (i32, i32)) {
    let Some((&first, rest)) = points.split_first() else {
        return;
    };
    let mut result = write!(target, "M {} {} ", first.0, first.1);
    for &(x, y) in rest {
        result = write!(target, "L {x} {y} ");
        debug_assert!(result.is_ok());
    }
    let &(end_x, end_y) = rest.last().unwrap_or(&first);
    let (dx, dy) = direction;
    let head = 15;
    result = write!(
        target,
        "M {end_x} {end_y} l {} {} M {end_x} {end_y} l {} {} ",
        -head * (dx + dy),
        head * (dx - dy),
        -head * (dx - dy),
        -head * (dx + dy)
    );
    debug_assert!(result.is_ok());
}

fn line(target: &mut String, x: i32, y: i32, end_x: i32, end_y: i32) {
    // String's fmt::Write implementation cannot fail.
    let result = write!(target, "M {x} {y} L {end_x} {end_y} ");
    debug_assert!(result.is_ok());
}

fn append_dashed_box(target: &mut String, x: i32, count: i32, vertical: bool, heavy: bool) {
    // Both ends of each slot reserve space for the stroke's square caps.
    let inset = if heavy {
        128 / count * 7 / 16
    } else {
        128 / count / 3
    };
    for dash in 0..count {
        let start = dash * 128 / count + inset;
        let end = (dash + 1) * 128 / count - inset;
        if vertical {
            line(target, x + 64, start, x + 64, end);
        } else {
            line(target, x + start, 64, x + end, 64);
        }
    }
}

pub(crate) fn block_opacity(character: char) -> f32 {
    match character {
        '░' => 0.25,
        '▒' => 0.5,
        '▓' => 0.75,
        _ => 1.0,
    }
}

pub(crate) fn block_rects(
    character: char,
    mut rect: impl FnMut(usize, usize, usize, usize),
) -> bool {
    match character as u32 {
        0x2580 => rect(0, 0, 128, 64),
        0x2581..=0x2588 => {
            let height = (character as usize - 0x2580) * 128 / 8;
            rect(0, 128 - height, 128, height);
        }
        0x2589..=0x258f => rect(0, 0, (0x2590 - character as usize) * 128 / 8, 128),
        0x2590 => rect(64, 0, 64, 128),
        0x2591..=0x2593 => rect(0, 0, 128, 128),
        0x2594 => rect(0, 0, 128, 128 / 8),
        0x2595 => rect(128 - 128 / 8, 0, 128 / 8, 128),
        0x2596..=0x259f => {
            let masks = [4_u8, 8, 1, 13, 9, 7, 11, 2, 6, 14];
            let mask = masks[character as usize - 0x2596];
            for bit in 0..4 {
                if mask & (1 << bit) != 0 {
                    rect((bit % 2) * 64, (bit / 2) * 64, 64, 64);
                }
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn double_box(character: char, mut path: impl FnMut(&[(i32, i32)])) -> bool {
    let Some(edges) = double_box_edges(character) else {
        return false;
    };
    // Clockwise from up, with the counterclockwise rail first on each edge.
    // A terminal cell is taller than it is wide, so use a smaller Y offset.
    let rails = [
        [(48, 0), (80, 0)],
        [(128, 56), (128, 72)],
        [(80, 128), (48, 128)],
        [(0, 72), (0, 56)],
    ];
    let single = [
        (64, 0, 64, 56),
        (128, 64, 80, 64),
        (64, 128, 64, 72),
        (0, 64, 48, 64),
    ];
    let Some(mut previous) = edges.iter().rposition(|&edge| edge == 2) else {
        return false;
    };
    for (side, edge) in edges.into_iter().enumerate() {
        if edge == 1 {
            // A single branch stops at the nearest rail.
            let (from_x, from_y, to_x, to_y) = single[side];
            path(&[(from_x, from_y), (to_x, to_y)]);
        } else if edge == 2 {
            let (from_x, from_y) = rails[previous][1];
            let (to_x, to_y) = rails[side][0];
            if previous == side {
                // A lone double branch closes across the perpendicular single line.
                let (join_x, join_y) = if side % 2 == 0 {
                    (from_x, 64)
                } else {
                    (64, from_y)
                };
                let (exit_x, exit_y) = if side % 2 == 0 {
                    (to_x, 64)
                } else {
                    (64, to_y)
                };
                path(&[
                    (from_x, from_y),
                    (join_x, join_y),
                    (exit_x, exit_y),
                    (to_x, to_y),
                ]);
            } else if from_x == to_x || from_y == to_y {
                path(&[(from_x, from_y), (to_x, to_y)]);
            } else {
                let (bend_x, bend_y) = if previous % 2 == 0 {
                    (from_x, to_y)
                } else {
                    (to_x, from_y)
                };
                path(&[(from_x, from_y), (bend_x, bend_y), (to_x, to_y)]);
            }
            previous = side;
        }
    }
    true
}

fn double_box_edges(character: char) -> Option<[u8; 4]> {
    // Up, right, down, left. 1 = single rail, 2 = double rail.
    Some(match character {
        '═' => [0, 2, 0, 2],
        '║' => [2, 0, 2, 0],
        '╒' => [0, 2, 1, 0],
        '╓' => [0, 1, 2, 0],
        '╔' => [0, 2, 2, 0],
        '╕' => [0, 0, 1, 2],
        '╖' => [0, 0, 2, 1],
        '╗' => [0, 0, 2, 2],
        '╘' => [1, 2, 0, 0],
        '╙' => [2, 1, 0, 0],
        '╚' => [2, 2, 0, 0],
        '╛' => [1, 0, 0, 2],
        '╜' => [2, 0, 0, 1],
        '╝' => [2, 0, 0, 2],
        '╞' => [1, 2, 1, 0],
        '╟' => [2, 1, 2, 0],
        '╠' => [2, 2, 2, 0],
        '╡' => [1, 0, 1, 2],
        '╢' => [2, 0, 2, 1],
        '╣' => [2, 0, 2, 2],
        '╤' => [0, 2, 1, 2],
        '╥' => [0, 1, 2, 1],
        '╦' => [0, 2, 2, 2],
        '╧' => [1, 2, 0, 2],
        '╨' => [2, 1, 0, 1],
        '╩' => [2, 2, 0, 2],
        '╪' => [1, 2, 1, 2],
        '╫' => [2, 1, 2, 1],
        '╬' => [2, 2, 2, 2],
        _ => return None,
    })
}

pub(crate) fn box_edges(character: char) -> Option<u8> {
    // Two bits per edge: left, right, up, down. 1=light, 2=heavy.
    let edges = match character {
        '─' => [1, 1, 0, 0],
        '━' => [2, 2, 0, 0],
        '│' => [0, 0, 1, 1],
        '┃' => [0, 0, 2, 2],
        '┌' => [0, 1, 0, 1],
        '┍' => [0, 2, 0, 1],
        '┎' => [0, 1, 0, 2],
        '┏' => [0, 2, 0, 2],
        '┐' => [1, 0, 0, 1],
        '┑' => [2, 0, 0, 1],
        '┒' => [1, 0, 0, 2],
        '┓' => [2, 0, 0, 2],
        '└' => [0, 1, 1, 0],
        '┕' => [0, 2, 1, 0],
        '┖' => [0, 1, 2, 0],
        '┗' => [0, 2, 2, 0],
        '┘' => [1, 0, 1, 0],
        '┙' => [2, 0, 1, 0],
        '┚' => [1, 0, 2, 0],
        '┛' => [2, 0, 2, 0],
        '├' => [0, 1, 1, 1],
        '┝' => [0, 2, 1, 1],
        '┞' => [0, 1, 2, 1],
        '┟' => [0, 1, 1, 2],
        '┠' => [0, 1, 2, 2],
        '┡' => [0, 2, 2, 1],
        '┢' => [0, 2, 1, 2],
        '┣' => [0, 2, 2, 2],
        '┤' => [1, 0, 1, 1],
        '┥' => [2, 0, 1, 1],
        '┦' => [1, 0, 2, 1],
        '┧' => [1, 0, 1, 2],
        '┨' => [1, 0, 2, 2],
        '┩' => [2, 0, 2, 1],
        '┪' => [2, 0, 1, 2],
        '┫' => [2, 0, 2, 2],
        '┬' => [1, 1, 0, 1],
        '┭' => [2, 1, 0, 1],
        '┮' => [1, 2, 0, 1],
        '┯' => [2, 2, 0, 1],
        '┰' => [1, 1, 0, 2],
        '┱' => [2, 1, 0, 2],
        '┲' => [1, 2, 0, 2],
        '┳' => [2, 2, 0, 2],
        '┴' => [1, 1, 1, 0],
        '┵' => [2, 1, 1, 0],
        '┶' => [1, 2, 1, 0],
        '┷' => [2, 2, 1, 0],
        '┸' => [1, 1, 2, 0],
        '┹' => [2, 1, 2, 0],
        '┺' => [1, 2, 2, 0],
        '┻' => [2, 2, 2, 0],
        '┼' => [1, 1, 1, 1],
        '┽' => [2, 1, 1, 1],
        '┾' => [1, 2, 1, 1],
        '┿' => [2, 2, 1, 1],
        '╀' => [1, 1, 2, 1],
        '╁' => [1, 1, 1, 2],
        '╂' => [1, 1, 2, 2],
        '╃' => [2, 1, 2, 1],
        '╄' => [1, 2, 2, 1],
        '╅' => [2, 1, 1, 2],
        '╆' => [1, 2, 1, 2],
        '╇' => [2, 2, 2, 1],
        '╈' => [2, 2, 1, 2],
        '╉' => [2, 1, 2, 2],
        '╊' => [1, 2, 2, 2],
        '╋' => [2, 2, 2, 2],
        '╴' => [1, 0, 0, 0],
        '╵' => [0, 0, 1, 0],
        '╶' => [0, 1, 0, 0],
        '╷' => [0, 0, 0, 1],
        '╸' => [2, 0, 0, 0],
        '╹' => [0, 0, 2, 0],
        '╺' => [0, 2, 0, 0],
        '╻' => [0, 0, 0, 2],
        '╼' => [1, 2, 0, 0],
        '╽' => [0, 0, 1, 2],
        '╾' => [2, 1, 0, 0],
        '╿' => [0, 0, 2, 1],
        _ => return None,
    };
    Some(
        edges
            .into_iter()
            .enumerate()
            .fold(0, |bits, (index, edge)| bits | (edge << (index * 2))),
    )
}
