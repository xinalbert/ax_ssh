//! Font-independent terminal geometry with a 128-unit cell width.

use std::fmt::Write as _;

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::app) struct GlyphPaths {
    pub(in crate::app) fill: String,
    pub(in crate::app) light: String,
    pub(in crate::app) heavy: String,
    pub(in crate::app) symbol: String,
    pub(in crate::app) symbol_stroke: bool,
    pub(in crate::app) symbol_braille: bool,
    pub(in crate::app) opacity: f32,
}

impl GlyphPaths {
    pub(super) fn is_empty(&self) -> bool {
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
        let mut rect = |left: usize, top: usize, width: usize, height: usize| {
            // Formatting into an owned String cannot fail.
            self.fill.push_str(&format!(
                "M {} {} h {} v {} h -{} Z ",
                x + left,
                top,
                width,
                height,
                width
            ));
        };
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
        self.opacity = match character {
            '░' => 0.25,
            '▒' => 0.5,
            '▓' => 0.75,
            _ => 1.0,
        };
        true
    }

    pub(super) fn set_symbol(&mut self, text: &str) -> bool {
        let character = text.strip_suffix('\u{fe0e}').unwrap_or(text);
        if ('\u{2800}'..='\u{28ff}').contains(&character.chars().next().unwrap_or('\0'))
            && character.chars().count() == 1
        {
            let value = character.chars().next().unwrap_or('\0') as u32 - 0x2800;
            // The 128 × 192 view box separates the rows while keeping the dots round.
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
                    circle(&mut self.symbol, x, y, 14, true);
                }
            }
            if value == 0 {
                self.symbol.push_str("M 64 96 ");
            }
            self.symbol_braille = true;
            self.opacity = 1.0;
            return true;
        }
        let (outer, inner) = match character {
            "•" => (38, 0),
            "◦" => (38, 26),
            "●" => (38, 0),
            "○" => (38, 30),
            "⏺" => (32, 0),
            _ => (0, 0),
        };
        if outer > 0 {
            circle(&mut self.symbol, 64, 64, outer, true);
            if inner > 0 {
                // Opposite winding preserves the hole with nonzero fill.
                circle(&mut self.symbol, 64, 64, inner, false);
            }
            self.opacity = 1.0;
            return true;
        }
        match character {
            "⌃" => stroked_path(&mut self.symbol, "M 27 90 L 64 34 L 101 90"),
            "⌘" => stroked_path(
                &mut self.symbol,
                "M 61 47 C 48 47 27 20 27 34 C 27 47 45 64 61 64 M 67 47 C 80 47 101 20 101 34 C 101 47 83 64 67 64 M 61 65 C 48 65 27 108 27 94 C 27 81 45 64 61 64 M 67 65 C 80 65 101 108 101 94 C 101 81 83 64 67 64",
            ),
            "←" => arrow(&mut self.symbol, (109, 64), (19, 64)),
            "→" => arrow(&mut self.symbol, (19, 64), (109, 64)),
            "↑" => arrow(&mut self.symbol, (64, 109), (64, 19)),
            "↓" => arrow(&mut self.symbol, (64, 19), (64, 109)),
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
            "↵" => bent_arrow(&mut self.symbol, &[(109, 19), (19, 19), (19, 109)], (0, 1)),
            _ => return false,
        }
        self.symbol_stroke = true;
        self.opacity = 1.0;
        true
    }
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

fn arrow(target: &mut String, start: (i32, i32), end: (i32, i32)) {
    bent_arrow(
        target,
        &[start, end],
        ((end.0 - start.0).signum(), (end.1 - start.1).signum()),
    );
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

fn box_edges(character: char) -> Option<u8> {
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
