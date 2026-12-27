use std::collections::HashMap;
use std::sync::Arc;

use axssh_config::config::{AppearanceSettings, TerminalColorScheme, ThemePalette};
use axssh_core::terminal_dimensions::TerminalGridMetrics;
use axssh_core::terminal_input::{TERMINAL_INPUT_CHUNK_BYTES, TERMINAL_PASTE_MAX_BYTES};
use axssh_terminal::terminal::{
    TerminalBlink, TerminalCursorShape, TerminalImageSpan, TerminalKey, TerminalModifiers,
    TerminalSnapshot, TerminalStyledLine,
};
use eframe::egui::{self, Color32, FontFamily, FontId, Pos2, Rect, Stroke, Vec2};
use tokio::sync::oneshot;

use super::super::terminal_render::{
    FontRole, RenderedTerminalLine, RgbColor, SemanticColorOverrides, TerminalRenderSettings,
    TerminalRenderer,
};
use super::color;
use super::session::{Cell, Frame, Intent, Selection, Session, X11Status};
use super::sidebar::State;
use super::ssh_prompt::ConnectionPrompt;
use super::{TERMINAL_BOLD_FONT, TERMINAL_EMOJI_FONT, TERMINAL_FONT, forwarding, remote_command};

mod box_drawing;
pub(super) mod emoji;
mod mouse;

pub(super) struct TerminalView {
    id: u64,
    profile_id: Option<uuid::Uuid>,
    title: String,
    session: Session,
    connection: Option<ConnectionPrompt>,
    remote_command: Option<remote_command::Dialog>,
    forwarding: Option<forwarding::Dialog>,
    rows: Vec<(Arc<TerminalStyledLine>, RenderedTerminalLine)>,
    textures: Textures,
    last_frame: Option<Arc<Frame>>,
    metrics: Option<TerminalGridMetrics>,
    selection: Option<Selection>,
    clipboard: Option<oneshot::Receiver<String>>,
    input_id: Option<egui::Id>,
    focused: bool,
    focus_on_show: bool,
    preedit: String,
    mouse: mouse::State,
    selection_reply: Option<(u64, oneshot::Receiver<Selection>)>,
    link_reply: Option<oneshot::Receiver<super::session::RemotePath>>,
    input_busy: bool,
}

impl TerminalView {
    pub(super) fn new(
        id: u64,
        profile_id: Option<uuid::Uuid>,
        title: String,
        session: Session,
        connection: Option<ConnectionPrompt>,
    ) -> Self {
        Self {
            id,
            profile_id,
            title,
            session,
            connection,
            remote_command: None,
            forwarding: None,
            rows: Vec::new(),
            textures: Textures::default(),
            last_frame: None,
            metrics: None,
            selection: None,
            clipboard: None,
            input_id: None,
            focused: false,
            focus_on_show: true,
            preedit: String::new(),
            mouse: mouse::State::default(),
            selection_reply: None,
            link_reply: None,
            input_busy: false,
        }
    }

    pub(super) fn title(&self) -> &str {
        &self.title
    }

    pub(super) fn id(&self) -> u64 {
        self.id
    }

    pub(super) fn profile_id(&self) -> Option<uuid::Uuid> {
        self.profile_id
    }

    pub(super) fn workspace_text(&self) -> tokio::sync::watch::Receiver<Arc<str>> {
        self.session.workspace_text.clone()
    }

    pub(super) fn window_title(&self) -> Option<Arc<str>> {
        self.session.frames.borrow().as_ref()?.title.clone()
    }

    pub(super) fn x11_forwarding_enabled(&self) -> bool {
        self.session.frames.borrow().as_ref().is_some_and(|frame| {
            !frame.exited() && frame.forwarding.x11 == Some(X11Status::Enabled)
        })
    }

    pub(super) fn connection_state(&self) -> State {
        match self.session.frames.borrow().as_deref() {
            None => State::Connecting,
            Some(frame) if frame.exited() => State::Ended,
            Some(_) => State::Connected,
        }
    }

    pub(super) fn shell_exited(&self) -> bool {
        self.session
            .frames
            .borrow()
            .as_ref()
            .is_some_and(|frame| frame.end == Some(super::session::End::ShellExited))
    }

    pub(super) fn close_message(&self) -> &'static str {
        if self.connection.is_some() {
            "tab-disconnect"
        } else {
            "tab-close"
        }
    }

    pub(super) fn disconnect(&mut self) {
        self.forwarding = None;
        self.remote_command = None;
        self.session.disconnect();
        if let Some(connection) = self.connection.as_mut() {
            connection.reset();
        }
    }

    pub(super) fn request_focus(&mut self) {
        self.session.set_visible(true);
        self.focus_on_show = true;
    }

    pub(super) fn set_visible(&self, visible: bool) {
        self.session.set_visible(visible);
    }

    pub(super) fn latency(&self) -> Option<crate::connection_latency::ConnectionLatencySnapshot> {
        self.session.latency.snapshot()
    }

    pub(super) fn set_latency_foreground(&self, foreground: bool) {
        self.session.latency.set_foreground(foreground);
    }

    pub(super) fn menu_target(&self, focus: Option<egui::Id>) -> bool {
        focus.is_some() && self.input_id == focus
    }

    pub(super) fn dialog_open(&self) -> bool {
        self.remote_command.is_some()
            || self.forwarding.is_some()
            || self
                .connection
                .as_ref()
                .is_some_and(ConnectionPrompt::is_waiting_for_decision)
    }

    pub(super) fn can_run_remote_command(&self) -> bool {
        self.connection.is_some() && self.menu_editable()
    }

    pub(super) fn open_remote_command(&mut self) {
        if self.can_run_remote_command() && !self.dialog_open() {
            self.remote_command = Some(remote_command::Dialog::default());
        }
    }

    pub(super) fn forwarding_connection(&self) -> Option<forwarding::Connection> {
        self.can_run_remote_command()
            .then(|| self.session.intents())
    }

    pub(super) fn open_forwarding(&mut self) {
        if self.can_run_remote_command() && !self.dialog_open() {
            self.forwarding = Some(forwarding::Dialog::default());
        }
    }

    pub(super) fn show_remote_command(&mut self, ui: &egui::Ui, palette: &ThemePalette) {
        let connected = self.can_run_remote_command();
        let intents = self.session.intents();
        if let (Some(dialog), Some(connection)) = (&mut self.forwarding, &self.connection)
            && dialog.show(
                ui.ctx(),
                self.id,
                connection.endpoint(),
                connected.then_some(&intents),
                palette,
            )
        {
            self.forwarding = None;
            self.request_focus();
            ui.ctx().request_repaint();
        }
        if let (Some(dialog), Some(connection)) = (&mut self.remote_command, &self.connection)
            && dialog.show(
                ui.ctx(),
                self.id,
                connection.endpoint(),
                connected,
                &intents,
                color(&palette.overlay),
            )
        {
            self.remote_command = None;
            self.request_focus();
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn menu_editable(&self) -> bool {
        self.session
            .frames
            .borrow()
            .as_ref()
            .is_some_and(|frame| !frame.exited())
    }

    pub(super) fn can_copy(&self) -> bool {
        self.selection.is_some() && self.menu_editable()
    }

    pub(super) fn copy_from_menu(&mut self) {
        if self.can_copy()
            && let Some(frame) = &self.last_frame
        {
            self.copy_selection(frame.revision);
        }
    }

    pub(super) fn paste_from_clipboard(&mut self, text: Option<String>) {
        if self.menu_editable() && self.send(Intent::PasteClipboard(text)) {
            self.selection = None;
            self.selection_reply = None;
        }
    }

    pub(super) fn select_visible_from_menu(&mut self, copy_on_select: bool) {
        let Some(frame) = self
            .session
            .frames
            .borrow()
            .clone()
            .filter(|frame| !frame.exited())
        else {
            return;
        };
        self.selection = visible_selection(frame.terminal.lines.len(), frame.terminal.max_columns);
        self.last_frame = Some(Arc::clone(&frame));
        self.selection_reply = None;
        if copy_on_select {
            self.copy_selection(frame.revision);
        }
    }

    pub(super) fn blur(&mut self) {
        self.cancel_mouse();
        self.selection_reply = None;
        self.link_reply = None;
        self.session.set_visible(false);
        self.set_latency_foreground(false);
        self.focus_on_show = false;
        self.preedit.clear();
        self.clipboard = None;
        if let Some(connection) = self.connection.as_mut() {
            connection.reset();
        }
        if self.focused {
            self.send(Intent::Focus(false));
            self.focused = false;
        }
    }

    pub(super) fn take_remote_path(&mut self) -> Option<super::session::RemotePath> {
        if !self.menu_editable() || self.dialog_open() {
            self.link_reply = None;
            return None;
        }
        match self.link_reply.as_mut()?.try_recv() {
            Ok(path) => {
                self.link_reply = None;
                Some(path)
            }
            Err(oneshot::error::TryRecvError::Empty) => None,
            Err(oneshot::error::TryRecvError::Closed) => {
                self.link_reply = None;
                None
            }
        }
    }

    fn send(&mut self, intent: Intent) -> bool {
        let accepted = self.session.intents().try_send(intent).is_ok();
        self.input_busy = !accepted;
        accepted
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        settings: &AppearanceSettings,
        palette: &ThemePalette,
        show_prompt: bool,
        allow_focus: bool,
    ) {
        let frame = self.session.frames.borrow_and_update().clone();
        let (rect, response) = ui
            .push_id(self.id, |ui| {
                ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag())
            })
            .inner;
        self.input_id = Some(response.id);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Terminal, true, &self.title));
        let primary = egui::PointerButton::Primary;
        if allow_focus
            && frame.as_ref().is_none_or(|frame| frame.recovery.is_none())
            && ui.input(|input| input.focused)
            && (std::mem::take(&mut self.focus_on_show)
                || response.clicked_by(primary)
                || response.drag_started_by(primary)
                || response.is_pointer_button_down_on()
                    && ui.input(|input| input.pointer.button_pressed(primary)))
        {
            response.request_focus();
        }
        let render = render_settings(settings, palette, ui.ctx().theme());
        let Some(frame) = frame else {
            ui.painter()
                .rect_filled(rect, 0, to_color(render.default_background));
            if let Some(connection) = self.connection.as_mut()
                && (show_prompt || !connection.is_waiting_for_decision())
            {
                connection.show(
                    ui.painter(),
                    rect,
                    self.id,
                    to_color(render.default_foreground),
                    color(&palette.overlay),
                );
            } else if self.connection.is_none() && self.profile_id.is_some() {
                let locale = super::i18n::Localizer::current(ui.ctx());
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    locale.text("tab-connecting"),
                    FontId::monospace(13.0),
                    to_color(render.default_foreground),
                );
            }
            return;
        };
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            )
        });

        if let Some(previous) = self.last_frame.replace(Arc::clone(&frame))
            && !Arc::ptr_eq(&previous, &frame)
        {
            if previous.attempt != frame.attempt {
                self.cancel_mouse();
                self.selection = None;
                self.selection_reply = None;
                self.link_reply = None;
                self.metrics = None;
                self.focused = false;
            } else {
                self.update_mouse_selection(&previous.terminal, &frame.terminal, frame.exited());
            }
        }

        let font = FontId::new(
            f32::from(settings.terminal_font_size),
            FontFamily::Name(TERMINAL_FONT.into()),
        );
        let (advance, font_height) =
            ui.fonts_mut(|fonts| (fonts.glyph_width(&font, 'M'), fonts.row_height(&font)));
        let width = advance.max(1.0);
        let line_scale = (f32::from(settings.terminal_line_height_percent) / 100.0).max(1.0);
        let height = font_height.max(1.0) * line_scale;
        let text_area = rect.shrink2(egui::vec2(8.0, 5.0));
        let grid = Grid {
            origin: text_area.min,
            bounds: text_area,
            width,
            height,
        };
        let scale = f64::from(ui.ctx().pixels_per_point());
        if !frame.exited() {
            let metrics = TerminalGridMetrics::from_physical_cells(
                (text_area.width() / width).floor() as usize,
                (text_area.height() / height).floor() as usize,
                f64::from(width) * scale,
                f64::from(height) * scale,
            );
            if let Some(metrics) = metrics.filter(|metrics| self.metrics != Some(*metrics)) {
                if self.send(Intent::Resize(metrics)) {
                    self.metrics = Some(metrics);
                } else {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        let had_focus = self.focused;
        self.interact(ui, &response, &frame, grid, allow_focus, settings);
        let painter = ui.painter().with_clip_rect(rect);
        let renderer = TerminalRenderer::with_terminal_defaults(
            render,
            frame.terminal.foreground_color,
            frame.terminal.background_color,
        );
        painter.rect_filled(rect, 0, to_color(renderer.background()));
        let cursor = grid.cell(
            frame.terminal.cursor_row,
            frame.terminal.cursor_column,
            frame.terminal.cursor_cells.max(1),
        );
        self.paint_rows(
            &painter.with_clip_rect(text_area),
            settings.terminal_color_emoji,
            &frame.terminal,
            &renderer,
            grid,
            &font,
        );
        if let Some(link) = self.mouse.link_hover.and_then(|cell| frame.links.at(cell)) {
            let link_painter = painter.with_clip_rect(text_area);
            let stroke = Stroke::new(1.0, to_color(renderer.foreground()));
            for (row, columns) in &link.spans {
                let area = grid.cell(*row, columns.start, columns.len());
                link_painter.hline(area.x_range(), area.bottom() - 1.0, stroke);
            }
            let response = response
                .clone()
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.on_hover_text_at_pointer(link.action.destination());
        }
        if frame.terminal.cursor_visible && !frame.exited() {
            let should_blink =
                self.focused && settings.terminal_cursor_blink && frame.terminal.cursor_blinking;
            if !should_blink || blink_on(ui.ctx(), TerminalBlink::Slow) {
                let color = to_color(renderer.cursor_color(frame.terminal.cursor_color));
                paint_cursor(
                    &painter.with_clip_rect(text_area),
                    cursor,
                    frame.terminal.cursor_shape,
                    color,
                    self.focused,
                );
            }
        }
        if allow_focus
            && response.has_focus()
            && !frame.exited()
            && let Some(anchor) = ime_anchor(cursor, text_area.intersect(ui.clip_rect()))
        {
            let to_global = ui
                .ctx()
                .layer_transform_to_global(ui.layer_id())
                .unwrap_or_default();
            let global_anchor = to_global * anchor;
            ui.output_mut(|output| {
                output.ime = Some(egui::output::IMEOutput {
                    purpose: egui::IMEPurpose::Terminal,
                    // egui-winit uses `rect` for the native candidate window.
                    rect: global_anchor,
                    cursor_rect: global_anchor,
                    should_interrupt_composition: !had_focus,
                });
            });
            if !self.preedit.is_empty() {
                let painter = painter.with_clip_rect(text_area);
                let galley = painter.layout_no_wrap(
                    self.preedit.clone(),
                    font.clone(),
                    to_color(renderer.foreground()),
                );
                let area =
                    Rect::from_min_size(anchor.min, egui::vec2(galley.size().x, anchor.height()));
                let text_pos = area.left_center() - egui::vec2(0.0, galley.size().y * 0.5);
                painter.rect_filled(area, 0, to_color(renderer.background()));
                painter.galley(text_pos, galley, Color32::PLACEHOLDER);
                painter.hline(
                    area.x_range(),
                    area.bottom(),
                    Stroke::new(1.0, to_color(renderer.foreground())),
                );
            }
        }
        if let Some(offer) = frame.recovery {
            if allow_focus
                && let Some(action) = super::recovery_prompt::show(
                    ui,
                    self.id,
                    rect,
                    frame.notice.as_deref().unwrap_or_default(),
                    offer,
                    palette,
                )
                && self.session.recover(frame.revision, action)
                && action == super::session::reconnect::Action::Retry
            {
                response.request_focus();
            }
            return;
        }
        let notice = frame.notice.clone().or_else(|| {
            let locale = super::i18n::Localizer::current(ui.ctx());
            if let Some(failure) = frame.paste_failure {
                return Some(locale.text(failure.message()).into_owned());
            }
            let x11 = match &frame.forwarding.x11 {
                Some(X11Status::Unavailable(reason)) => {
                    Some(locale.with("ssh-x11-unavailable", [("reason", reason.as_ref().into())]))
                }
                _ => None,
            };
            let agent = frame
                .forwarding
                .agent_unavailable
                .then(|| locale.text("ssh-agent-forwarding-unavailable"));
            match (x11, agent) {
                (Some(x11), Some(agent)) => Some(format!("{x11}\n{agent}")),
                (Some(warning), None) | (None, Some(warning)) => Some(warning.into_owned()),
                (None, None) if self.input_busy => {
                    Some(locale.text("terminal-input-busy").into_owned())
                }
                _ => None,
            }
        });
        if let Some(notice) = notice {
            let notice = painter.layout(
                notice,
                FontId::monospace(12.0),
                to_color(renderer.foreground()),
                (rect.width() - 20.0).max(1.0),
            );
            let pos = rect.right_bottom() - notice.size() - egui::vec2(8.0, 6.0);
            painter.rect_filled(
                Rect::from_min_size(pos, notice.size()).expand(4.0),
                4,
                to_color(renderer.background()),
            );
            painter.galley(pos, notice, Color32::PLACEHOLDER);
        }
    }

    fn interact(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        frame: &Frame,
        grid: Grid,
        allow_focus: bool,
        settings: &AppearanceSettings,
    ) {
        if !allow_focus || !ui.input(|input| input.focused) {
            self.cancel_mouse();
            if self.focused && self.send(Intent::Focus(false)) {
                self.focused = false;
            }
            self.preedit.clear();
            return;
        }
        if let Some(clipboard) = &mut self.clipboard {
            match clipboard.try_recv() {
                Ok(text) => {
                    if !text.trim().is_empty() {
                        ui.ctx().copy_text(text);
                    }
                    self.clipboard = None;
                }
                Err(oneshot::error::TryRecvError::Closed) => self.clipboard = None,
                Err(oneshot::error::TryRecvError::Empty) => {}
            }
        }
        if frame.exited() {
            self.mouse = mouse::State::default();
            self.selection_reply = None;
            return;
        }
        // Keep menu navigation (especially Escape and Enter) out of the PTY.
        let was_open = response.context_menu_opened();
        if !was_open {
            self.handle_mouse(ui, response, frame, grid, settings);
        }
        let menu = if was_open || self.mouse.right_click == mouse::RightClick::Menu {
            response.context_menu(|ui| {
                let locale = super::i18n::Localizer::current(ui.ctx());
                if ui
                    .add_enabled(
                        self.selection.is_some(),
                        egui::Button::new(locale.text("menu-copy")),
                    )
                    .clicked()
                {
                    response.request_focus();
                    self.input(egui::Event::Copy, frame.revision);
                    ui.close();
                }
                if ui.button(locale.text("menu-paste")).clicked() {
                    response.request_focus();
                    self.paste_from_clipboard(None);
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !frame.terminal.lines.is_empty() && frame.terminal.max_columns > 0,
                        egui::Button::new(locale.text("terminal-select-visible")),
                    )
                    .clicked()
                {
                    response.request_focus();
                    self.select_visible_from_menu(settings.copy_selection_on_select);
                    ui.close();
                }
                if self.can_run_remote_command() {
                    ui.separator();
                    if ui.button(locale.text("forward-title")).clicked() {
                        self.open_forwarding();
                        ui.ctx().request_repaint();
                        ui.close();
                    }
                    if ui.button(locale.text("remote-command")).clicked() {
                        self.open_remote_command();
                        ui.ctx().request_repaint();
                        ui.close();
                    }
                }
            })
        } else {
            None
        };
        if was_open || menu.is_some() {
            self.mouse.link_hover = None;
            if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                response.request_focus();
            }
            return;
        }
        let focused = response.has_focus() && ui.input(|input| input.focused);
        let gained_focus = focused && !self.focused;
        if focused != self.focused && self.send(Intent::Focus(focused)) {
            self.focused = focused;
            if !focused {
                self.preedit.clear();
            }
        }
        if focused {
            let events: Vec<_> = ui.input_mut(|input| {
                input
                    .events
                    .extract_if(.., |event| {
                        matches!(
                            event,
                            egui::Event::Key { .. }
                                | egui::Event::Text(_)
                                | egui::Event::Ime(_)
                                | egui::Event::Copy
                                | egui::Event::Cut
                                | egui::Event::Paste(_)
                        )
                    })
                    .collect()
            });
            for event in events {
                if gained_focus && matches!(event, egui::Event::Ime(_)) {
                    continue;
                }
                self.input(event, frame.revision);
            }
        }
    }

    fn input(&mut self, event: egui::Event, revision: u64) {
        match event {
            egui::Event::Text(text)
                if self.preedit.is_empty() && text.len() <= TERMINAL_INPUT_CHUNK_BYTES =>
            {
                self.send(Intent::Commit(text));
            }
            egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                self.preedit = if text.len() <= TERMINAL_INPUT_CHUNK_BYTES {
                    text
                } else {
                    String::new()
                };
            }
            egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                self.preedit.clear();
                if text.len() <= TERMINAL_INPUT_CHUNK_BYTES {
                    self.send(Intent::Commit(text));
                }
            }
            egui::Event::Paste(text) if text.len() <= TERMINAL_PASTE_MAX_BYTES => {
                self.paste_from_clipboard((!text.is_empty()).then_some(text));
            }
            egui::Event::Copy => {
                self.copy_selection(revision);
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if self.preedit.is_empty() => {
                if let Some(key) = terminal_key(key, modifiers.ctrl)
                    && !modifiers.mac_cmd
                {
                    self.send(Intent::Key(
                        key,
                        TerminalModifiers {
                            alt: modifiers.alt,
                            control: modifiers.ctrl,
                            shift: modifiers.shift,
                            meta: false,
                        },
                    ));
                }
            }
            _ => {}
        }
    }

    fn copy_selection(&mut self, revision: u64) -> bool {
        let Some(selection) = self.selection else {
            return false;
        };
        let (reply, receive) = oneshot::channel();
        let Some(source) = self
            .last_frame
            .as_ref()
            .filter(|frame| frame.revision == revision)
            .and_then(|frame| super::session::CopySource::capture(&frame.terminal, selection))
        else {
            return false;
        };
        if self.send(Intent::Copy {
            source,
            selection,
            reply,
        }) {
            self.clipboard = Some(receive);
            return true;
        }
        false
    }

    fn paint_rows(
        &mut self,
        painter: &egui::Painter,
        color_emoji: bool,
        snapshot: &TerminalSnapshot,
        renderer: &TerminalRenderer,
        grid: Grid,
        font: &FontId,
    ) {
        let ctx = painter.ctx();
        let emoji_cache = color_emoji.then(|| emoji::Cache::get(ctx)).flatten();
        self.textures.update(ctx, snapshot);
        self.rows.truncate(snapshot.lines.len());
        for (row, source) in snapshot.lines.iter().enumerate() {
            let cached = self.rows.get(row);
            if cached.is_none_or(|(old, line)| {
                !Arc::ptr_eq(old, source) || line.render_cache_key != renderer.cache_key()
            }) {
                let next = (source.clone(), renderer.render_line(source));
                if row == self.rows.len() {
                    self.rows.push(next);
                } else {
                    self.rows[row] = next;
                }
            }
            let line = &self.rows[row].1;
            for run in &line.backgrounds {
                painter.rect_filled(
                    grid.cell(row, run.column, run.cells),
                    0,
                    to_color(run.background),
                );
            }
            for span in source.images.iter().filter(|span| !span.above_text) {
                self.textures.paint(painter, grid, row, span);
            }
            if let Some((column, cells)) = self
                .selection
                .and_then(|selection| selection_row(selection, row, snapshot.max_columns))
            {
                let paint = |column, cells| {
                    painter.rect_filled(
                        grid.cell(row, column, cells),
                        0,
                        to_color(renderer.selection_background()),
                    );
                };
                if source.visual_to_logical.is_empty() || cells == snapshot.max_columns {
                    paint(column, cells);
                } else {
                    let selected = column..column + cells;
                    let mut start = None;
                    for visual in 0..=snapshot.max_columns {
                        if visual < snapshot.max_columns
                            && selected.contains(&logical_column(source, visual))
                        {
                            start.get_or_insert(visual);
                        } else if let Some(first) = start.take() {
                            paint(first, visual - first);
                        }
                    }
                }
            }
            let row_painter = painter.with_clip_rect(grid.cell(row, 0, snapshot.max_columns));
            for run in &line.runs {
                if run.hidden || run.text.trim().is_empty() || !blink_on(ctx, run.blink) {
                    continue;
                }
                let cell = grid.cell(row, run.column, run.cells);
                if run.text_size == 0 && box_drawing::paint(painter, grid, row, run) {
                    continue;
                }
                let mut font = font.clone();
                if run.font_role == FontRole::Emoji {
                    if let Some(cache) = &emoji_cache
                        && cache.paint(painter, cell, font.size, run)
                    {
                        continue;
                    }
                    font.family = FontFamily::Name(TERMINAL_EMOJI_FONT.into());
                } else if run.bold {
                    font.family = FontFamily::Name(TERMINAL_BOLD_FONT.into());
                }
                paint_cell_text(
                    &row_painter,
                    cell,
                    &run.text,
                    font,
                    to_color(run.foreground),
                );
            }
            for run in &line.decorations {
                if blink_on(ctx, run.blink) {
                    let cell = grid.cell(row, run.column, run.cells);
                    let y = if run.strikethrough {
                        cell.center().y
                    } else {
                        cell.bottom() - 1.0
                    };
                    painter.hline(
                        cell.x_range(),
                        y,
                        Stroke::new(1.0, to_color(run.foreground)),
                    );
                }
            }
            for span in source.images.iter().filter(|span| span.above_text) {
                self.textures.paint(painter, grid, row, span);
            }
        }
    }
}

fn paint_cell_text(painter: &egui::Painter, cell: Rect, text: &str, font: FontId, color: Color32) {
    let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let origin = cell.left_center() - egui::vec2(0.0, galley.size().y * 0.5);
    let mut shape = egui::epaint::TextShape::new(origin, galley, color);
    let ink = shape.visual_bounding_rect();
    // Equal clip rectangles let epaint batch adjacent text into one mesh.
    // Leave room for rounding the text origin to the nearest device pixel.
    if cell
        .shrink(0.5 / shape.galley.pixels_per_point)
        .contains_rect(ink)
    {
        painter.add(shape);
        return;
    }
    let painter = painter.with_clip_rect(cell);
    if ink.is_positive() && !cell.contains_rect(ink) && !text.is_ascii() {
        // Fallback outlines may be wider or taller than the primary font's grid.
        // Fit their painted bounds without changing the snapshot's column positions.
        let margin = 0.5 / shape.galley.pixels_per_point;
        let fit = cell.shrink(margin.min(cell.width().min(cell.height()) / 4.0));
        let scale = (fit.width() / ink.width())
            .min(fit.height() / ink.height())
            .min(1.0);
        let size = ink.size() * scale;
        let top_left = egui::pos2(
            ink.left()
                .clamp(fit.left(), (fit.right() - size.x).max(fit.left())),
            ink.top()
                .clamp(fit.top(), (fit.bottom() - size.y).max(fit.top())),
        );
        shape.transform(egui::emath::TSTransform::new(
            top_left.to_vec2() - ink.min.to_vec2() * scale,
            scale,
        ));
    }
    painter.add(shape);
}

#[derive(Default)]
struct Textures(HashMap<usize, (TerminalImageSpan, egui::TextureHandle)>);

impl Textures {
    fn update(&mut self, ctx: &egui::Context, snapshot: &TerminalSnapshot) {
        if self.0.is_empty() && snapshot.lines.iter().all(|line| line.images.is_empty()) {
            return;
        }
        let limit = ctx.input(|input| input.max_texture_side);
        let mut remaining = 32 * 1024 * 1024;
        let mut next = HashMap::new();
        for span in snapshot.lines.iter().flat_map(|line| &line.images) {
            let image = &span.tile.image;
            // Retain the Arc alongside the texture so its address cannot be recycled.
            let key = Arc::as_ptr(image) as usize;
            let size = [image.width as usize, image.height as usize];
            if next.contains_key(&key)
                || image.rgba.len() > remaining
                || size.iter().any(|&n| n == 0 || n > limit)
            {
                continue;
            }
            remaining -= image.rgba.len();
            let entry = self.0.remove(&key).unwrap_or_else(|| {
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image.rgba);
                (
                    span.clone(),
                    ctx.load_texture("terminal image", pixels, egui::TextureOptions::LINEAR),
                )
            });
            next.insert(key, entry);
        }
        self.0 = next;
    }

    fn paint(&self, painter: &egui::Painter, grid: Grid, row: usize, span: &TerminalImageSpan) {
        if let Some((_, texture)) = self.0.get(&(Arc::as_ptr(&span.tile.image) as usize)) {
            painter.image(
                texture.id(),
                grid.cell(row, span.column, span.cells),
                image_uv(span),
                Color32::WHITE,
            );
        }
    }
}

fn image_uv(span: &TerminalImageSpan) -> Rect {
    let tile = &span.tile;
    let x = f32::from(tile.column);
    let y = f32::from(tile.row);
    let width = f32::from(tile.columns);
    let height = f32::from(tile.rows);
    Rect::from_min_max(
        egui::pos2(x / width, y / height),
        egui::pos2((x + span.cells as f32) / width, (y + 1.0) / height),
    )
}

#[derive(Clone, Copy)]
struct Grid {
    origin: Pos2,
    bounds: Rect,
    width: f32,
    height: f32,
}

impl Grid {
    fn cell(self, row: usize, column: usize, cells: usize) -> Rect {
        let origin = self.origin + Vec2::new(column as f32 * self.width, row as f32 * self.height);
        Rect::from_min_size(origin, egui::vec2(cells as f32 * self.width, self.height))
    }

    fn hit(self, pos: Pos2, snapshot: &TerminalSnapshot) -> Cell {
        let offset = pos - self.origin;
        let row = ((offset.y / self.height) as usize).min(snapshot.lines.len().saturating_sub(1));
        let column = ((offset.x / self.width) as usize).min(snapshot.max_columns.saturating_sub(1));
        (row, column)
    }
}

fn ime_anchor(cursor: Rect, bounds: Rect) -> Option<Rect> {
    if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return None;
    }
    // A worker snapshot can still have the previous grid size after a resize.
    let size = egui::vec2(
        1.0_f32.min(bounds.width()),
        cursor.height().min(bounds.height()),
    );
    let origin = cursor.min.clamp(bounds.min, bounds.max - size);
    Some(Rect::from_min_size(origin, size))
}

fn visible_selection(rows: usize, columns: usize) -> Option<Selection> {
    Some(Selection {
        start: (0, 0),
        end: (rows.checked_sub(1)?, columns.checked_sub(1)?),
    })
}

fn logical_column(line: &axssh_terminal::terminal::TerminalStyledLine, visual: usize) -> usize {
    line.visual_to_logical
        .get(visual)
        .copied()
        .unwrap_or(visual)
}

fn selection_row(selection: Selection, row: usize, columns: usize) -> Option<(usize, usize)> {
    let first = selection.start.min(selection.end);
    let last = selection.start.max(selection.end);
    if !(first.0..=last.0).contains(&row) {
        return None;
    }
    let left = if row == first.0 { first.1 } else { 0 };
    let right = if row == last.0 { last.1 + 1 } else { columns };
    Some((left, right.saturating_sub(left)))
}

fn paint_cursor(
    painter: &egui::Painter,
    cell: Rect,
    shape: TerminalCursorShape,
    color: Color32,
    focused: bool,
) {
    if !focused || shape == TerminalCursorShape::HollowBlock {
        painter.rect_stroke(cell, 0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
    } else {
        let rect = match shape {
            TerminalCursorShape::Underline => {
                Rect::from_min_max(cell.left_bottom() - egui::vec2(0.0, 2.0), cell.max)
            }
            TerminalCursorShape::Beam => {
                Rect::from_min_size(cell.min, egui::vec2(2.0, cell.height()))
            }
            _ => cell,
        };
        painter.rect_filled(
            rect,
            0,
            if shape == TerminalCursorShape::Block {
                color.gamma_multiply(0.62)
            } else {
                color
            },
        );
    }
}

fn blink_on(ctx: &egui::Context, blink: TerminalBlink) -> bool {
    let half_period = match blink {
        TerminalBlink::None => return true,
        TerminalBlink::Slow => 0.5,
        TerminalBlink::Rapid => 0.25,
    };
    let now = ctx.input(|input| input.time);
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(
        half_period - now.rem_euclid(half_period),
    ));
    now.rem_euclid(2.0 * half_period) < half_period
}

pub(super) fn render_settings(
    settings: &AppearanceSettings,
    palette: &ThemePalette,
    theme: egui::Theme,
) -> TerminalRenderSettings {
    let scheme = if theme == egui::Theme::Light {
        TerminalColorScheme::Light
    } else {
        settings.terminal_color_scheme
    };
    let semantic = &settings.terminal_semantic_colors;
    TerminalRenderSettings {
        color_scheme: scheme,
        default_foreground: from_color(super::color(&palette.terminal_foreground)),
        default_background: from_color(super::color(&palette.terminal_background)),
        selection_background: from_color(super::color(&palette.terminal_selection)),
        text_brightness: f64::from(settings.terminal_text_brightness_percent) / 100.0,
        bright_bold_text: settings.bright_bold_text,
        semantic_highlighting: settings.terminal_semantic_highlighting,
        semantic_colors: SemanticColorOverrides {
            success: Color32::from_hex(&semantic.success).ok().map(from_color),
            info: Color32::from_hex(&semantic.info).ok().map(from_color),
            warning: Color32::from_hex(&semantic.warning).ok().map(from_color),
            error: Color32::from_hex(&semantic.error).ok().map(from_color),
        },
    }
}

fn from_color(color: Color32) -> RgbColor {
    RgbColor::new(color.r(), color.g(), color.b())
}

fn to_color(color: RgbColor) -> Color32 {
    Color32::from_rgb(color.red, color.green, color.blue)
}

fn terminal_key(key: egui::Key, control: bool) -> Option<TerminalKey> {
    use egui::Key;
    Some(match key {
        Key::Enter => TerminalKey::Return,
        Key::Backspace => TerminalKey::Backspace,
        Key::Tab => TerminalKey::Tab,
        Key::Escape => TerminalKey::Escape,
        Key::ArrowUp => TerminalKey::Up,
        Key::ArrowDown => TerminalKey::Down,
        Key::ArrowLeft => TerminalKey::Left,
        Key::ArrowRight => TerminalKey::Right,
        Key::Insert => TerminalKey::Insert,
        Key::Delete => TerminalKey::Delete,
        Key::Home => TerminalKey::Home,
        Key::End => TerminalKey::End,
        Key::PageUp => TerminalKey::PageUp,
        Key::PageDown => TerminalKey::PageDown,
        _ => {
            let name = key.symbol_or_name();
            if let Some(function) = name
                .strip_prefix('F')
                .and_then(|value| value.parse::<u8>().ok())
            {
                TerminalKey::Function(function)
            } else if control && key == Key::Space {
                TerminalKey::Text(" ".into())
            } else if control && name.len() == 1 {
                TerminalKey::Text(name.to_ascii_lowercase())
            } else {
                return None;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_fonts_cover_unicode_samples() {
        use std::collections::BTreeSet;

        let samples: BTreeSet<_> = include_str!("terminal/unicode_samples.txt")
            .chars()
            .filter(|ch| !ch.is_whitespace() && *ch != '\u{fe0e}')
            .collect();
        let ctx = egui::Context::default();
        super::super::configure_fonts(&ctx);
        let mut output = ctx.run_ui(Default::default(), |_| {
            ctx.fonts_mut(|fonts| {
                for family in [TERMINAL_FONT, TERMINAL_BOLD_FONT, TERMINAL_EMOJI_FONT] {
                    let coverage = fonts.characters(&FontFamily::Name(family.into()));
                    let missing: String = samples
                        .iter()
                        .filter(|ch| !coverage.contains_key(ch))
                        .collect();
                    assert!(missing.is_empty(), "missing in {family}: {missing}");
                }
            });
        });
        output.textures_delta.clear();
    }

    #[test]
    fn adjacent_text_shares_row_clip_but_overflow_keeps_cell_clip() {
        let ctx = egui::Context::default();
        let row = Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 40.0));
        let narrow = Rect::from_min_size(egui::pos2(120.0, 0.0), egui::vec2(4.0, 40.0));
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let painter = ui.painter().with_clip_rect(row);
            for x in [0.0, 50.0] {
                let cell = Rect::from_min_size(egui::pos2(x, 0.0), egui::vec2(50.0, 40.0));
                paint_cell_text(&painter, cell, "i", FontId::monospace(14.0), Color32::WHITE);
            }
            paint_cell_text(
                &painter,
                narrow,
                "overflow",
                FontId::monospace(14.0),
                Color32::WHITE,
            );
        });
        output.textures_delta.clear();
        let clips: Vec<_> = output
            .shapes
            .iter()
            .filter(|s| matches!(s.shape, egui::Shape::Text(_)))
            .map(|s| s.clip_rect)
            .collect();
        assert_eq!(clips, [row, row, narrow]);
    }

    #[test]
    fn terminal_paints_wide_ink_inside_its_assigned_cells() {
        use axssh_terminal::terminal::TerminalModel;

        let mut terminal = TerminalModel::new(40, 3, 10);
        terminal.process("AⅻB ♥ ♝ ☣ 𝄢 🂢 ㊀ ب क ཀ".as_bytes());
        let snapshot = terminal.snapshot();
        let runs = &snapshot.lines[0].runs;
        assert_eq!((runs[1].column, runs[1].cells), (1, 1));
        assert_eq!(runs[2].column, 2);

        let ctx = egui::Context::default();
        super::super::configure_fonts(&ctx);
        let settings = AppearanceSettings::default();
        let renderer = TerminalRenderer::new(render_settings(
            &settings,
            &settings.theme.dark_palette(),
            egui::Theme::Dark,
        ));
        let (session, _, _) = Session::fixture(Frame {
            revision: 1,
            attempt: 1,
            terminal: snapshot.clone(),
            links: Default::default(),
            end: None,
            notice: None,
            recovery: None,
            paste_failure: None,
            forwarding: Default::default(),
            title: None,
        });
        let mut view = TerminalView::new(1, None, "Terminal".into(), session, None);
        let bounds = Rect::from_min_size(Pos2::ZERO, egui::vec2(500.0, 80.0));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| {
                let font = FontId::new(16.0, FontFamily::Name(TERMINAL_FONT.into()));
                let (width, height) =
                    ui.fonts_mut(|fonts| (fonts.glyph_width(&font, 'M'), fonts.row_height(&font)));
                let grid = Grid {
                    origin: bounds.min,
                    bounds,
                    width,
                    height,
                };
                let painter = ui.painter().with_clip_rect(bounds);
                view.paint_rows(&painter, false, &snapshot, &renderer, grid, &font);
            },
        );
        output.textures_delta.clear();
        for expected in ["ⅻ", "♥", "♝", "☣", "𝄢", "🂢", "㊀", "ب", "क", "ཀ"] {
            let (clip, shape) = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == expected => {
                        Some((shape.clip_rect, text))
                    }
                    _ => None,
                })
                .expect("expected a painted Unicode glyph");
            let ink = shape.visual_bounding_rect();
            assert!(ink.is_positive(), "empty ink for {expected}");
            assert!(
                clip.expand(0.01).contains_rect(ink),
                "{expected} ink {ink:?} extends outside {clip:?}"
            );
        }
    }

    #[test]
    fn terminal_font_fallbacks_cover_symbols_han_and_emoji() {
        let ctx = egui::Context::default();
        super::super::configure_fonts(&ctx);
        let mut output = ctx.run_ui(Default::default(), |_| {
            ctx.fonts_mut(|fonts| {
                let regular = FontId::new(16.0, FontFamily::Name(TERMINAL_FONT.into()));
                let bold = FontId::new(16.0, FontFamily::Name(TERMINAL_BOLD_FONT.into()));
                let emoji = FontId::new(16.0, FontFamily::Name(TERMINAL_EMOJI_FONT.into()));
                let cell_width = fonts.glyph_width(&regular, 'M');
                for font in [&regular, &bold] {
                    for character in ['⣿', '╬', '\u{e0b0}', '∰', '\u{1fb00}', '\u{1cc21}', '𠮷']
                    {
                        assert!(
                            fonts.glyph_width(font, character) > 0.0,
                            "missing {character} in {font:?}"
                        );
                    }
                    let width = fonts.glyph_width(font, '∰');
                    assert!((width - cell_width).abs() < 1.0);
                }
                // egui's has_glyph also rejects characters in the face that supplies
                // the replacement glyph. Measure the actual mapped characters.
                for character in ['😀', '🫠', '🫨'] {
                    assert!(
                        fonts.glyph_width(&emoji, character) > 0.0,
                        "missing {character}"
                    );
                }
                let joined = fonts.layout_no_wrap("👩\u{200d}💻".into(), emoji, Color32::WHITE);
                assert!(joined.size().x <= cell_width * 2.0 + 1.0);
                assert_eq!(joined.rows[0].visuals.mesh.vertices.len(), 4);
            });
        });
        output.textures_delta.clear();
    }

    #[test]
    fn fullwidth_slash_renders_in_two_cells_next_to_ascii() {
        use axssh_terminal::terminal::TerminalModel;

        let mut terminal = TerminalModel::new(30, 3, 10);
        terminal.process("LDLR／PCSK9\r\n\x1b[1;31mOSMR／JAK1".as_bytes());
        let snapshot = terminal.snapshot();

        let ctx = egui::Context::default();
        super::super::configure_fonts(&ctx);
        let mut output = ctx.run_ui(Default::default(), |_| {
            ctx.fonts_mut(|fonts| {
                for (row, suffix, bold) in [(0, "PCSK9", false), (1, "JAK1", true)] {
                    let [_, slash, right, ..] = snapshot.lines[row].runs.as_slice() else {
                        panic!("missing terminal runs for row {row}");
                    };
                    assert_eq!(slash.text, "／");
                    assert_eq!((slash.column, slash.cells), (4, 2));
                    assert_eq!(slash.style.bold, bold);
                    assert_eq!(right.column, 6);
                    assert!(right.text.starts_with(suffix));

                    let family = if bold {
                        TERMINAL_BOLD_FONT
                    } else {
                        TERMINAL_FONT
                    };
                    let font = FontId::new(16.0, FontFamily::Name(family.into()));
                    let cell_width = fonts.glyph_width(&font, 'M');
                    for character in ['／', '＼', '＃', '％', 'Ｌ'] {
                        let width = fonts.glyph_width(&font, character);
                        assert!(
                            width > cell_width && width <= 2.0 * cell_width + 1.0,
                            "{character} must fit a two-cell span in {family}, got {width}"
                        );
                    }
                }
            });
        });
        output.textures_delta.clear();
    }

    #[test]
    fn ime_candidate_anchor_follows_the_focused_terminal_cursor() {
        use axssh_terminal::terminal::TerminalModel;
        use egui::{Event, ImeEvent, RawInput, pos2, vec2};

        let ctx = egui::Context::default();
        super::super::configure_fonts(&ctx);
        let settings = AppearanceSettings::default();
        let palette = settings.theme.dark_palette();
        let mut terminal = TerminalModel::new(30, 12, 10);
        // A full-screen terminal UI may hide the protocol cursor during input.
        terminal.process(b"\x1b[?25l\x1b[5;7H");
        let frame = |revision, terminal: &mut TerminalModel| Frame {
            revision,
            attempt: 1,
            terminal: terminal.snapshot(),
            links: Default::default(),
            end: None,
            notice: None,
            recovery: None,
            paste_failure: None,
            forwarding: Default::default(),
            title: None,
        };
        let (session, updates, mut intents) = Session::fixture(frame(1, &mut terminal));
        let mut view = TerminalView::new(1, None, "Terminal".into(), session, None);
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(900.0, 670.0));
        let pane = Rect::from_min_max(pos2(240.0, 305.0), pos2(880.0, 645.0));
        let mut run = |focused, allow_focus, events| {
            let mut expected_area = None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(viewport),
                    focused,
                    events,
                    ..Default::default()
                },
                |ui| {
                    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                    let font = FontId::new(
                        f32::from(settings.terminal_font_size),
                        FontFamily::Name(TERMINAL_FONT.into()),
                    );
                    // Measure the character grid the same way a viewer sees it.
                    let (width, font_height) = ui.fonts_mut(|fonts| {
                        (fonts.glyph_width(&font, 'M'), fonts.row_height(&font))
                    });
                    let height = font_height
                        * (f32::from(settings.terminal_line_height_percent) / 100.0).max(1.0);
                    expected_area = Some((width, height));
                    view.show(&mut ui, &settings, &palette, false, allow_focus);
                },
            );
            output.textures_delta.clear();
            (output.platform_output.ime, expected_area.unwrap())
        };
        let (ime, (width, height)) = run(true, true, vec![]);
        let first = ime.unwrap();
        let origin = pane.min + vec2(8.0, 5.0);
        assert_eq!(first.rect.min, origin + vec2(width * 6.0, height * 4.0));
        assert_eq!(first.rect, first.cursor_rect);
        assert_eq!(first.rect.width(), 1.0);
        assert!(first.rect.bottom() < pane.bottom());

        terminal.process(b"\x1b[10;19H");
        updates.send_replace(Some(Arc::new(frame(2, &mut terminal))));
        let (ime, _) = run(
            true,
            true,
            vec![Event::Ime(ImeEvent::Preedit {
                text: "zhong".into(),
                active_range_chars: Some(0..5),
            })],
        );
        assert_eq!(
            ime.unwrap().rect.min,
            origin + vec2(width * 18.0, height * 9.0)
        );
        while let Ok(intent) = intents.try_recv() {
            assert!(matches!(intent, Intent::Focus(_) | Intent::Resize(_)));
        }

        run(true, true, vec![Event::Ime(ImeEvent::Commit("中".into()))]);
        assert!(matches!(intents.try_recv(), Ok(Intent::Commit(text)) if text == "中"));
        assert!(intents.try_recv().is_err());
        assert!(run(true, false, vec![]).0.is_none());
        assert!(run(false, true, vec![]).0.is_none());
    }

    #[test]
    fn ime_candidate_anchor_stays_inside_the_grid_during_resize() {
        let bounds = Rect::from_min_max(egui::pos2(100.0, 50.0), egui::pos2(400.0, 289.0));
        let old_cursor = Rect::from_min_size(egui::pos2(510.0, 420.0), egui::vec2(12.0, 18.0));
        let anchor = ime_anchor(old_cursor, bounds).unwrap();
        assert_eq!(anchor.right_bottom(), bounds.right_bottom());
        assert_eq!(anchor.size(), egui::vec2(1.0, 18.0));
        assert!(ime_anchor(old_cursor, bounds.with_max_x(bounds.left())).is_none());
    }

    #[test]
    fn image_rows_share_a_texture_until_cleared() {
        let mut terminal = axssh_terminal::terminal::TerminalModel::new(20, 5, 10);
        terminal.disable_kitty_graphics();
        terminal.process(b"\x1b]1337;File=inline=1;width=2;height=2:iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==\x07");
        let snapshot = terminal.snapshot();
        let ctx = egui::Context::default();
        let mut textures = Textures::default();
        textures.update(&ctx, &snapshot);
        assert_eq!(textures.0.len(), 1);
        let id = textures.0.values().next().unwrap().1.id();
        assert_eq!(
            image_uv(&snapshot.lines[1].images[0]),
            Rect::from_min_max(egui::pos2(0., 0.5), egui::pos2(1., 1.))
        );
        textures.update(&ctx, &snapshot);
        assert_eq!(textures.0.values().next().unwrap().1.id(), id);
        terminal.process(b"\x1b[2J");
        textures.update(&ctx, &terminal.snapshot());
        assert!(textures.0.is_empty());
    }

    #[test]
    fn visible_selection_covers_only_the_current_grid() {
        assert!(visible_selection(0, 80).is_none());
        assert!(visible_selection(24, 0).is_none());
        for (rows, columns) in [(1, 1), (24, 80)] {
            let selection = visible_selection(rows, columns).unwrap();
            for row in 0..rows {
                assert_eq!(selection_row(selection, row, columns), Some((0, columns)));
            }
            assert_eq!(selection_row(selection, rows, columns), None);
        }
    }
}
