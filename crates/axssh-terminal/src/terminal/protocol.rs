//! AxSSH protocol behavior at the VTE dispatch boundary.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Hyperlink as CellHyperlink;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{
    Attr, CharsetIndex, ClearMode, CursorShape, CursorStyle, Handler, Hyperlink, KeyboardModes,
    KeyboardModesApplyBehavior, LineClearMode, LineSize, Mode, ModifyOtherKeys, NamedPrivateMode,
    PrivateMode, Rectangle, Rgb, StandardCharset, TabulationClearMode,
};
use axssh_core::terminal_dimensions::{TerminalGridMetrics, TerminalSize};

use super::{
    Event, EventListener, GridSizeQuery, MAX_HYPERLINK_URI_BYTES, MAX_OSC52_CLIPBOARD_BYTES,
    MouseCoordinateEncoding, TerminalEventListener, TerminalPointerShape, TerminalProtocolEvent,
    TerminalQueryColor, TerminalQueryPalette,
};

const MAX_HYPERLINK_ID_BYTES: usize = 256;
const MAX_OSC52_ENCODED_BYTES: usize = MAX_OSC52_CLIPBOARD_BYTES.div_ceil(3) * 4;

const SAVED_SWITCHES: [NamedPrivateMode; 12] = [
    NamedPrivateMode::CursorKeys,
    NamedPrivateMode::ColumnMode,
    NamedPrivateMode::ReverseVideo,
    NamedPrivateMode::Origin,
    NamedPrivateMode::LineWrap,
    NamedPrivateMode::BlinkingCursor,
    NamedPrivateMode::ShowCursor,
    NamedPrivateMode::LeftRightMargin,
    NamedPrivateMode::ReportFocusInOut,
    NamedPrivateMode::AlternateScroll,
    NamedPrivateMode::UrgencyHints,
    NamedPrivateMode::BracketedPaste,
];

const MOUSE_TRACKING_MODES: [(NamedPrivateMode, TermMode); 3] = [
    (
        NamedPrivateMode::ReportMouseClicks,
        TermMode::MOUSE_REPORT_CLICK,
    ),
    (
        NamedPrivateMode::ReportCellMouseMotion,
        TermMode::MOUSE_DRAG,
    ),
    (
        NamedPrivateMode::ReportAllMouseMotion,
        TermMode::MOUSE_MOTION,
    ),
];

#[derive(Default)]
pub(super) struct SavedPrivateModes {
    switches: [Option<bool>; SAVED_SWITCHES.len()],
    alternate_screen: Option<bool>,
    mouse_tracking: Option<TermMode>,
    mouse_encoding: Option<SavedMouseEncoding>,
}

#[derive(Clone, Copy)]
struct SavedMouseEncoding {
    encoding: MouseCoordinateEncoding,
    sgr_pixels: bool,
}

enum PrivateModeSlot {
    Switch(usize, NamedPrivateMode),
    AlternateScreen,
    Cursor,
    MouseTracking,
    MouseEncoding,
}

impl PrivateModeSlot {
    fn for_mode(mode: PrivateMode) -> Option<Self> {
        use NamedPrivateMode as Named;

        let slot = match mode {
            PrivateMode::Named(
                Named::SwapScreen
                | Named::SwapScreenAndClear
                | Named::SwapScreenAndSetRestoreCursor,
            ) => Self::AlternateScreen,
            PrivateMode::Unknown(1048) => Self::Cursor,
            PrivateMode::Named(
                Named::ReportMouseClicks
                | Named::ReportCellMouseMotion
                | Named::ReportAllMouseMotion,
            ) => Self::MouseTracking,
            PrivateMode::Named(Named::Utf8Mouse | Named::SgrMouse)
            | PrivateMode::Unknown(1015 | 1016) => Self::MouseEncoding,
            PrivateMode::Named(mode) => {
                let index = SAVED_SWITCHES
                    .iter()
                    .position(|&candidate| candidate == mode)?;
                Self::Switch(index, mode)
            }
            PrivateMode::Unknown(_) => return None,
        };
        Some(slot)
    }
}

#[derive(Default)]
pub(super) struct ExtendedMouseModes {
    urxvt: bool,
    sgr_pixels: bool,
}

impl ExtendedMouseModes {
    pub(super) fn coordinate_encoding(&self, mode: TermMode) -> MouseCoordinateEncoding {
        if mode.contains(TermMode::SGR_MOUSE) {
            if self.sgr_pixels {
                MouseCoordinateEncoding::SgrPixels
            } else {
                MouseCoordinateEncoding::Sgr
            }
        } else if self.urxvt {
            MouseCoordinateEncoding::Urxvt
        } else if mode.contains(TermMode::UTF8_MOUSE) {
            MouseCoordinateEncoding::Utf8
        } else {
            MouseCoordinateEncoding::Default
        }
    }
}

pub(super) struct ProtocolHandler<'a> {
    pub(super) term: &'a mut Term<TerminalEventListener>,
    pub(super) shell: &'a mut super::shell::ShellIntegration,
    pub(super) file_hyperlink_scope: u64,
    pub(super) pointer_shapes: &'a mut [TerminalPointerShape; 2],
    pub(super) notifications: &'a mut super::notifications::Notifications,
    pub(super) inline_images: &'a mut super::inline_images::InlineImages,
    pub(super) graphics: &'a mut super::graphics::TerminalGraphics,
    pub(super) mime_clipboard: &'a mut super::mime_clipboard::MimeClipboard,
    pub(super) file_transfer: &'a mut super::file_transfer::FileTransfer,
    pub(super) osc52_clipboard_enabled: bool,
    pub(super) events: &'a TerminalEventListener,
    pub(super) mouse_modes: &'a mut ExtendedMouseModes,
    pub(super) saved_private_modes: &'a mut SavedPrivateModes,
    pub(super) query_palette: &'a TerminalQueryPalette,
    pub(super) grid_metrics: &'a mut Option<TerminalGridMetrics>,
    pub(super) layout_size: TerminalSize,
    pub(super) selection_invalidation_revision: &'a mut u64,
}

impl ProtocolHandler<'_> {
    fn mark_blank_output_line(&mut self) {
        let Some(context) = self.shell.output_context() else {
            return;
        };
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let line = self.term.grid().cursor.point.line;
        if self.term.grid()[line][..]
            .iter()
            .all(|cell| cell.shell_context() == 0 && super::render::is_default_blank(cell))
        {
            self.term.grid_mut()[line][alacritty_terminal::index::Column(0)]
                .set_shell_context(context);
        }
    }

    fn update_shell_template(&mut self) {
        // A restored cursor may have a template from another command or page.
        let template = &self.term.grid().cursor.template;
        // File links in a TUI may need the shell directory from before it entered.
        let id = if self.term.mode().contains(TermMode::ALT_SCREEN)
            && !template
                .hyperlink()
                .is_some_and(|link| link.scope() == self.file_hyperlink_scope)
        {
            0
        } else {
            self.shell.current_id()
        };
        if template.shell_context() != id {
            self.term.grid_mut().cursor.template.set_shell_context(id);
        }
    }
}

// Forward the terminal actions implemented by the locked Alacritty core.
// Keep the list in sync with its Handler implementation on dependency upgrades.
macro_rules! forward_terminal_actions {
    ($(fn $method:ident($($argument:ident: $kind:ty),*);)*) => {
        $(fn $method(&mut self, $($argument: $kind),*) {
            self.term.$method($($argument),*);
        })*
    };
}

impl Handler for ProtocolHandler<'_> {
    fn graphics_start(&mut self, kind: alacritty_terminal::vte::GraphicsString) -> bool {
        self.graphics.start(kind);
        true
    }

    fn graphics_put(&mut self, byte: u8) {
        self.graphics.put(byte);
    }

    fn graphics_end(&mut self, complete: bool) {
        self.graphics.finish(
            complete,
            self.term,
            *self.grid_metrics,
            self.events,
            *self.query_palette,
        );
    }

    forward_terminal_actions! {
        fn set_title(title: Option<String>);
        fn set_cursor_style(style: Option<CursorStyle>);
        fn set_cursor_shape(shape: CursorShape);

        fn input_boundary();
        fn goto(line: i32, column: usize);
        fn goto_line(line: i32);
        fn goto_col(column: usize);
        fn insert_blank(count: usize);
        fn move_up(rows: usize);
        fn move_down(rows: usize);
        fn identify_terminal(intermediate: Option<char>);
        fn identify_vt52();
        fn set_vt52_mode(enabled: bool);
        fn vt52_cursor_address(row: u8, column: u8);
        fn device_status(status: usize);
        fn report_synchronized_output(enabled: bool);
        fn move_forward(columns: usize);
        fn move_backward(columns: usize);
        fn move_down_and_cr(rows: usize);
        fn move_up_and_cr(rows: usize);

        fn backspace();
        fn carriage_return();

        fn bell();
        fn substitute();

        fn set_horizontal_tabstop();
        fn scroll_up(rows: usize);
        fn scroll_down(rows: usize);
        fn insert_blank_lines(count: usize);
        fn delete_lines(count: usize);
        fn erase_chars(count: usize);
        fn delete_chars(count: usize);
        fn move_backward_tabs(count: u16);
        fn move_forward_tabs(count: u16);
        fn save_cursor_position();
        fn set_horizontal_margins(left: usize, right: Option<usize>);
        fn restore_cursor_position();
        fn set_character_protection(protected: bool);
        fn clear_line(mode: LineClearMode);
        fn clear_screen(mode: ClearMode);
        fn selective_clear_line(mode: LineClearMode);
        fn selective_clear_screen(mode: ClearMode);
        fn copy_rectangle(source: Rectangle, top: u16, left: u16);

        fn erase_rectangle(area: Rectangle, selective: bool);
        fn clear_tabs(mode: TabulationClearMode);
        fn soft_reset();
        fn reverse_index();
        fn terminal_attribute(attr: Attr);
        fn set_mode(mode: Mode);
        fn unset_mode(mode: Mode);
        fn report_mode(mode: Mode);
        fn set_scrolling_region(top: usize, bottom: Option<usize>);
        fn set_keypad_application_mode();
        fn unset_keypad_application_mode();
        fn set_active_charset(index: CharsetIndex);
        fn configure_charset(index: CharsetIndex, charset: StandardCharset);
        fn set_color(index: usize, color: Rgb);
        fn reset_color(index: usize);
        fn decaln();
        fn push_title();
        fn pop_title();
        fn text_area_size_chars();
        fn report_keyboard_mode();
        fn set_modify_other_keys(mode: ModifyOtherKeys);
        fn report_modify_other_keys();
        fn push_keyboard_mode(mode: KeyboardModes);
        fn pop_keyboard_modes(count: u16);
        fn set_keyboard_mode(mode: KeyboardModes, behavior: KeyboardModesApplyBehavior);
    }

    fn shell_integration(&mut self, params: &[&[u8]]) {
        if !self.term.mode().contains(TermMode::ALT_SCREEN) || matches!(params, [b"9", b"4", ..]) {
            self.shell.dispatch(params);
        }
    }

    fn set_mouse_cursor_icon(&mut self, shape: TerminalPointerShape) {
        let screen = usize::from(self.term.mode().contains(TermMode::ALT_SCREEN));
        self.pointer_shapes[screen] = shape;
    }

    fn osc_extension(&mut self, params: &[&[u8]]) {
        match params {
            [b"66", metadata, text @ ..] => {
                self.update_shell_template();
                super::text_size::display(self.term, metadata, text);
            }
            [b"1337", fields @ ..] => {
                self.update_shell_template();
                self.inline_images
                    .dispatch(self.term, fields, *self.grid_metrics);
            }
            [b"5113", fields @ ..] => {
                if let Some(response) = self.file_transfer.dispatch(fields) {
                    self.events
                        .send_protocol_event(TerminalProtocolEvent::PtyWrite(response));
                }
            }
            [b"5522", fields @ ..] => {
                if let Some(response) = self
                    .mime_clipboard
                    .dispatch(fields, self.osc52_clipboard_enabled)
                {
                    self.events.send_event(Event::PtyWrite(response));
                }
            }
            _ => {}
        }
    }

    fn desktop_notification(&mut self, params: &[&[u8]]) {
        if let Some(response) = self.notifications.dispatch(params) {
            self.events.send_event(Event::PtyWrite(response));
        }
    }

    fn input(&mut self, character: char) {
        self.update_shell_template();
        self.term.input(character);
    }

    fn linefeed(&mut self) {
        self.mark_blank_output_line();
        self.term.linefeed();
    }

    fn newline(&mut self) {
        self.mark_blank_output_line();
        self.term.newline();
    }

    fn put_tab(&mut self, count: u16) {
        self.update_shell_template();
        self.term.put_tab(count);
    }

    fn fill_rectangle(&mut self, area: Rectangle, character: char) {
        self.update_shell_template();
        self.term.fill_rectangle(area, character);
    }

    fn dynamic_color_sequence(&mut self, prefix: String, index: usize, terminator: &str) {
        let Rgb { r, g, b } = self.term.colors()[index]
            .unwrap_or_else(|| default_query_color(index, *self.query_palette));
        self.events.send_event(Event::PtyWrite(format!(
            "\x1b]{prefix};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}{terminator}"
        )));
    }

    fn cell_size_pixels(&mut self) {
        self.respond_grid_size(GridSizeQuery::Cell);
    }

    fn text_area_size_pixels(&mut self) {
        self.respond_grid_size(GridSizeQuery::TextArea);
    }

    fn clipboard_selection(&mut self, target: &[u8], data: &[u8], terminator: &str) {
        if !matches!(target, b"c" | b"") {
            return;
        }
        match data {
            b"?" => self.term.clipboard_load(b'c', terminator),
            encoded if encoded.len() <= MAX_OSC52_ENCODED_BYTES => {
                self.term.clipboard_store(b'c', encoded);
            }
            _ => (),
        }
    }

    fn set_hyperlink(&mut self, hyperlink: Option<Hyperlink>) {
        let bounded = hyperlink
            .filter(|link| link.uri.len() <= MAX_HYPERLINK_URI_BYTES)
            .map(|link| {
                let scope = if super::hyperlinks::is_file_link(&link.uri) {
                    self.file_hyperlink_scope
                } else {
                    0
                };
                let id = link
                    .id
                    .filter(|id| !id.is_empty() && id.len() <= MAX_HYPERLINK_ID_BYTES);
                CellHyperlink::new_scoped(id, link.uri, scope)
            });
        self.term.grid_mut().cursor.template.set_hyperlink(bounded);
    }

    fn set_line_size(&mut self, size: LineSize) {
        let line = self.term.grid().cursor.point.line;
        let previous = self.term.grid()[line].line_size;
        self.term.set_line_size(size);
        if self.term.grid()[line].line_size != previous {
            *self.selection_invalidation_revision =
                self.selection_invalidation_revision.wrapping_add(1);
        }
    }

    fn reset_state(&mut self) {
        *self.selection_invalidation_revision =
            self.selection_invalidation_revision.wrapping_add(1);
        *self.mouse_modes = ExtendedMouseModes::default();
        *self.saved_private_modes = SavedPrivateModes::default();
        let fixed = self.term.mode().contains(TermMode::FIXED_COLUMNS);
        self.shell.clear();
        *self.notifications = Default::default();
        self.inline_images.reset();
        self.graphics.reset();
        *self.mime_clipboard = Default::default();
        self.file_transfer.reset();
        self.pointer_shapes.fill(TerminalPointerShape::Text);
        self.term.reset_state();
        if fixed {
            self.term
                .resize(super::model::TerminalDimensions::from_size(
                    self.layout_size,
                ));
            self.refresh_grid_metrics();
        }
    }

    fn set_private_mode(&mut self, mode: PrivateMode) {
        if mode == NamedPrivateMode::LeftRightMargin.into()
            && (0..self.term.screen_lines()).any(|row| {
                !self.term.grid()[alacritty_terminal::index::Line(row as i32)]
                    .line_size
                    .is_normal()
            })
        {
            *self.selection_invalidation_revision =
                self.selection_invalidation_revision.wrapping_add(1);
        }
        match mode {
            PrivateMode::Unknown(80) => self.graphics.set_sixel_fixed_origin(true),
            PrivateMode::Named(NamedPrivateMode::SwapScreenAndSetRestoreCursor)
                if !self.term.mode().contains(TermMode::ALT_SCREEN) =>
            {
                self.graphics.clear_alternate_screen();
                self.term.set_private_mode(mode);
            }
            PrivateMode::Unknown(1048) => self.term.save_cursor_position(),
            PrivateMode::Unknown(1015) => {
                self.term
                    .unset_private_mode(NamedPrivateMode::Utf8Mouse.into());
                self.term
                    .unset_private_mode(NamedPrivateMode::SgrMouse.into());
                *self.mouse_modes = ExtendedMouseModes {
                    urxvt: true,
                    sgr_pixels: false,
                };
            }
            PrivateMode::Unknown(1016) => self.mouse_modes.sgr_pixels = true,
            PrivateMode::Named(NamedPrivateMode::Utf8Mouse) => {
                *self.mouse_modes = ExtendedMouseModes::default();
                self.term.set_private_mode(mode);
            }
            PrivateMode::Named(NamedPrivateMode::SgrMouse) => {
                self.mouse_modes.urxvt = false;
                self.term.set_private_mode(mode);
            }
            _ => self.term.set_private_mode(mode),
        }
        if mode == NamedPrivateMode::ColumnMode.into() {
            *self.selection_invalidation_revision =
                self.selection_invalidation_revision.wrapping_add(1);
            self.refresh_grid_metrics();
        }
    }

    fn unset_private_mode(&mut self, mode: PrivateMode) {
        match mode {
            PrivateMode::Unknown(80) => self.graphics.set_sixel_fixed_origin(false),
            PrivateMode::Named(NamedPrivateMode::SwapScreenAndClear)
                if self.term.mode().contains(TermMode::ALT_SCREEN) =>
            {
                self.graphics.clear_alternate_screen();
                self.term.unset_private_mode(mode);
            }
            PrivateMode::Unknown(1048) => self.term.restore_cursor_position(),
            PrivateMode::Unknown(1015) => self.mouse_modes.urxvt = false,
            PrivateMode::Unknown(1016) => self.mouse_modes.sgr_pixels = false,
            _ => self.term.unset_private_mode(mode),
        }
        if mode == NamedPrivateMode::ColumnMode.into() {
            *self.selection_invalidation_revision =
                self.selection_invalidation_revision.wrapping_add(1);
            self.refresh_grid_metrics();
        }
    }

    fn report_private_mode(&mut self, mode: PrivateMode) {
        let enabled = match mode {
            PrivateMode::Unknown(80) => self.graphics.sixel_fixed_origin(),
            PrivateMode::Unknown(1015) => self.mouse_modes.urxvt,
            PrivateMode::Unknown(1016) => self.mouse_modes.sgr_pixels,
            _ => return self.term.report_private_mode(mode),
        };
        let status = if enabled { 1 } else { 2 };
        self.events
            .send_event(Event::PtyWrite(format!("\x1b[?{};{status}$y", mode.raw())));
    }

    fn save_private_mode(&mut self, mode: PrivateMode) {
        match PrivateModeSlot::for_mode(mode) {
            Some(PrivateModeSlot::Switch(index, mode)) => {
                self.saved_private_modes.switches[index] =
                    Some(self.term.private_mode_enabled(mode));
            }
            Some(PrivateModeSlot::AlternateScreen) => {
                self.saved_private_modes.alternate_screen =
                    Some(self.term.mode().contains(TermMode::ALT_SCREEN));
            }
            Some(PrivateModeSlot::Cursor) => self.term.save_cursor_position(),
            Some(PrivateModeSlot::MouseTracking) => {
                self.saved_private_modes.mouse_tracking =
                    Some(*self.term.mode() & TermMode::MOUSE_MODE);
            }
            Some(PrivateModeSlot::MouseEncoding) => {
                self.saved_private_modes.mouse_encoding = Some(SavedMouseEncoding {
                    encoding: self.mouse_modes.coordinate_encoding(*self.term.mode()),
                    sgr_pixels: self.mouse_modes.sgr_pixels,
                });
            }
            None => (),
        }
    }

    fn restore_private_mode(&mut self, mode: PrivateMode) {
        match PrivateModeSlot::for_mode(mode) {
            Some(PrivateModeSlot::Switch(index, mode)) => {
                if let Some(enabled) = self.saved_private_modes.switches[index] {
                    self.apply_private_mode(mode.into(), enabled);
                    if mode == NamedPrivateMode::Origin && !enabled {
                        self.term.goto(0, 0);
                    }
                }
            }
            Some(PrivateModeSlot::AlternateScreen) => {
                if let Some(enabled) = self.saved_private_modes.alternate_screen {
                    // Restoring the active buffer uses the legacy switch, independently of the alias.
                    self.apply_private_mode(NamedPrivateMode::SwapScreen.into(), enabled);
                }
            }
            Some(PrivateModeSlot::Cursor) => self.term.restore_cursor_position(),
            Some(PrivateModeSlot::MouseTracking) => {
                if let Some(saved) = self.saved_private_modes.mouse_tracking {
                    self.restore_mouse_tracking(saved);
                }
            }
            Some(PrivateModeSlot::MouseEncoding) => {
                if let Some(saved) = self.saved_private_modes.mouse_encoding {
                    self.restore_mouse_encoding(saved);
                }
            }
            None => (),
        }
    }
}

impl ProtocolHandler<'_> {
    fn apply_private_mode(&mut self, mode: PrivateMode, enabled: bool) {
        if enabled {
            self.set_private_mode(mode);
        } else {
            self.unset_private_mode(mode);
        }
    }

    fn restore_mouse_tracking(&mut self, saved: TermMode) {
        if let Some((mode, _)) = MOUSE_TRACKING_MODES
            .iter()
            .find(|(_, flag)| saved.contains(*flag))
        {
            self.set_private_mode((*mode).into());
        } else if let Some((mode, _)) = MOUSE_TRACKING_MODES
            .iter()
            .find(|(_, flag)| self.term.mode().contains(*flag))
        {
            self.unset_private_mode((*mode).into());
        }
    }

    fn restore_mouse_encoding(&mut self, saved: SavedMouseEncoding) {
        self.unset_private_mode(NamedPrivateMode::Utf8Mouse.into());
        self.unset_private_mode(NamedPrivateMode::SgrMouse.into());
        self.unset_private_mode(PrivateMode::Unknown(1015));
        match saved.encoding {
            MouseCoordinateEncoding::Default => (),
            MouseCoordinateEncoding::Utf8 => {
                self.set_private_mode(NamedPrivateMode::Utf8Mouse.into())
            }
            MouseCoordinateEncoding::Urxvt => self.set_private_mode(PrivateMode::Unknown(1015)),
            MouseCoordinateEncoding::Sgr | MouseCoordinateEncoding::SgrPixels => {
                self.set_private_mode(NamedPrivateMode::SgrMouse.into());
            }
        }
        self.mouse_modes.sgr_pixels = saved.sgr_pixels;
    }

    fn respond_grid_size(&mut self, query: GridSizeQuery) {
        if let Some(metrics) = *self.grid_metrics {
            self.events
                .send_protocol_event(TerminalProtocolEvent::PtyWrite(query.response(metrics)));
        } else {
            self.events
                .send_protocol_event(TerminalProtocolEvent::GridSizeRequest(query));
        }
    }

    fn refresh_grid_metrics(&mut self) {
        if let Some(metrics) = self.grid_metrics.as_mut() {
            *metrics = metrics.with_grid(self.term.columns(), self.term.screen_lines());
        }
    }
}

pub(super) fn default_query_color(index: usize, palette: TerminalQueryPalette) -> Rgb {
    let from_query_color = |color: TerminalQueryColor| Rgb {
        r: color.red,
        g: color.green,
        b: color.blue,
    };
    match index {
        0..=15 => from_query_color(palette.ansi[index]),
        16..=231 => {
            let value = index - 16;
            let component = |part: usize| [0, 95, 135, 175, 215, 255][part];
            Rgb {
                r: component(value / 36),
                g: component((value / 6) % 6),
                b: component(value % 6),
            }
        }
        232..=255 => {
            let shade = (8 + (index - 232) * 10) as u8;
            Rgb {
                r: shade,
                g: shade,
                b: shade,
            }
        }
        256 => from_query_color(palette.foreground),
        257 => from_query_color(palette.background),
        258 => from_query_color(palette.cursor),
        _ => from_query_color(palette.foreground),
    }
}
