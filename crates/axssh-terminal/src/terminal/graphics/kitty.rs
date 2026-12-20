//! In-band Kitty graphics commands used for terminal previews.

use std::io::Cursor;
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageFormat, ImageReader, Limits};

use super::*;

const TRANSFER_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_TMUX_PACKETS: usize = 512;
pub(super) const PLACEHOLDER: char = '\u{10eeee}';

#[derive(Clone, Copy)]
struct Command {
    action: u8,
    mode: u8,
    delete: u8,
    format: u32,
    image: u32,
    placement: u32,
    columns: u16,
    rows: u16,
    width: u32,
    height: u32,
    quiet: u8,
    more: bool,
    keep_cursor: bool,
    virtual_placement: bool,
    continuation_only: bool,
}

impl Default for Command {
    fn default() -> Self {
        Self {
            action: b't',
            mode: b'd',
            delete: b'a',
            format: 32,
            image: 0,
            placement: 0,
            columns: 0,
            rows: 0,
            width: 0,
            height: 0,
            quiet: 0,
            more: false,
            keep_cursor: false,
            virtual_placement: false,
            continuation_only: true,
        }
    }
}

impl Command {
    fn parse(bytes: &[u8]) -> Option<(Self, &[u8])> {
        let split = bytes
            .iter()
            .position(|&byte| byte == b';')
            .unwrap_or(bytes.len());
        let control = std::str::from_utf8(&bytes[..split]).ok()?;
        let data = bytes.get(split + 1..).unwrap_or_default();
        let mut command = Self::default();
        for field in control.split(',').filter(|field| !field.is_empty()) {
            let (key, value) = field.split_once('=')?;
            let one = || match value.as_bytes() {
                [byte] => Some(*byte),
                _ => None,
            };
            let flag = || match value {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            };
            command.continuation_only &= matches!(key, "m" | "q");
            match key {
                "a" => command.action = one()?,
                "t" => command.mode = one()?,
                "d" => command.delete = one()?,
                "f" => command.format = value.parse().ok()?,
                "i" => command.image = value.parse().ok()?,
                "p" => command.placement = value.parse().ok()?,
                "c" => command.columns = value.parse().ok()?,
                "r" => command.rows = value.parse().ok()?,
                "s" => command.width = value.parse().ok()?,
                "v" => command.height = value.parse().ok()?,
                "q" => command.quiet = value.parse().ok().filter(|&quiet| quiet <= 2)?,
                "m" => command.more = flag()?,
                "C" => command.keep_cursor = flag()?,
                "U" => command.virtual_placement = flag()?,
                // Zero offset, crop and z order are the only supported values.
                "X" | "Y" | "x" | "y" | "w" | "h" | "z" if value == "0" => (),
                _ => return None,
            }
        }
        Some((command, data))
    }

    fn respond(self, events: &TerminalEventListener, status: &str) {
        if self.image == 0 || self.quiet == 2 || (self.quiet == 1 && status == "OK") {
            return;
        }
        let placement = if self.placement == 0 {
            String::new()
        } else {
            format!(",p={}", self.placement)
        };
        let reply = format!("\x1b_Gi={}{};{status}\x1b\\", self.image, placement);
        events.send_protocol_event(super::super::TerminalProtocolEvent::PtyWrite(
            reply.into_bytes(),
        ));
    }
}

pub(super) struct Transfer {
    command: Command,
    screen: usize,
    started: Instant,
    data: Vec<u8>,
}

impl TerminalGraphics {
    pub(super) fn kitty(
        &mut self,
        bytes: &[u8],
        term: &mut Terminal,
        metrics: Option<TerminalGridMetrics>,
        events: &TerminalEventListener,
    ) {
        let screen = screen_index(term);
        let Some((mut command, payload)) = Command::parse(bytes) else {
            self.kitty_transfer = None;
            return;
        };
        let mut data = Vec::new();
        let now = Instant::now();
        let mut started = now;
        if let Some(mut transfer) = self.kitty_transfer.take()
            && command.continuation_only
        {
            if transfer.screen != screen || now.duration_since(transfer.started) >= TRANSFER_TIMEOUT
            {
                return;
            }
            transfer.command.more = command.more;
            if command.quiet != 0 {
                transfer.command.quiet = command.quiet;
            }
            command = transfer.command;
            started = transfer.started;
            data = transfer.data;
        }
        if command.mode != b'd' {
            command.respond(events, "EINVAL:unsupported transmission medium");
            return;
        }
        if data.len() + payload.len() > MAX_STRING_BYTES {
            command.respond(events, "ENOSPC:transfer too large");
            return;
        }
        if command.more {
            if matches!(command.action, b't' | b'T') {
                data.extend_from_slice(payload);
                self.kitty_transfer = Some(Transfer {
                    command,
                    screen,
                    started,
                    data,
                });
            }
            return;
        }
        let encoded = if data.is_empty() {
            payload
        } else {
            data.extend_from_slice(payload);
            &data
        };
        let status = match command.action {
            b'q' => {
                if decode(command, encoded).is_some() {
                    "OK"
                } else {
                    "EINVAL:invalid image"
                }
            }
            b't' | b'T' => self.transmit_kitty(command, encoded, term, metrics),
            b'p' => self.display_kitty(command, term, metrics),
            b'd' => self.delete_kitty(command, screen),
            _ => "EINVAL:unsupported action",
        };
        command.respond(events, status);
    }

    fn transmit_kitty(
        &mut self,
        command: Command,
        data: &[u8],
        term: &mut Terminal,
        metrics: Option<TerminalGridMetrics>,
    ) -> &'static str {
        let Some(image) = decode(command, data) else {
            return "EINVAL:invalid image";
        };
        let image = Arc::new(image);
        let target = if command.action == b'T' {
            let Some(target) = placement(
                command.image,
                command.placement,
                Arc::clone(&image),
                command.columns,
                command.rows,
                metrics,
            ) else {
                return "EINVAL:invalid placement";
            };
            Some(target)
        } else {
            None
        };
        if command.image == 0
            && let Some(target) = target.as_ref()
            && !self.make_room_for_anonymous(screen_index(term), target)
        {
            return "ENOSPC:graphics budget exhausted";
        }
        let screen = &mut self.screens[screen_index(term)];
        screen.prune_placements();
        let replacing = command.image != 0 && screen.images.contains_key(&command.image);
        if command.image != 0 && !replacing && screen.images.len() >= MAX_IMAGES {
            return "ENOSPC:too many images";
        }
        let old_image_bytes = screen
            .images
            .get(&command.image)
            .map_or(0, |image| image.rgba.len());
        let (old_count, old_placement_bytes) =
            screen.replaced(|placement| command.image != 0 && placement.image_id == command.image);
        let needed = usize::from(command.image != 0) * image.rgba.len()
            + target
                .as_ref()
                .map_or(0, |placement| placement.image.rgba.len());
        if screen.bytes() - old_image_bytes - old_placement_bytes + needed > MAX_SCREEN_BYTES
            || screen.placements.len() + screen.virtual_placements.len() - old_count
                + usize::from(target.is_some())
                > MAX_PLACEMENTS
        {
            return "ENOSPC:graphics budget exhausted";
        }
        if command.image != 0 {
            screen.remove_placements(command.image, 0);
            screen.images.insert(command.image, image);
            self.damaged |= old_count != 0;
        }
        if let Some(target) = target {
            self.put_kitty_placement(command, target, term);
        }
        "OK"
    }

    fn display_kitty(
        &mut self,
        command: Command,
        term: &mut Terminal,
        metrics: Option<TerminalGridMetrics>,
    ) -> &'static str {
        let screen = &mut self.screens[screen_index(term)];
        screen.prune_placements();
        let Some(image) = screen.images.get(&command.image) else {
            return "ENOENT:image not found";
        };
        let Some(target) = placement(
            command.image,
            command.placement,
            Arc::clone(image),
            command.columns,
            command.rows,
            metrics,
        ) else {
            return "EINVAL:invalid placement";
        };
        let (old_count, old_bytes) = screen.replaced(|placement| {
            placement.image_id == command.image
                && placement.protocol_id == command.placement
                && (command.placement != 0
                    || placement.cells.is_none() && command.virtual_placement)
        });
        if screen.bytes() - old_bytes + target.image.rgba.len() > MAX_SCREEN_BYTES
            || screen.placements.len() + screen.virtual_placements.len() - old_count
                >= MAX_PLACEMENTS
        {
            return "ENOSPC:graphics budget exhausted";
        }
        if command.placement != 0 {
            screen.remove_placements(command.image, command.placement);
        } else if command.virtual_placement {
            screen.virtual_placements.remove(&(command.image, 0));
        }
        self.put_kitty_placement(command, target, term);
        "OK"
    }

    fn put_kitty_placement(&mut self, command: Command, target: Placement, term: &mut Terminal) {
        if command.virtual_placement {
            self.screens[screen_index(term)]
                .virtual_placements
                .insert((target.image_id, target.protocol_id), target);
            self.damaged = true;
        } else {
            let rows = target.rows;
            let columns = target.columns;
            self.place_at_cursor(term, target);
            if !command.keep_cursor {
                term.move_down(usize::from(rows));
                term.move_forward(usize::from(columns));
            }
        }
    }

    fn delete_kitty(&mut self, command: Command, screen: usize) -> &'static str {
        let screen = &mut self.screens[screen];
        match command.delete {
            b'a' | b'A' => {
                screen.remove_placements(0, 0);
                if command.delete == b'A' {
                    screen.images.retain(|id, _| {
                        screen
                            .virtual_placements
                            .range((*id, 0)..=(*id, u32::MAX))
                            .next()
                            .is_some()
                    });
                }
            }
            b'i' | b'I' if command.image != 0 => {
                screen.remove_placements(command.image, command.placement);
                if command.delete == b'I'
                    && screen
                        .replaced(|placement| placement.image_id == command.image)
                        .0
                        == 0
                {
                    screen.images.remove(&command.image);
                }
            }
            _ => return "EINVAL:unsupported delete selector",
        }
        self.damaged = true;
        "OK"
    }
}

impl GraphicsScreen {
    fn replaced(&self, matches: impl Fn(&Placement) -> bool) -> (usize, usize) {
        self.placements
            .values()
            .chain(self.virtual_placements.values())
            .filter(|placement| matches(placement))
            .fold((0, 0), |(count, bytes), placement| {
                (count + 1, bytes + placement.image.rgba.len())
            })
    }
}

fn decode(command: Command, encoded: &[u8]) -> Option<InlineImage> {
    let bytes = STANDARD.decode(encoded).ok()?;
    if command.format == 100 {
        let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(12 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().ok()?.into_rgba8();
        return Some(InlineImage {
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        });
    }
    let (width, height) = (command.width, command.height);
    if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
        return None;
    }
    let pixels = (width * height) as usize;
    let rgba = match command.format {
        24 if bytes.len() == pixels * 3 => {
            let (rgb, _) = bytes.as_chunks::<3>();
            rgb.iter()
                .flat_map(|&[red, green, blue]| [red, green, blue, 255])
                .collect()
        }
        32 if bytes.len() == pixels * 4 => bytes,
        _ => return None,
    };
    Some(InlineImage {
        width,
        height,
        rgba,
    })
}

pub(super) fn passthrough_packets(mut bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut packets = Vec::new();
    while !bytes.is_empty() {
        let packet = bytes.strip_prefix(b"\x1b_G")?;
        let end = packet.iter().position(|&byte| byte == 0x1b)?;
        if packets.len() == MAX_TMUX_PACKETS {
            return None;
        }
        packets.push(&packet[..end]);
        bytes = packet[end..].strip_prefix(b"\x1b\\")?;
    }
    Some(packets)
}

#[derive(Clone, Copy)]
pub(super) struct VirtualTile {
    pub(super) image: u32,
    pub(super) placement: u32,
    pub(super) row: u16,
    pub(super) column: u16,
}

pub(super) fn virtual_tile(cell: &Cell, previous: Option<VirtualTile>) -> Option<VirtualTile> {
    let color_id = |color| match color {
        Color::Spec(rgb) => u32::from_be_bytes([0, rgb.r, rgb.g, rgb.b]),
        Color::Indexed(index) => u32::from(index),
        _ => 0,
    };
    let low = color_id(cell.fg);
    let placement = cell.underline_color().map_or(0, color_id);
    let marks = cell.zerowidth().unwrap_or_default();
    let index = |i: usize| marks.get(i).copied().and_then(diacritics::index);
    let prev = previous
        .filter(|previous| previous.image & 0x00ff_ffff == low && previous.placement == placement);
    let row = index(0)
        .or_else(|| prev.map(|previous| previous.row))
        .unwrap_or(0);
    let prev = prev.filter(|previous| previous.row == row);
    let column = index(1)
        .or_else(|| prev.map(|previous| previous.column + 1))
        .unwrap_or(0);
    let high = index(2)
        .and_then(|mark| u8::try_from(mark).ok())
        .map(u32::from)
        .or_else(|| {
            prev.filter(|previous| previous.column + 1 == column)
                .map(|tile| tile.image >> 24)
        })
        .unwrap_or(0);
    Some(VirtualTile {
        image: (high << 24) | low,
        placement,
        row,
        column,
    })
}
