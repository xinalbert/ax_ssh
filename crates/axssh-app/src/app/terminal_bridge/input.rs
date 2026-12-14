//! Terminal input application boundary.

use super::keyboard::{NativeTerminalKey, take_native_key};
use super::*;
use crate::app::state::TerminalConnectionId;
use ax_ssh::terminal::TerminalKeyPhase;
use slint::winit_030::winit::keyboard::PhysicalKey;
use std::collections::HashSet;

const MAX_MOUSE_WHEEL_REPORTS: i32 = 256;

/// Encode a bounded source event, then apply the optional alternate-scroll
/// policy to each wheel step. The model remains authoritative about whether
/// the current terminal modes accept this pointer event.
pub(super) fn encode_terminal_mouse_input(
    model: &TerminalModel,
    event: TerminalMouseEvent,
    pixel_x: usize,
    pixel_y: usize,
    repeat_count: i32,
    alternate_scroll_to_home: bool,
) -> Option<Vec<u8>> {
    let repeat_count = repeat_count.clamp(1, MAX_MOUSE_WHEEL_REPORTS) as usize;
    let wheel = matches!(
        event.button,
        TerminalMouseButton::WheelUp
            | TerminalMouseButton::WheelDown
            | TerminalMouseButton::WheelLeft
            | TerminalMouseButton::WheelRight
    );
    if repeat_count > 1 && (event.kind != TerminalMouseEventKind::Press || !wheel) {
        return None;
    }
    let data = model.encode_mouse_event_with_pixels(event, pixel_x, pixel_y)?;
    // A wheel event accepted without reporting can only be alternate-scroll.
    // End every Up/Down step with an unmodified Home to act on the destination
    // line. The receiving application owns the resulting cursor position.
    if alternate_scroll_to_home
        && !model.mouse_reporting().enabled()
        && event.kind == TerminalMouseEventKind::Press
        && matches!(
            event.button,
            TerminalMouseButton::WheelUp | TerminalMouseButton::WheelDown
        )
    {
        let home = encode_key(
            &TerminalKey::Home,
            TerminalModifiers::default(),
            model.application_cursor(),
        )?;
        let mut repeated = Vec::with_capacity((home.len() + data.len()) * repeat_count);
        for _ in 0..repeat_count {
            repeated.extend_from_slice(&data);
            repeated.extend_from_slice(&home);
        }
        return Some(repeated);
    }
    Some(data.repeat(repeat_count))
}

pub(super) fn sync_terminal_query_palette(ui: &AppWindow, state: &Arc<Mutex<AppState>>) {
    let palette = crate::app::view::terminal::terminal_query_palette(ui);
    if let Ok(mut app) = state.lock() {
        app.set_terminal_query_palette(palette);
    }
}

pub(super) struct TerminalInputContext<'a> {
    pub(super) ui: &'a slint::Weak<AppWindow>,
    pub(super) state: &'a Arc<Mutex<AppState>>,
    pub(super) window_router: &'a WindowRouter,
    pub(super) window_id: Uuid,
}

enum TerminalKeyInput<'a> {
    Standard(&'a crate::app::input::NormalizedKeyboardInput),
    Native {
        key: &'a NativeTerminalKey,
        session: FocusedTerminal,
        pressed: &'a RefCell<HashSet<PhysicalKey>>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FocusedTerminal {
    tab_id: Uuid,
    connection_id: TerminalConnectionId,
}

impl FocusedTerminal {
    fn new(tab_id: Uuid, terminal: &TerminalTabState) -> Self {
        Self {
            tab_id,
            connection_id: terminal.connection_id(),
        }
    }
}

impl TerminalInputContext<'_> {
    pub(super) fn dispatch(
        &self,
        tab_id: Uuid,
        input: crate::app::input::NormalizedKeyboardInput,
    ) -> bool {
        self.dispatch_key(tab_id, TerminalKeyInput::Standard(&input))
    }

    fn dispatch_key(&self, tab_id: Uuid, input: TerminalKeyInput<'_>) -> bool {
        let input_started_at = std::time::Instant::now();
        let mut state_lock_elapsed = None;
        let mut worker_request_elapsed = None;
        if let TerminalKeyInput::Standard(input) = input {
            log_terminal_input(input);
        }
        let state_lock_started_at = std::time::Instant::now();
        let result = self
            .state
            .lock()
            .map_err(|_| anyhow::anyhow!("state lock poisoned"))
            .and_then(|mut app| {
                state_lock_elapsed = Some(state_lock_started_at.elapsed());
                if self
                    .window_router
                    .workspace_actions_locked(self.window_id, &app)
                {
                    return Ok((false, false));
                }
                if !self
                    .window_router
                    .owns_terminal_pane(self.window_id, tab_id, &app)
                {
                    return Ok((true, false));
                }
                let terminal = app.terminal(tab_id).context("terminal tab not found")?;
                if !terminal.connected {
                    return Ok((false, false));
                }
                let model = terminal
                    .terminal
                    .as_ref()
                    .context("active tab has no terminal model")?;
                let option_as_meta = app.sessions.settings.terminal.option_as_meta;
                let (data, paste, release) = match input {
                    TerminalKeyInput::Native {
                        key,
                        session,
                        pressed,
                    } => {
                        let repeat = key.phase == TerminalKeyPhase::Repeat;
                        if session != FocusedTerminal::new(tab_id, terminal) {
                            return Ok((repeat, false));
                        }
                        let release = key.phase == TerminalKeyPhase::Release;
                        if release && !pressed.borrow_mut().remove(&key.physical) {
                            return Ok((false, false));
                        }
                        let event = key.terminal_event(option_as_meta);
                        let Some(data) = model.encode_extended_key(&event) else {
                            return Ok((false, false));
                        };
                        if repeat
                            && matches!(key.physical, PhysicalKey::Code(_))
                            && !pressed.borrow().contains(&key.physical)
                        {
                            // Consume before the proxy can fall back to legacy text input.
                            return Ok((true, false));
                        }
                        (data, false, release)
                    }
                    TerminalKeyInput::Standard(input) if input.is_paste => {
                        let data = model
                            .encode_paste(&input.text)
                            .context("terminal paste exceeds the bounded input limit")?;
                        (data, true, false)
                    }
                    TerminalKeyInput::Standard(input) => {
                        let Some(key) =
                            crate::app::input::terminal_key_from_normalized_input(input)
                        else {
                            return Ok((false, false));
                        };
                        let mut modifiers = input.modifiers;
                        if cfg!(target_os = "macos") && !option_as_meta {
                            modifiers.alt = false;
                        }
                        let commit = (!input.uses_native_modifiers && input.is_synthetic)
                            .then(|| model.encode_text_commit(&input.text))
                            .flatten();
                        let Some(data) = commit.or_else(|| model.encode_input_key(&key, modifiers))
                        else {
                            return Ok((false, false));
                        };
                        (data, false, false)
                    }
                };
                {
                    let terminal = app.terminal(tab_id).context("terminal tab not found")?;
                    let worker_request_started_at = std::time::Instant::now();
                    let worker = terminal
                        .worker
                        .as_ref()
                        .context("active terminal has no worker")?;
                    let request_result = if paste {
                        worker.request_send_paste(data)
                    } else {
                        worker.request_send_kind(
                            data,
                            crate::app::state::terminal::TerminalInputKind::Key,
                        )
                    };
                    worker_request_elapsed = Some(worker_request_started_at.elapsed());
                    request_result?;
                }
                if let TerminalKeyInput::Native { key, pressed, .. } = input
                    && !release
                    && matches!(key.physical, PhysicalKey::Code(_))
                {
                    pressed.borrow_mut().insert(key.physical);
                }
                let viewport_changed = !release && app.scroll_terminal_to_bottom(tab_id);
                Ok((true, viewport_changed))
            });
        match result {
            Ok((handled, true)) => {
                log_terminal_input_latency(
                    "handled-and-scrolled",
                    input_started_at.elapsed(),
                    state_lock_elapsed,
                    worker_request_elapsed,
                );
                log_ui_action_outcome("terminal.send-input", "handled-and-scrolled");
                dispatch_terminal_snapshot(self.ui, self.state, tab_id);
                handled
            }
            Ok((handled, false)) => {
                log_terminal_input_latency(
                    if handled { "handled" } else { "ignored" },
                    input_started_at.elapsed(),
                    state_lock_elapsed,
                    worker_request_elapsed,
                );
                log_ui_action_outcome(
                    "terminal.send-input",
                    if handled { "handled" } else { "ignored" },
                );
                handled
            }
            Err(error) => {
                log_terminal_input_latency(
                    "error",
                    input_started_at.elapsed(),
                    state_lock_elapsed,
                    worker_request_elapsed,
                );
                log_ui_action_outcome("terminal.send-input", "error");
                debug!(%error, "terminal input failed");
                set_status(self.ui, &format!("Cannot send terminal input: {error}"));
                true
            }
        }
    }
}

fn report_terminal_focus_state(terminal: &TerminalTabState, focused: bool) -> Result<()> {
    let model = terminal
        .terminal
        .as_ref()
        .context("active terminal has no terminal model")?;
    let Some(data) = model.encode_focus_event(focused) else {
        return Ok(());
    };
    let worker = terminal
        .worker
        .as_ref()
        .context("active terminal has no worker")?;
    worker.request_send_kind(data, crate::app::state::terminal::TerminalInputKind::Focus)
}

fn report_focus_out(app: &AppState, previous: FocusedTerminal) {
    let tab_id = previous.tab_id;
    if let Some(terminal) = app
        .terminal(tab_id)
        .filter(|terminal| terminal.connected && FocusedTerminal::new(tab_id, terminal) == previous)
        && let Err(error) = report_terminal_focus_state(terminal, false)
    {
        debug!(%error, %tab_id, "terminal focus-out report failed");
    }
}

pub(super) fn wire_input(
    ui: &AppWindow,
    state: Arc<Mutex<AppState>>,
    window_router: WindowRouter,
    window_id: Uuid,
) {
    let ui_for_theme = ui.as_weak();
    let state_for_theme = state.clone();
    ui.on_refresh_terminal_appearance(move || {
        log_ui_action("terminal.refresh-appearance");
        // A theme change only changes the visual snapshot; it must not resize or
        // otherwise disturb the PTY worker that owns the active terminal.
        if let Some(ui) = ui_for_theme.upgrade() {
            sync_terminal_query_palette(&ui, &state_for_theme);
        }
        dispatch_active_snapshot(&ui_for_theme, &state_for_theme);
    });

    let focused_terminal = Rc::new(Cell::new(None));
    let focused_for_key = focused_terminal.clone();
    let pressed_keys = Rc::new(RefCell::new(HashSet::new()));
    let pressed_for_key = pressed_keys.clone();
    let ui_for_key = ui.as_weak();
    let state_for_key = state.clone();
    let router_for_key = window_router.clone();
    ui.on_terminal_key(move |request| {
        let Some(tab_id) = parse_uuid(request.terminal_id.as_str(), "terminal", &ui_for_key) else {
            return true;
        };
        let input_event = super::normalized_keyboard_input_from_slint_event(&request.event);
        TerminalInputContext {
            ui: &ui_for_key,
            state: &state_for_key,
            window_router: &router_for_key,
            window_id,
        }
        .dispatch(tab_id, input_event)
    });

    let ui_for_extended = ui.as_weak();
    let state_for_extended = state.clone();
    let router_for_extended = window_router.clone();
    ui.global::<TerminalKeyboard>()
        .on_extended_key(move |id, released| {
            let Some(tab_id) = parse_uuid(id.as_str(), "terminal", &ui_for_extended) else {
                return false;
            };
            let context = TerminalInputContext {
                ui: &ui_for_extended,
                state: &state_for_extended,
                window_router: &router_for_extended,
                window_id,
            };
            let Some(session) = focused_for_key
                .get()
                .filter(|session: &FocusedTerminal| session.tab_id == tab_id)
            else {
                return false;
            };
            let Some(native) = take_native_key(window_id, released) else {
                return false;
            };
            context.dispatch_key(
                tab_id,
                TerminalKeyInput::Native {
                    key: &native,
                    session,
                    pressed: &pressed_for_key,
                },
            )
        });

    let ui_for_resize = ui.as_weak();
    let state_for_resize = state.clone();
    let router_for_resize = window_router.clone();
    ui.on_resize_terminal(move |tab_id, columns, rows, cell_width, cell_height| {
        log_ui_action("terminal.resize");
        let Some(tab_id) = parse_uuid(tab_id.as_str(), "terminal", &ui_for_resize) else {
            return;
        };
        let result = state_for_resize
            .lock()
            .map_err(|_| anyhow::anyhow!("state lock poisoned"))
            .and_then(|mut app| {
                if !router_for_resize.owns_terminal_pane(window_id, tab_id, &app) {
                    anyhow::bail!("terminal pane is no longer visible in this window");
                }
                let columns = columns.max(1) as u32;
                let rows = rows.max(1) as u32;
                let scale_factor = ui_for_resize
                    .upgrade()
                    .map(|ui| f64::from(ui.window().scale_factor()).max(0.01))
                    .unwrap_or(1.0);
                app.resize_terminal_with_metrics(
                    tab_id,
                    columns,
                    rows,
                    f64::from(cell_width) * scale_factor,
                    f64::from(cell_height) * scale_factor,
                )
            });
        match result {
            Ok(true) => {
                log_ui_action_outcome("terminal.resize", "accepted");
                dispatch_terminal_snapshot(&ui_for_resize, &state_for_resize, tab_id);
            }
            Ok(false) => {
                log_ui_action_outcome("terminal.resize", "unchanged");
            }
            Err(error) => {
                log_ui_action_outcome("terminal.resize", "ignored");
                debug!(%error, "terminal resize ignored");
                set_status(&ui_for_resize, &format!("Cannot resize terminal: {error}"));
            }
        }
    });

    let ui_for_scroll = ui.as_weak();
    let state_for_scroll = state.clone();
    let router_for_scroll = window_router.clone();
    ui.on_scroll_terminal(move |tab_id, lines| {
        log_ui_action("terminal.scroll");
        let Some(tab_id) = parse_uuid(tab_id.as_str(), "terminal", &ui_for_scroll) else {
            return;
        };
        let mut before_offset = None;
        let mut after_offset = None;
        let mut viewport = None;
        let mut reporting = None;
        let mut owned = false;
        let changed = state_for_scroll
            .lock()
            .ok()
            .and_then(|mut app| {
                owned = router_for_scroll.owns_terminal_pane(window_id, tab_id, &app);
                if !owned {
                    return None;
                }
                if let Some(model) = app
                    .terminal(tab_id)
                    .and_then(|terminal| terminal.terminal.as_ref())
                {
                    before_offset = Some(model.display_offset());
                    viewport = Some(model.viewport_mode());
                    reporting = Some(model.mouse_reporting());
                }
                let changed = app.scroll_terminal(tab_id, lines);
                after_offset = app
                    .terminal(tab_id)
                    .and_then(|terminal| terminal.terminal.as_ref())
                    .map(TerminalModel::display_offset);
                Some(changed)
            })
            .unwrap_or(false);
        tracing::debug!(
            target: "ax_ssh::terminal_scroll",
            stage = "local-history",
            %window_id,
            tab_id = %tab_id,
            lines,
            owned,
            changed,
            viewport = ?viewport,
            reporting = ?reporting,
            before_offset = ?before_offset,
            after_offset = ?after_offset,
            "terminal scroll callback processed"
        );
        if changed {
            log_ui_action_outcome("terminal.scroll", "changed");
            dispatch_terminal_snapshot(&ui_for_scroll, &state_for_scroll, tab_id);
        } else {
            log_ui_action_outcome("terminal.scroll", "unchanged");
        }
    });

    let ui_for_mouse = ui.as_weak();
    let state_for_mouse = state.clone();
    let router_for_mouse = window_router.clone();
    ui.on_terminal_pointer_input(move |tab_id, input| {
        let Some(tab_id) = parse_uuid(tab_id.as_str(), "terminal", &ui_for_mouse) else {
            return;
        };
        let button = match input.button {
            0 => TerminalMouseButton::Left,
            1 => TerminalMouseButton::Middle,
            2 => TerminalMouseButton::Right,
            3 => TerminalMouseButton::WheelUp,
            4 => TerminalMouseButton::WheelDown,
            5 => TerminalMouseButton::WheelLeft,
            6 => TerminalMouseButton::WheelRight,
            7 => TerminalMouseButton::Auxiliary8,
            8 => TerminalMouseButton::Auxiliary9,
            9 => TerminalMouseButton::None,
            _ => return,
        };
        let kind = match input.kind {
            0 => TerminalMouseEventKind::Press,
            1 => TerminalMouseEventKind::Release,
            2 => TerminalMouseEventKind::Motion,
            _ => return,
        };
        let wheel = matches!(
            button,
            TerminalMouseButton::WheelUp
                | TerminalMouseButton::WheelDown
                | TerminalMouseButton::WheelLeft
                | TerminalMouseButton::WheelRight
        );
        let scale_factor = ui_for_mouse
            .upgrade()
            .map(|ui| f64::from(ui.window().scale_factor()).max(0.01))
            .unwrap_or(1.0);
        let to_physical = |value: f32| {
            (f64::from(value).max(0.0) * scale_factor)
                .floor()
                .clamp(0.0, (usize::MAX - 1) as f64) as usize
                + 1
        };
        let pixel_x = to_physical(input.x);
        let pixel_y = to_physical(input.y);
        let result = state_for_mouse
            .lock()
            .map_err(|_| anyhow::anyhow!("state lock poisoned"))
            .and_then(|mut app| {
                if !router_for_mouse.owns_terminal_pane(window_id, tab_id, &app) {
                    anyhow::bail!("terminal pane is no longer visible in this window");
                }
                let alternate_scroll_to_home =
                    app.sessions.settings.terminal.alternate_scroll_to_home;
                let terminal = app.terminal_mut(tab_id).context("terminal tab not found")?;
                if !terminal.connected {
                    return Ok(true);
                }
                let model = terminal
                    .terminal
                    .as_ref()
                    .context("active tab has no terminal model")?;
                let data = encode_terminal_mouse_input(
                    model,
                    TerminalMouseEvent {
                        kind,
                        button,
                        column: input.column.max(0) as usize,
                        row: input.row.max(0) as usize,
                        modifiers: TerminalMouseModifiers {
                            shift: input.shift,
                            alt: input.alt,
                            control: input.control,
                        },
                    },
                    pixel_x,
                    pixel_y,
                    input.repeat_count,
                    alternate_scroll_to_home,
                );
                if wheel {
                    let reporting = model.mouse_reporting();
                    let route = if data.is_none() {
                        "ignored-by-mode"
                    } else if reporting.enabled() {
                        "mouse-report"
                    } else {
                        "alternate-scroll"
                    };
                    tracing::debug!(
                        target: "ax_ssh::terminal_scroll",
                        stage = "wheel-route",
                        %window_id,
                        %tab_id,
                        ?button,
                        repeat_count = input.repeat_count.clamp(1, MAX_MOUSE_WHEEL_REPORTS),
                        shift = input.shift,
                        alt = input.alt,
                        control = input.control,
                        viewport = ?model.viewport_mode(),
                        ?reporting,
                        application_cursor = model.application_cursor(),
                        alternate_scroll_to_home,
                        route,
                        "terminal wheel event encoded"
                    );
                }
                let Some(data) = data else {
                    return Ok(true);
                };
                let worker = terminal
                    .worker
                    .as_ref()
                    .context("active terminal has no worker")?;
                if kind == TerminalMouseEventKind::Motion {
                    worker.request_send_motion_kind(
                        data,
                        crate::app::state::terminal::TerminalInputKind::Pointer,
                    )
                } else {
                    let result = worker.request_send_kind(
                        data,
                        crate::app::state::terminal::TerminalInputKind::Pointer,
                    );
                    if wheel {
                        tracing::debug!(
                            target: "ax_ssh::terminal_scroll",
                            stage = "wheel-enqueue",
                            %window_id,
                            %tab_id,
                            queued = result.is_ok(),
                            "terminal wheel worker request completed"
                        );
                    }
                    result.map(|()| true)
                }
            });
        match result {
            Ok(true) => {}
            Ok(false) => {
                debug!(%tab_id, "terminal mouse motion dropped under worker backpressure");
            }
            Err(error) => {
                debug!(%error, "terminal mouse event failed");
                set_status(
                    &ui_for_mouse,
                    &format!("Cannot send terminal mouse event: {error}"),
                );
            }
        }
    });

    let focused_terminal_for_callback = focused_terminal;
    let ui_for_focus_report = ui.as_weak();
    let state_for_focus_report = state.clone();
    let router_for_focus_report = window_router.clone();
    ui.on_terminal_focus_state(move |tab_id, focused| {
        let requested_tab_id = if tab_id.is_empty() {
            None
        } else {
            let Some(tab_id) = parse_uuid(tab_id.as_str(), "terminal", &ui_for_focus_report) else {
                return;
            };
            Some(tab_id)
        };
        let Ok(app) = state_for_focus_report.lock() else {
            debug!("terminal focus update failed: state lock poisoned");
            return;
        };
        if focused {
            let Some(tab_id) = requested_tab_id else {
                return;
            };
            let Some(terminal) = app.terminal(tab_id).filter(|terminal| {
                terminal.connected
                    && router_for_focus_report.owns_terminal_pane(window_id, tab_id, &app)
            }) else {
                return;
            };
            let session = FocusedTerminal::new(tab_id, terminal);
            if focused_terminal_for_callback.get() == Some(session) {
                return;
            }
            pressed_keys.borrow_mut().clear();
            if let Some(previous) = focused_terminal_for_callback.replace(None) {
                report_focus_out(&app, previous);
            }
            match report_terminal_focus_state(terminal, true) {
                Ok(()) => focused_terminal_for_callback.set(Some(session)),
                Err(error) => {
                    debug!(%error, %tab_id, "terminal focus-in report failed");
                }
            }
        } else {
            if let Some(previous) = focused_terminal_for_callback.get()
                && requested_tab_id.is_none_or(|tab_id| tab_id == previous.tab_id)
            {
                focused_terminal_for_callback.set(None);
                pressed_keys.borrow_mut().clear();
                report_focus_out(&app, previous);
            }
        }
    });
}
