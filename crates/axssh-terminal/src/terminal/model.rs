//! Terminal state, protocol handling, and viewport control.

use super::protocol::ProtocolHandler;
use super::*;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::term::{Config as TermConfig, Osc52, TermMode};
use alacritty_terminal::vte::ansi::Processor;
#[cfg(feature = "test-support")]
use alacritty_terminal::vte::ansi::Timeout;

#[cfg(not(feature = "test-support"))]
pub(super) type TerminalProcessor = Processor;
#[cfg(feature = "test-support")]
pub(super) type TerminalProcessor = Processor<TestSyncTimeout>;

#[cfg(feature = "test-support")]
#[derive(Default)]
pub(super) struct TestSyncTimeout {
    deadline: Option<Instant>,
    frozen_at: std::cell::OnceCell<Instant>,
}

#[cfg(feature = "test-support")]
impl TestSyncTimeout {
    fn now(&self) -> Instant {
        self.frozen_at.get().copied().unwrap_or_else(Instant::now)
    }

    pub(super) fn sync_timeout(&self) -> Option<Instant> {
        self.deadline
    }
}

#[cfg(feature = "test-support")]
impl Timeout for TestSyncTimeout {
    fn set_timeout(&mut self, duration: Duration) {
        self.deadline = Some(self.now() + duration);
    }

    fn clear_timeout(&mut self) {
        self.deadline = None;
    }

    fn pending_timeout(&self) -> bool {
        self.deadline.is_some()
    }

    fn expired(&self) -> bool {
        self.deadline.is_some_and(|deadline| self.now() >= deadline)
    }
}

impl TerminalModel {
    /// Call before processing input to ignore direct and tmux Kitty graphics packets.
    pub fn disable_kitty_graphics(&mut self) {
        self.graphics.kitty_disabled = true;
    }

    pub fn new(columns: usize, rows: usize, scrollback_lines: usize) -> Self {
        Self::new_with_osc52_clipboard(columns, rows, scrollback_lines, false)
    }

    pub fn new_with_osc52_clipboard(
        columns: usize,
        rows: usize,
        scrollback_lines: usize,
        osc52_clipboard_enabled: bool,
    ) -> Self {
        let dimensions = TerminalDimensions::new(columns, rows);
        let config = terminal_config(scrollback_lines, osc52_clipboard_enabled);
        let (protocol_events_tx, protocol_events) = sync_channel(PROTOCOL_RESPONSE_CAPACITY);
        let protocol_listener = TerminalEventListener {
            protocol_events: protocol_events_tx,
        };
        Self {
            term: Term::new(config, &dimensions, protocol_listener.clone()),
            processor: TerminalProcessor::new(),
            shell: Default::default(),
            file_hyperlink_scope: 1,
            pointer_shapes: [TerminalPointerShape::Text; 2],
            notifications: Default::default(),
            inline_images: Default::default(),
            graphics: Default::default(),
            mime_clipboard: Default::default(),
            file_transfer: Default::default(),
            protocol_events,
            protocol_listener,
            query_palette: TerminalQueryPalette::default(),
            grid_metrics: None,
            layout_size: TerminalSize::model(columns, rows),
            selection_invalidation_revision: 0,
            pending_grid_queries: Vec::new(),
            scrollback_lines,
            snapshot_lines: Vec::new(),
            snapshot_columns: 0,
            snapshot_display_offset: 0,
            next_line_revision: 0,
            viewport_detached: false,
            extended_mouse_modes: ExtendedMouseModes::default(),
            saved_private_modes: SavedPrivateModes::default(),
            pending_title_update: None,
            bell_revision: 0,
            pending_bell: false,
            pending_clipboard_store: None,
            pending_clipboard_load: None,
            osc52_clipboard_enabled,
            osc52_permission_generation: 0,
        }
    }

    pub fn process(&mut self, bytes: &[u8]) {
        let _ = self.process_with_responses(bytes);
    }

    /// Parse live output and return bounded protocol responses for the same transport.
    pub fn process_with_responses(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let was_alternate_screen = self.is_alternate_screen();
        self.with_protocol_handler(|processor, handler| processor.advance(handler, bytes));
        let is_alternate_screen = self.is_alternate_screen();
        if was_alternate_screen && !is_alternate_screen {
            self.term.scroll_display(Scroll::Bottom);
        }
        if is_alternate_screen
            || was_alternate_screen != is_alternate_screen
            || self.term.grid().display_offset() == 0
        {
            self.viewport_detached = false;
        }
        self.drain_protocol_events()
    }

    fn with_protocol_handler(
        &mut self,
        handle: impl FnOnce(&mut TerminalProcessor, &mut ProtocolHandler<'_>),
    ) {
        let mut handler = ProtocolHandler {
            term: &mut self.term,
            shell: &mut self.shell,
            file_hyperlink_scope: self.file_hyperlink_scope,
            pointer_shapes: &mut self.pointer_shapes,
            notifications: &mut self.notifications,
            inline_images: &mut self.inline_images,
            graphics: &mut self.graphics,
            mime_clipboard: &mut self.mime_clipboard,
            file_transfer: &mut self.file_transfer,
            osc52_clipboard_enabled: self.osc52_clipboard_enabled,
            events: &self.protocol_listener,
            mouse_modes: &mut self.extended_mouse_modes,
            saved_private_modes: &mut self.saved_private_modes,
            query_palette: &self.query_palette,
            grid_metrics: &mut self.grid_metrics,
            layout_size: self.layout_size,
            selection_invalidation_revision: &mut self.selection_invalidation_revision,
        };
        handle(&mut self.processor, &mut handler);
    }

    /// Takes the latest OSC 0/2 title update. `Some(None)` means the terminal
    /// requested a reset to the application-provided default title.
    pub fn take_title_update(&mut self) -> Option<Option<String>> {
        self.pending_title_update.take()
    }

    /// Takes one or more Bell events coalesced during the last parser pass.
    pub fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.pending_bell)
    }

    /// Take the newest completed desktop notification from this input stream.
    pub fn take_desktop_notification(&mut self) -> Option<TerminalNotification> {
        self.notifications.take()
    }

    pub fn take_mime_clipboard_effect(&mut self) -> Option<MimeClipboardEffect> {
        self.mime_clipboard.pending.take()
    }

    pub fn file_transfer_offer(&self) -> Option<FileTransferKey> {
        self.file_transfer.offer()
    }

    pub fn decide_file_transfer(&mut self, key: FileTransferKey, allow: bool) -> Option<Vec<u8>> {
        self.file_transfer.decide(key, allow)
    }

    pub fn expire_file_transfer(&mut self, key: FileTransferKey) -> Option<Vec<u8>> {
        self.file_transfer.expire(key)
    }

    pub fn take_file_transfer_save(&mut self) -> Option<FileTransferSave> {
        self.file_transfer.take_save()
    }

    pub fn file_transfer_is_saving(&self, key: FileTransferKey) -> bool {
        self.file_transfer.is_saving(key)
    }

    pub fn complete_file_transfer(
        &mut self,
        key: FileTransferKey,
        status: &str,
        bytes: usize,
    ) -> Option<Vec<u8>> {
        self.file_transfer.complete(key, status, bytes)
    }

    /// Takes the latest bounded OSC 52 write request for the default clipboard.
    pub fn take_clipboard_store(&mut self) -> Option<String> {
        self.pending_clipboard_store.take()
    }

    /// Takes the latest OSC 52 read request for the default clipboard.
    pub fn take_clipboard_load(&mut self) -> Option<ClipboardLoadFormatter> {
        self.pending_clipboard_load.take()
    }

    /// Returns the protocol's cursor visibility request, independent of blink
    /// phase and viewport position, without consuming snapshot damage.
    pub fn cursor_visibility_requested(&self) -> bool {
        self.term.mode().contains(TermMode::SHOW_CURSOR)
    }

    /// Returns the remaining standard synchronized-output interval, if any.
    pub fn synchronized_output_remaining(&self) -> Option<Duration> {
        let timeout = self.processor.sync_timeout();
        timeout.sync_timeout().map(|deadline| {
            #[cfg(not(feature = "test-support"))]
            let now = Instant::now();
            #[cfg(feature = "test-support")]
            let now = timeout.now();
            deadline.saturating_duration_since(now)
        })
    }

    /// Freeze this model's synchronized-output clock before driving a test fixture.
    #[cfg(feature = "test-support")]
    #[doc(hidden)]
    pub fn freeze_synchronized_output_clock_for_test(&mut self) {
        self.processor
            .sync_timeout()
            .frozen_at
            .get_or_init(Instant::now);
    }

    /// Identifies the most recent synchronized update, even after it has ended.
    pub fn synchronized_output_revision(&self) -> u64 {
        self.processor.sync_revision()
    }

    /// Release an expired presentation hold. Input has already been parsed.
    pub fn expire_synchronized_output(&mut self) {
        self.processor.expire_sync();
    }

    /// Records measured physical cell and text-area dimensions and returns responses for
    /// bounded `CSI 14 t` and `CSI 16 t` requests deferred until the first
    /// layout completed.
    pub fn set_grid_metrics(&mut self, metrics: TerminalGridMetrics) -> Vec<Vec<u8>> {
        let metrics =
            metrics.with_grid(self.size().columns() as usize, self.size().rows() as usize);
        if self.grid_metrics == Some(metrics) {
            return Vec::new();
        }
        self.grid_metrics = Some(metrics);
        self.pending_grid_queries
            .drain(..)
            .map(|query| query.response(metrics))
            .collect()
    }

    /// Updates the configured base colors used to answer OSC color queries.
    /// Explicit colors set by the terminal application continue to take
    /// precedence through Alacritty's dynamic color table.
    pub fn set_query_palette(&mut self, palette: TerminalQueryPalette) {
        if self.query_palette != palette && self.term.mode().contains(TermMode::REVERSE_VIDEO) {
            // Reverse-video defaults are concrete colors in the snapshot.
            // Theme/palette changes must refresh existing rows as well.
            self.snapshot_columns = 0;
        }
        self.query_palette = palette;
    }

    /// Rebuild a bounded text-only view from a workspace snapshot.
    /// Process state, alternate-screen mode, and ANSI cursor state are not persisted.
    pub fn from_text(text: &str, columns: usize, _rows: usize, scrollback_lines: usize) -> Self {
        // `contents()` stores hard breaks as LF because that is the portable
        // workspace representation. A terminal parser treats a bare LF as a
        // line feed that keeps the current column, while PTY output normally
        // arrives with ONLCR and therefore uses CRLF for a hard break. Restore
        // the carriage return at this boundary so the next line starts at
        // column zero. Avoid duplicating CR when loading an older hand-edited
        // snapshot that already contains CRLF.
        let mut replay = String::with_capacity(text.len());
        let mut previous_was_cr = false;
        for character in text.chars() {
            if character == '\n' && !previous_was_cr {
                replay.push('\r');
            }
            replay.push(character);
            previous_was_cr = character == '\r';
        }
        // Probe at the smallest supported width so a later resize to a narrow
        // pane has enough rows to reflow the restored logical lines in place.
        // The probe is bounded by the same maximum row count as a real model.
        let mut probe = Self::new(
            usize::from(axssh_core::terminal_dimensions::MIN_TERMINAL_COLUMNS),
            usize::from(axssh_core::terminal_dimensions::MAX_TERMINAL_ROWS),
            scrollback_lines,
        );
        probe.process(replay.as_bytes());
        let restored_rows = probe.snapshot().cursor_row.saturating_add(1).clamp(
            usize::from(axssh_core::terminal_dimensions::MIN_TERMINAL_ROWS),
            usize::from(axssh_core::terminal_dimensions::MAX_TERMINAL_ROWS),
        );
        let mut terminal = Self::new(columns, restored_rows, scrollback_lines);
        terminal.process(replay.as_bytes());
        terminal.clear_shell_integration();
        terminal
    }

    pub fn application_cursor(&self) -> bool {
        self.term.mode().contains(TermMode::APP_CURSOR)
    }

    /// Encodes a physical event only when a negotiated protocol handles it.
    pub fn encode_extended_key(&self, event: &TerminalKeyEvent<'_>) -> Option<Vec<u8>> {
        if self.processor.vt52_mode() {
            return None;
        }
        let mode = *self.term.mode() & TermMode::KITTY_KEYBOARD_PROTOCOL;
        if mode.is_empty() {
            input::encode_modify_other_keys(event, self.term.modify_other_keys())
        } else {
            input::encode_kitty(event, mode)
        }
    }

    /// Encodes text committed by an input method without a physical key.
    pub fn encode_text_commit(&self, text: &str) -> Option<Vec<u8>> {
        if self.processor.vt52_mode() {
            return None;
        }
        input::encode_kitty_commit(text, *self.term.mode())
    }

    /// Encodes a key using legacy terminal cursor and newline modes.
    pub fn encode_input_key(
        &self,
        key: &TerminalKey,
        modifiers: TerminalModifiers,
    ) -> Option<Vec<u8>> {
        if self.processor.vt52_mode() {
            return super::input::encode_vt52_key(key, modifiers);
        }
        let mut bytes = encode_key(key, modifiers, self.application_cursor())?;
        if *key == TerminalKey::Return
            && bytes.ends_with(b"\r")
            && self.term.mode().contains(TermMode::LINE_FEED_NEW_LINE)
        {
            bytes.push(b'\n');
        }
        Some(bytes)
    }

    pub fn encode_paste(&self, text: &str) -> Option<Vec<u8>> {
        let bracketed =
            !self.processor.vt52_mode() && self.term.mode().contains(TermMode::BRACKETED_PASTE);
        super::input::encode_paste(text, bracketed)
    }

    /// Returns whether the active terminal application requested xterm focus reports.
    pub fn focus_reporting_active(&self) -> bool {
        !self.processor.vt52_mode() && self.term.mode().contains(TermMode::FOCUS_IN_OUT)
    }

    /// Encodes one xterm FocusIn or FocusOut report when that mode is active.
    pub fn encode_focus_event(&self, focused: bool) -> Option<Vec<u8>> {
        self.focus_reporting_active()
            .then(|| (if focused { b"\x1b[I" } else { b"\x1b[O" }).to_vec())
    }

    pub fn mouse_reporting(&self) -> TerminalMouseReporting {
        if self.processor.vt52_mode() {
            return TerminalMouseReporting::default();
        }
        let mode = self.term.mode();
        TerminalMouseReporting {
            click: mode.contains(TermMode::MOUSE_REPORT_CLICK),
            drag: mode.contains(TermMode::MOUSE_DRAG),
            motion: mode.contains(TermMode::MOUSE_MOTION),
            sgr: mode.contains(TermMode::SGR_MOUSE),
            pixel_coordinates: matches!(
                self.extended_mouse_modes.coordinate_encoding(*mode),
                MouseCoordinateEncoding::SgrPixels
            ),
            alternate_scroll: mode.contains(TermMode::ALTERNATE_SCROLL),
        }
    }

    pub fn mouse_button_reporting_active(&self) -> bool {
        self.mouse_reporting().enabled()
    }

    pub fn mouse_wheel_reporting_active(&self) -> bool {
        let reporting = self.mouse_reporting();
        reporting.enabled()
            || (reporting.alternate_scroll && self.term.mode().contains(TermMode::ALT_SCREEN))
    }

    /// Encode one bounded terminal mouse event according to the active private modes.
    pub fn encode_mouse_event(&self, event: TerminalMouseEvent) -> Option<Vec<u8>> {
        self.encode_mouse_event_with_pixels(
            event,
            event.column.saturating_add(1),
            event.row.saturating_add(1),
        )
    }

    /// Encode one mouse event with the physical text-area position used by
    /// xterm's SGR pixel-coordinate extension (`?1016`).
    pub fn encode_mouse_event_with_pixels(
        &self,
        event: TerminalMouseEvent,
        pixel_x: usize,
        pixel_y: usize,
    ) -> Option<Vec<u8>> {
        let reporting = self.mouse_reporting();
        let coordinate_encoding = self
            .extended_mouse_modes
            .coordinate_encoding(*self.term.mode());
        let is_wheel = matches!(
            event.button,
            TerminalMouseButton::WheelUp
                | TerminalMouseButton::WheelDown
                | TerminalMouseButton::WheelLeft
                | TerminalMouseButton::WheelRight
        );
        let alternate_scroll = reporting.alternate_scroll
            && self.term.mode().contains(TermMode::ALT_SCREEN)
            && !reporting.enabled();
        let allowed = match event.kind {
            TerminalMouseEventKind::Press => {
                !matches!(event.button, TerminalMouseButton::None)
                    && (is_wheel || reporting.click || reporting.drag || reporting.motion)
            }
            TerminalMouseEventKind::Release => {
                !is_wheel
                    && !matches!(event.button, TerminalMouseButton::None)
                    && (reporting.click || reporting.drag || reporting.motion)
            }
            TerminalMouseEventKind::Motion => {
                (reporting.motion
                    || (reporting.drag && !matches!(event.button, TerminalMouseButton::None)))
                    && !is_wheel
            }
        };
        if !reporting.enabled()
            && !(reporting.alternate_scroll && self.term.mode().contains(TermMode::ALT_SCREEN))
        {
            return None;
        }
        if !allowed {
            return None;
        }
        if alternate_scroll && is_wheel {
            let application_cursor = self.term.mode().contains(TermMode::APP_CURSOR);
            let direction = match event.button {
                TerminalMouseButton::WheelUp => b'A',
                TerminalMouseButton::WheelDown => b'B',
                _ => return None,
            };
            return Some(vec![
                0x1b,
                if application_cursor { b'O' } else { b'[' },
                direction,
            ]);
        }
        let columns = self.term.grid().columns();
        let rows = self.term.grid().screen_lines();
        if columns == 0 || rows == 0 {
            return None;
        }
        let column = event.column.min(columns - 1) + 1;
        let row = event.row.min(rows - 1) + 1;
        let mut code = match event.button {
            TerminalMouseButton::None => 3,
            TerminalMouseButton::Left => 0,
            TerminalMouseButton::Middle => 1,
            TerminalMouseButton::Right => 2,
            TerminalMouseButton::WheelUp => 64,
            TerminalMouseButton::WheelDown => 65,
            TerminalMouseButton::WheelLeft => 66,
            TerminalMouseButton::WheelRight => 67,
            TerminalMouseButton::Auxiliary8 => 128,
            TerminalMouseButton::Auxiliary9 => 129,
            TerminalMouseButton::Auxiliary10 => 130,
            TerminalMouseButton::Auxiliary11 => 131,
        };
        if matches!(event.kind, TerminalMouseEventKind::Release) && !reporting.sgr {
            code = 3;
        } else if matches!(event.kind, TerminalMouseEventKind::Motion) {
            code |= 32;
        }
        if event.modifiers.shift {
            code |= 4;
        }
        if event.modifiers.alt {
            code |= 8;
        }
        if event.modifiers.control {
            code |= 16;
        }
        if matches!(
            coordinate_encoding,
            MouseCoordinateEncoding::Sgr | MouseCoordinateEncoding::SgrPixels
        ) {
            let suffix = if matches!(event.kind, TerminalMouseEventKind::Release) {
                'm'
            } else {
                'M'
            };
            let (x, y) = if matches!(coordinate_encoding, MouseCoordinateEncoding::SgrPixels) {
                let (max_x, max_y) = self
                    .grid_metrics
                    .map(|metrics| {
                        let size = metrics.size();
                        (size.pixel_width() as usize, size.pixel_height() as usize)
                    })
                    .unwrap_or((usize::MAX, usize::MAX));
                (
                    pixel_x.clamp(1, max_x.max(1)),
                    pixel_y.clamp(1, max_y.max(1)),
                )
            } else {
                (column, row)
            };
            return Some(format!("\x1b[<{};{};{}{}", code, x, y, suffix).into_bytes());
        }
        if matches!(coordinate_encoding, MouseCoordinateEncoding::Urxvt) {
            return Some(format!("\x1b[{};{};{}M", code + 32, column, row).into_bytes());
        }
        if matches!(coordinate_encoding, MouseCoordinateEncoding::Utf8) {
            let encode = |value: usize| {
                char::from_u32((value + 32) as u32).map(|value| {
                    let mut output = [0; 4];
                    value.encode_utf8(&mut output).as_bytes().to_vec()
                })
            };
            let mut output = vec![0x1b, b'[', b'M'];
            output.extend(encode(code)?);
            output.extend(encode(column)?);
            output.extend(encode(row)?);
            return Some(output);
        }
        let encode = |value: usize| -> Option<Vec<u8>> {
            let value = value + 32;
            (value <= u8::MAX as usize).then_some(vec![value as u8])
        };
        let mut output = vec![0x1b, b'[', b'M'];
        output.extend(encode(code)?);
        output.extend(encode(column)?);
        output.extend(encode(row)?);
        Some(output)
    }

    pub fn resize(&mut self, columns: usize, rows: usize) -> bool {
        self.layout_size = TerminalSize::model(columns, rows);
        let dimensions = TerminalDimensions::from_size(self.size_for_layout(columns, rows));
        let grid = self.term.grid();
        if grid.columns() == dimensions.columns && grid.screen_lines() == dimensions.rows {
            return false;
        }
        let previous_display_offset = grid.display_offset();
        let preserve_viewport =
            !self.is_alternate_screen() && (self.viewport_detached || previous_display_offset > 0);
        self.term.resize(dimensions);
        if let Some(metrics) = self.grid_metrics.as_mut() {
            *metrics = metrics.with_grid(dimensions.columns, dimensions.rows);
        }
        if preserve_viewport {
            let grid = self.term.grid();
            let target_display_offset =
                previous_display_offset.min(grid.total_lines().saturating_sub(grid.screen_lines()));
            let current_display_offset = grid.display_offset();
            let target = target_display_offset.min(i32::MAX as usize) as i32;
            let current = current_display_offset.min(i32::MAX as usize) as i32;
            if target != current {
                self.term.scroll_display(Scroll::Delta(target - current));
            }
            self.viewport_detached = target_display_offset > 0;
        } else if self.term.grid().display_offset() == 0 {
            self.viewport_detached = false;
        }
        true
    }

    /// Returns the model-normalized viewport size used by the terminal grid.
    pub fn size(&self) -> TerminalSize {
        let grid = self.term.grid();
        TerminalSize::model(grid.columns(), grid.screen_lines())
    }

    /// Fixed protocol columns override only the measured pane's column count.
    pub fn size_for_layout(&self, columns: usize, rows: usize) -> TerminalSize {
        TerminalSize::model(
            self.fixed_columns().map_or(columns, |value| value as usize),
            rows,
        )
    }

    pub fn fixed_columns(&self) -> Option<u32> {
        self.term.mode().contains(TermMode::FIXED_COLUMNS).then(|| {
            if self.term.mode().contains(TermMode::COLUMNS_132) {
                132
            } else {
                80
            }
        })
    }

    /// Page replacement invalidates local selections even at the same dimensions.
    pub fn selection_invalidation_revision(&self) -> u64 {
        self.selection_invalidation_revision
    }

    /// The current page plus measured physical pixels for the same transport.
    pub fn backend_size(&self) -> TerminalSize {
        self.grid_metrics
            .map_or_else(|| self.size(), TerminalGridMetrics::size)
    }

    pub fn set_scrollback_lines(&mut self, scrollback_lines: usize) {
        if scrollback_lines == self.scrollback_lines {
            return;
        }

        self.term.set_options(terminal_config(
            scrollback_lines,
            self.osc52_clipboard_enabled,
        ));
        self.scrollback_lines = scrollback_lines;
        if self.term.grid().display_offset() == 0 {
            self.viewport_detached = false;
        }
    }

    pub fn osc52_permission_generation(&self) -> u64 {
        self.osc52_permission_generation
    }

    pub fn osc52_clipboard_enabled(&self) -> bool {
        self.osc52_clipboard_enabled
    }

    pub fn set_osc52_clipboard_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.mime_clipboard = Default::default();
            self.pending_clipboard_load = None;
            self.pending_clipboard_store = None;
        }
        if self.osc52_clipboard_enabled == enabled {
            return;
        }
        self.osc52_permission_generation = self.osc52_permission_generation.wrapping_add(1);
        self.osc52_clipboard_enabled = enabled;
        self.term
            .set_options(terminal_config(self.scrollback_lines, enabled));
    }

    pub fn contents(&self) -> String {
        super::render::visible_contents(&self.term)
    }

    /// Moves the visible terminal viewport. Positive values reveal older rows.
    pub fn scroll(&mut self, delta_lines: i32) -> bool {
        if self.term.mode().contains(TermMode::ALT_SCREEN) || delta_lines == 0 {
            return false;
        }

        let (current, requested) = {
            let grid = self.term.grid();
            let history_size = grid.total_lines().saturating_sub(grid.screen_lines());
            let current = grid.display_offset();
            let requested = if delta_lines > 0 {
                current
                    .saturating_add(delta_lines as usize)
                    .min(history_size)
            } else {
                current.saturating_sub(delta_lines.unsigned_abs() as usize)
            };
            (current, requested)
        };
        if requested == current {
            return false;
        }
        self.term
            .scroll_display(Scroll::Delta(requested as i32 - current as i32));
        if requested == 0 {
            self.viewport_detached = false;
        } else if requested > current {
            self.viewport_detached = true;
        }
        true
    }

    pub fn scroll_to_bottom(&mut self) -> bool {
        self.viewport_detached = false;
        if self.term.grid().display_offset() == 0 {
            return false;
        }
        self.term.scroll_display(Scroll::Bottom);
        true
    }

    pub fn viewport_mode(&self) -> TerminalViewportMode {
        if self.is_alternate_screen() {
            TerminalViewportMode::AlternateScreen
        } else if self.viewport_detached || self.term.grid().display_offset() > 0 {
            TerminalViewportMode::Detached
        } else {
            TerminalViewportMode::Follow
        }
    }

    pub fn display_offset(&self) -> usize {
        self.term.grid().display_offset()
    }

    fn drain_protocol_events(&mut self) -> Vec<Vec<u8>> {
        let mut responses = Vec::new();
        while let Ok(event) = self.protocol_events.try_recv() {
            match event {
                TerminalProtocolEvent::PtyWrite(response) => {
                    if let Some(response) = protocol_response(response) {
                        responses.push(response);
                    }
                }
                TerminalProtocolEvent::GridSizeRequest(query) => {
                    if let Some(metrics) = self.grid_metrics {
                        responses.push(query.response(metrics));
                    } else if self.pending_grid_queries.len() < PROTOCOL_RESPONSE_CAPACITY {
                        self.pending_grid_queries.push(query);
                    }
                }
                TerminalProtocolEvent::Title(title) => {
                    self.pending_title_update = Some(Some(title));
                }
                TerminalProtocolEvent::ResetTitle => {
                    self.pending_title_update = Some(None);
                }
                TerminalProtocolEvent::Bell => {
                    self.bell_revision = self.bell_revision.wrapping_add(1).max(1);
                    self.pending_bell = true;
                }
                TerminalProtocolEvent::ClipboardStore(text) => {
                    if self.osc52_clipboard_enabled {
                        self.pending_clipboard_store = Some(text);
                    }
                }
                TerminalProtocolEvent::ClipboardLoad(formatter) => {
                    if self.osc52_clipboard_enabled {
                        self.pending_clipboard_load = Some(formatter);
                    }
                }
            }
        }
        responses
    }

    pub(super) fn is_alternate_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }
}

#[derive(Clone, Copy)]
pub(super) struct TerminalDimensions {
    columns: usize,
    rows: usize,
}

impl TerminalDimensions {
    fn new(columns: usize, rows: usize) -> Self {
        Self::from_size(TerminalSize::model(columns, rows))
    }

    pub(super) fn from_size(size: TerminalSize) -> Self {
        Self {
            columns: size.columns() as usize,
            rows: size.rows() as usize,
        }
    }
}

impl Dimensions for TerminalDimensions {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

fn terminal_config(scrollback_lines: usize, osc52_clipboard_enabled: bool) -> TermConfig {
    TermConfig {
        scrolling_history: scrollback_lines,
        kitty_keyboard: true,
        osc52: if osc52_clipboard_enabled {
            Osc52::CopyPaste
        } else {
            Osc52::Disabled
        },
        ..TermConfig::default()
    }
}

fn protocol_response(response: Vec<u8>) -> Option<Vec<u8>> {
    (!response.is_empty() && response.len() <= MAX_PROTOCOL_RESPONSE_BYTES).then_some(response)
}

impl GridSizeQuery {
    pub(super) fn response(&self, metrics: TerminalGridMetrics) -> Vec<u8> {
        match self {
            Self::TextArea => {
                let size = metrics.size();
                format!("\x1b[4;{};{}t", size.pixel_height(), size.pixel_width()).into_bytes()
            }
            Self::Cell => {
                format!("\x1b[6;{};{}t", metrics.cell_height(), metrics.cell_width()).into_bytes()
            }
        }
    }
}
