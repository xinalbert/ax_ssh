use super::*;
use crate::app::state::TerminalConnectionId;
use ax_ssh::terminal::TerminalPointerShape;
use i_slint_core::{cursor::MouseCursorInner, items::BuiltInMouseCursor};

fn terminal_pointer_shape(shape: TerminalPointerShape) -> MouseCursorInner {
    use BuiltInMouseCursor as Cursor;
    use TerminalPointerShape as Shape;

    MouseCursorInner::BuiltIn(match shape {
        Shape::Default => Cursor::Default,
        Shape::Help => Cursor::Help,
        Shape::Pointer => Cursor::Pointer,
        Shape::Progress => Cursor::Progress,
        Shape::Wait => Cursor::Wait,
        Shape::Crosshair => Cursor::Crosshair,
        Shape::Alias => Cursor::Alias,
        Shape::Copy => Cursor::Copy,
        Shape::Move => Cursor::Move,
        Shape::NoDrop => Cursor::NoDrop,
        Shape::NotAllowed => Cursor::NotAllowed,
        Shape::Grab => Cursor::Grab,
        Shape::Grabbing => Cursor::Grabbing,
        Shape::ColResize => Cursor::ColResize,
        Shape::RowResize => Cursor::RowResize,
        Shape::NResize => Cursor::NResize,
        Shape::EResize => Cursor::EResize,
        Shape::SResize => Cursor::SResize,
        Shape::WResize => Cursor::WResize,
        Shape::NeResize => Cursor::NeResize,
        Shape::NwResize => Cursor::NwResize,
        Shape::SeResize => Cursor::SeResize,
        Shape::SwResize => Cursor::SwResize,
        Shape::EwResize => Cursor::EwResize,
        Shape::NsResize => Cursor::NsResize,
        Shape::NeswResize => Cursor::NeswResize,
        Shape::NwseResize => Cursor::NwseResize,
        _ => Cursor::Text,
    })
}

fn terminal_connection_id(id: Option<TerminalConnectionId>) -> SharedString {
    match id {
        Some(TerminalConnectionId::Remote(Some(attempt))) => attempt.to_string().into(),
        Some(TerminalConnectionId::Local(generation)) => generation.to_string().into(),
        Some(TerminalConnectionId::Remote(None)) | None => SharedString::default(),
    }
}

pub(in crate::app) fn set_tab_status(
    state: &Arc<Mutex<AppState>>,
    ui: &slint::Weak<AppWindow>,
    tab_id: Uuid,
    message: &str,
) {
    match state.lock() {
        Ok(mut app) => {
            let Some(terminal) = app.terminal_mut(tab_id) else {
                return;
            };
            terminal.status = message.to_owned();
        }
        Err(_) => {
            set_status(ui, "State lock poisoned");
            return;
        }
    }
    dispatch_active_snapshot(ui, state);
}

pub(in crate::app) fn dispatch_active_snapshot(
    ui: &slint::Weak<AppWindow>,
    state: &Arc<Mutex<AppState>>,
) {
    refresh_workspace(ui, state);
}

pub(in crate::app) fn dispatch_terminal_output_snapshot(
    ui: &slint::Weak<AppWindow>,
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
    output_received_at: std::time::Instant,
) {
    dispatch_terminal_snapshot_at(ui, state, tab_id, Some(output_received_at));
}

/// Create a bounded terminal snapshot at the presentation deadline and retain
/// it for the UI callback. Returning `false` means the parser consumed output
/// but it produced neither changed rows nor changed visible terminal state, so
/// scheduling a Slint redraw would be redundant.
pub(in crate::app) fn prepare_terminal_output_snapshot(
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
) -> bool {
    let Ok(mut app) = state.lock() else {
        return false;
    };
    app.terminal_mut(tab_id)
        .is_some_and(TerminalTabState::prepare_terminal_output_snapshot)
}

pub(in crate::app) fn dispatch_terminal_snapshot(
    ui: &slint::Weak<AppWindow>,
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
) {
    dispatch_terminal_snapshot_at(ui, state, tab_id, None);
}

fn dispatch_terminal_snapshot_at(
    ui: &slint::Weak<AppWindow>,
    state: &Arc<Mutex<AppState>>,
    tab_id: Uuid,
    output_received_at: Option<std::time::Instant>,
) {
    if let Some(router) = global_window_router() {
        if router.terminal_is_visible(tab_id) {
            refresh_workspace_multi_window(
                ui,
                state,
                &router,
                WorkspaceRefreshRequest::Terminal {
                    tab_id,
                    output_received_at,
                },
            );
        }
        return;
    }
    error!(%tab_id, "cannot refresh terminal before window routing is installed");
}

pub(super) fn duration_micros(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

pub(in crate::app) fn apply_active_snapshot(
    ui: &AppWindow,
    snapshot: ActiveTabSnapshot,
    workspace_tab_id: Option<Uuid>,
) {
    let active_kind = snapshot.kind;
    let active_pane_id = snapshot.id.map(|id| id.to_string()).unwrap_or_default();
    let active_tab_id = workspace_tab_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| active_pane_id.clone());
    ui.set_active_tab_id(active_tab_id.into());
    ui.set_active_pane_id(active_pane_id.into());
    ui.set_active_profile_id(
        snapshot
            .profile_id
            .map(|id| id.to_string())
            .unwrap_or_default()
            .into(),
    );
    ui.set_active_tab_kind(snapshot.kind.into());
    ui.set_active_tab_title(snapshot.title.into());
    ui.set_active_tab_status(snapshot.status.into());
    let notice = snapshot.notice;
    ui.set_active_tab_notice_visible(notice.visible);
    ui.set_active_tab_notice_severity(notice.severity.into());
    ui.set_active_tab_notice_kind(terminal_notice_kind(notice.kind));
    ui.set_active_tab_notice_message(notice.message.into());
    ui.set_active_tab_notice_primary_action(notice.primary_action.as_ref().into());
    ui.set_active_tab_notice_restart(notice.restart);
    ui.set_active_tab_notice_secondary_action(notice.secondary_action.as_ref().into());
    if let Some(editor) = snapshot.editor {
        ui.set_editor_credential_storage(editor.credential_storage.clone().into());
        ui.set_editor_default_credential_storage(editor.default_credential_storage.clone().into());
        let draft_id = editor.draft_id.to_string();
        if ui.get_editor_draft_id().as_str() != draft_id {
            ui.set_editor_profile_id(
                editor
                    .profile_id
                    .map(|profile_id| profile_id.to_string())
                    .unwrap_or_default()
                    .into(),
            );
            ui.set_editor_name(editor.name.into());
            ui.set_editor_group_name(editor.group_name.into());
            ui.set_editor_system_icon_override(editor.system_icon_override.into());
            ui.set_editor_automatic_system_icon(editor.automatic_system_icon.into());
            ui.set_editor_detected_system_release(editor.detected_system_release.into());
            ui.set_editor_protocol(editor.protocol.into());
            ui.set_editor_host(editor.host.into());
            ui.set_editor_port(editor.port.into());
            ui.set_editor_username(editor.username.into());
            ui.set_editor_auth_method(editor.auth_method.into());
            ui.set_editor_private_key_path(editor.private_key_path.into());
            ui.set_editor_sftp_remote_path(editor.sftp_remote_path.into());
            ui.set_editor_sftp_local_path(editor.sftp_local_path.into());
            ui.set_editor_sftp_override_limits(editor.sftp_override_limits);
            ui.set_editor_sftp_per_tab_transfers(editor.sftp_per_tab_transfers);
            ui.set_editor_sftp_rate_limit_mib_per_second(editor.sftp_rate_limit_mib_per_second);
            ui.set_editor_x11_forwarding_mode(editor.x11_forwarding_mode.into());
            ui.set_editor_forward_agent(editor.forward_agent);
            ui.set_editor_serial_port(editor.serial_port.into());
            ui.set_editor_serial_baud_rate(editor.serial_baud_rate.into());
            ui.set_editor_serial_data_bits(editor.serial_data_bits.into());
            ui.set_editor_serial_stop_bits(editor.serial_stop_bits.into());
            ui.set_editor_serial_parity(editor.serial_parity.into());
            ui.set_editor_serial_flow_control(editor.serial_flow_control.into());
            // The Slint editor resets its local fields when this identity changes.
            // Publish it last so all source values form one coherent draft.
            ui.set_editor_draft_id(draft_id.into());
        }
    }
    if active_kind == "sftp" {
        apply_sftp_snapshot(ui, snapshot.sftp);
    }
    apply_security_prompt(ui, snapshot.security_prompt);
}

pub(super) fn apply_terminal_panes(
    ui: &AppWindow,
    panes: Vec<WindowTerminalPane>,
    dividers: Vec<PaneDividerPlacement>,
) {
    let settings = terminal_render_settings(ui);

    let current_panes = ui.get_terminal_panes();
    let panes = panes
        .into_iter()
        .enumerate()
        .map(|(index, pane)| {
            let current = current_panes.row_data(index).filter(|current| {
                current.terminal.terminal_id.as_str() == pane.placement.tab_id.to_string()
            });
            terminal_pane_view(ui, settings, pane, current.as_ref())
        })
        .collect::<Vec<_>>();
    let dividers = dividers
        .into_iter()
        .map(|divider| TerminalPaneDividerView {
            id: divider.id,
            x: divider.x,
            y: divider.y,
            width: divider.width,
            height: divider.height,
            ratio: divider.ratio,
            vertical: divider.vertical,
        })
        .collect::<Vec<_>>();
    if update_terminal_pane_snapshot_models(
        &ui.get_terminal_panes(),
        &ui.get_terminal_dividers(),
        &panes,
        &dividers,
    ) {
        return;
    }
    ui.set_terminal_panes(ModelRc::new(VecModel::from(panes)));
    ui.set_terminal_dividers(ModelRc::new(VecModel::from(dividers)));
}

pub(super) fn apply_terminal_pane_updates(ui: &AppWindow, panes: Vec<WindowTerminalPane>) -> usize {
    let current_panes = ui.get_terminal_panes();
    let settings = terminal_render_settings(ui);
    let mut applied = 0usize;
    for pane in panes {
        let terminal_id = pane.placement.tab_id.to_string();
        let Some(index) = (0..current_panes.row_count()).find(|index| {
            current_panes.row_data(*index).is_some_and(|current| {
                current.terminal.terminal_id.as_str() == terminal_id.as_str()
            })
        }) else {
            continue;
        };
        let Some(current) = current_panes.row_data(index) else {
            continue;
        };
        let updated = terminal_pane_view_incremental(ui, settings, pane, Some(&current));
        if !terminal_pane_shallow_eq(&current, &updated) {
            current_panes.set_row_data(index, updated);
        }
        applied = applied.saturating_add(1);
    }
    applied
}

fn terminal_pane_view(
    ui: &AppWindow,
    settings: TerminalRenderSettings,
    pane: WindowTerminalPane,
    current: Option<&TerminalPaneView>,
) -> TerminalPaneView {
    TerminalPaneView {
        terminal: terminal_view_from_snapshot(
            pane.placement.tab_id,
            pane.snapshot,
            settings,
            current.map(|current| &current.terminal),
            ui,
        ),
        x: pane.placement.x,
        y: pane.placement.y,
        width: pane.placement.width,
        height: pane.placement.height,
        focused: pane.placement.focused,
        closable: pane.closable,
    }
}

fn terminal_pane_view_incremental(
    ui: &AppWindow,
    settings: TerminalRenderSettings,
    pane: WindowTerminalPane,
    current: Option<&TerminalPaneView>,
) -> TerminalPaneView {
    let Some(current) = current else {
        return terminal_pane_view(ui, settings, pane, None);
    };
    let terminal = terminal_view_from_snapshot_incremental(
        pane.placement.tab_id,
        pane.snapshot,
        settings,
        &current.terminal,
        ui,
    );
    TerminalPaneView {
        terminal,
        x: pane.placement.x,
        y: pane.placement.y,
        width: pane.placement.width,
        height: pane.placement.height,
        focused: pane.placement.focused,
        closable: pane.closable,
    }
}

pub(in crate::app) fn terminal_query_palette(
    ui: &AppWindow,
) -> ax_ssh::terminal::TerminalQueryPalette {
    TerminalRenderer::new(terminal_render_settings(ui)).query_palette()
}

fn terminal_render_settings(ui: &AppWindow) -> TerminalRenderSettings {
    TerminalRenderSettings {
        color_scheme: TerminalColorScheme::from_setting(ui.get_terminal_color_scheme().as_str()),
        default_foreground: to_rgb_color(ui.get_theme_terminal_foreground()),
        default_background: to_rgb_color(ui.get_theme_terminal_background()),
        selection_background: to_rgb_color(ui.get_theme_terminal_selection()),
        text_brightness: f64::from(ui.get_terminal_text_brightness().clamp(0.60, 1.20)),
        bright_bold_text: ui.get_bright_bold_text(),
        semantic_highlighting: ui.get_terminal_semantic_highlighting(),
        semantic_colors: SemanticColorOverrides {
            success: semantic_color_override(ui.get_terminal_semantic_success_color().as_str()),
            info: semantic_color_override(ui.get_terminal_semantic_info_color().as_str()),
            warning: semantic_color_override(ui.get_terminal_semantic_warning_color().as_str()),
            error: semantic_color_override(ui.get_terminal_semantic_error_color().as_str()),
        },
    }
}

fn semantic_color_override(value: &str) -> Option<RgbColor> {
    let value = value.trim().strip_prefix('#')?;
    let bytes = value.as_bytes();
    let [red_a, red_b, green_a, green_b, blue_a, blue_b] = bytes else {
        return None;
    };
    Some(RgbColor::new(
        semantic_hex_byte(*red_a, *red_b)?,
        semantic_hex_byte(*green_a, *green_b)?,
        semantic_hex_byte(*blue_a, *blue_b)?,
    ))
}

fn semantic_hex_byte(high: u8, low: u8) -> Option<u8> {
    Some(semantic_hex_digit(high)? * 16 + semantic_hex_digit(low)?)
}

fn semantic_hex_digit(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

pub(super) fn update_terminal_pane_snapshot_models(
    current_panes: &ModelRc<TerminalPaneView>,
    current_dividers: &ModelRc<TerminalPaneDividerView>,
    panes: &[TerminalPaneView],
    dividers: &[TerminalPaneDividerView],
) -> bool {
    if current_panes.row_count() != panes.len() || current_dividers.row_count() != dividers.len() {
        return false;
    }
    let panes_match = panes.iter().enumerate().all(|(index, pane)| {
        current_panes
            .row_data(index)
            .is_some_and(|current| current.terminal.terminal_id == pane.terminal.terminal_id)
    });
    let dividers_match = dividers.iter().enumerate().all(|(index, divider)| {
        current_dividers
            .row_data(index)
            .is_some_and(|current| current.id == divider.id && current.vertical == divider.vertical)
    });
    if !panes_match || !dividers_match {
        return false;
    }
    for (index, mut pane) in panes.iter().cloned().enumerate() {
        if let Some(current) = current_panes.row_data(index) {
            let models_reused = reuse_terminal_render_models(&current.terminal, &mut pane.terminal);
            if models_reused && terminal_pane_shallow_eq(&current, &pane) {
                continue;
            }
        }
        current_panes.set_row_data(index, pane);
    }
    for (index, divider) in dividers.iter().cloned().enumerate() {
        if current_dividers.row_data(index).as_ref() != Some(&divider) {
            current_dividers.set_row_data(index, divider);
        }
    }
    true
}

pub(super) fn reuse_terminal_render_models(
    current: &TerminalViewState,
    updated: &mut TerminalViewState,
) -> bool {
    // TerminalGrid already observes these nested models. Reuse them so output
    // emits a direct row notification without replacing the focused pane.
    if current
        .render_lines
        .as_any()
        .downcast_ref::<VecModel<TerminalRenderLine>>()
        .is_none()
    {
        return false;
    }

    let updated_cursor = updated.cursor_state.iter().collect::<Vec<_>>();
    let cursor_reused = replace_vec_model_rows(&current.cursor_state, updated_cursor);
    if cursor_reused {
        updated.cursor_state = current.cursor_state.clone();
    }

    let mut updated_lines = updated.render_lines.iter().collect::<Vec<_>>();
    for (index, updated_line) in updated_lines.iter_mut().enumerate() {
        let Some(current_line) = current.render_lines.row_data(index) else {
            continue;
        };
        if terminal_render_line_revision_matches(&current_line, updated_line) {
            // Reuse unchanged rows without touching their nested run models.
            *updated_line = current_line;
            continue;
        }
        reuse_terminal_render_line_models(&current_line, updated_line);
    }
    let lines_reused = replace_vec_model_rows(&current.render_lines, updated_lines);
    if lines_reused {
        updated.render_lines = current.render_lines.clone();
    }
    cursor_reused && lines_reused
}

/// Keep the Slint row item identity stable while updating only its nested
/// background, decoration, and text models. Both Skia and software consume
/// this same model contract; renderer-specific caching happens afterwards.
fn reuse_terminal_render_line_models(
    current: &TerminalRenderLine,
    updated: &mut TerminalRenderLine,
) {
    let updated_images = updated.images.iter().collect::<Vec<_>>();
    if replace_vec_model_rows(&current.images, updated_images) {
        updated.images = current.images.clone();
    }
    let updated_foreground_images = updated.foreground_images.iter().collect::<Vec<_>>();
    if replace_vec_model_rows(&current.foreground_images, updated_foreground_images) {
        updated.foreground_images = current.foreground_images.clone();
    }

    let updated_backgrounds = updated.backgrounds.iter().collect::<Vec<_>>();
    if replace_vec_model_rows(&current.backgrounds, updated_backgrounds) {
        updated.backgrounds = current.backgrounds.clone();
    }

    let updated_decorations = updated.decorations.iter().collect::<Vec<_>>();
    if replace_vec_model_rows(&current.decorations, updated_decorations) {
        updated.decorations = current.decorations.clone();
    }

    let updated_runs = updated.runs.iter().collect::<Vec<_>>();
    if replace_vec_model_rows(&current.runs, updated_runs) {
        updated.runs = current.runs.clone();
    }

    let updated_shaped_runs = updated.shaped_runs.iter().collect::<Vec<_>>();
    if replace_vec_model_rows(&current.shaped_runs, updated_shaped_runs) {
        updated.shaped_runs = current.shaped_runs.clone();
    }

    let visual_to_logical = updated.visual_to_logical.iter().collect::<Vec<_>>();
    if replace_vec_model_rows(&current.visual_to_logical, visual_to_logical) {
        updated.visual_to_logical = current.visual_to_logical.clone();
    }

    let logical_to_visual = updated.logical_to_visual.iter().collect::<Vec<_>>();
    if replace_vec_model_rows(&current.logical_to_visual, logical_to_visual) {
        updated.logical_to_visual = current.logical_to_visual.clone();
    }

    let visual_rtl = updated.visual_rtl.iter().collect::<Vec<_>>();
    if replace_vec_model_rows(&current.visual_rtl, visual_rtl) {
        updated.visual_rtl = current.visual_rtl.clone();
    }
}

fn terminal_render_line_revision_matches(
    current: &TerminalRenderLine,
    updated: &TerminalRenderLine,
) -> bool {
    terminal_render_line_revision_is_known(current)
        && terminal_render_line_revision_is_known(updated)
        && current.source_revision_low == updated.source_revision_low
        && current.source_revision_high == updated.source_revision_high
        && current.render_cache_key_low == updated.render_cache_key_low
        && current.render_cache_key_high == updated.render_cache_key_high
}

fn terminal_render_line_revision_is_known(line: &TerminalRenderLine) -> bool {
    (line.source_revision_low != 0 || line.source_revision_high != 0)
        && (line.render_cache_key_low != 0 || line.render_cache_key_high != 0)
}

fn terminal_pane_shallow_eq(current: &TerminalPaneView, updated: &TerminalPaneView) -> bool {
    let current_terminal = &current.terminal;
    let updated_terminal = &updated.terminal;
    current.x == updated.x
        && current.y == updated.y
        && current.width == updated.width
        && current.height == updated.height
        && current.focused == updated.focused
        && current.closable == updated.closable
        && current_terminal.terminal_id == updated_terminal.terminal_id
        && current_terminal.media_mode == updated_terminal.media_mode
        && current_terminal.media_status == updated_terminal.media_status
        && current_terminal.transcript == updated_terminal.transcript
        && current_terminal.connected == updated_terminal.connected
        && current_terminal.connection_id == updated_terminal.connection_id
        && current_terminal.selection_revision == updated_terminal.selection_revision
        && current_terminal.notice == updated_terminal.notice
        && current_terminal.content_columns == updated_terminal.content_columns
        && current_terminal.fixed_columns == updated_terminal.fixed_columns
        && current_terminal.font_family == updated_terminal.font_family
        && current_terminal.emoji_font_family == updated_terminal.emoji_font_family
        && current_terminal.shortcut_fonts == updated_terminal.shortcut_fonts
        && current_terminal.font_registry_generation == updated_terminal.font_registry_generation
        && current_terminal.font_size == updated_terminal.font_size
        && current_terminal.line_height_percent == updated_terminal.line_height_percent
        && current_terminal.foreground == updated_terminal.foreground
        && current_terminal.background == updated_terminal.background
        && current_terminal.selection_background == updated_terminal.selection_background
        && current_terminal.compact_rendering == updated_terminal.compact_rendering
        && current_terminal.row_render_cache == updated_terminal.row_render_cache
        && current_terminal.pointer_shape == updated_terminal.pointer_shape
        && current_terminal.mouse_button_reporting == updated_terminal.mouse_button_reporting
        && current_terminal.mouse_wheel_reporting == updated_terminal.mouse_wheel_reporting
        && current_terminal.bell_revision == updated_terminal.bell_revision
        && current_terminal.display_offset == updated_terminal.display_offset
        && current_terminal.viewport_detached == updated_terminal.viewport_detached
        && current_terminal.alternate_screen == updated_terminal.alternate_screen
        && current_terminal.right_click_copy_or_paste == updated_terminal.right_click_copy_or_paste
        && current_terminal.copy_selection_on_select == updated_terminal.copy_selection_on_select
        && current_terminal.option_as_meta == updated_terminal.option_as_meta
        && current_terminal.copy_selection_shortcut == updated_terminal.copy_selection_shortcut
        && current_terminal.paste_shortcut == updated_terminal.paste_shortcut
        && current_terminal.select_all_shortcut == updated_terminal.select_all_shortcut
        && current_terminal.mouse_local_selection_priority
            == updated_terminal.mouse_local_selection_priority
}

pub(in crate::app) fn update_terminal_render_lines(
    current: &ModelRc<TerminalRenderLine>,
    lines: &[TerminalRenderLine],
) -> bool {
    let Some(current_lines) = current
        .as_any()
        .downcast_ref::<VecModel<TerminalRenderLine>>()
    else {
        return false;
    };
    if current.row_count() != lines.len() {
        current_lines.set_vec(lines.to_vec());
        return true;
    }
    for (index, line) in lines.iter().cloned().enumerate() {
        let Some(current_line) = current.row_data(index) else {
            return false;
        };
        if terminal_render_line_revision_matches(&current_line, &line) {
            continue;
        }
        let mut line = line;
        reuse_terminal_render_line_models(&current_line, &mut line);
        if current_line != line {
            current_lines.set_row_data(index, line);
        }
    }
    true
}

pub(super) fn replace_vec_model_rows<T: Clone + PartialEq + 'static>(
    model: &ModelRc<T>,
    rows: Vec<T>,
) -> bool {
    let Some(vec_model) = model.as_any().downcast_ref::<VecModel<T>>() else {
        return false;
    };
    if model.row_count() == rows.len() {
        for (index, row) in rows.into_iter().enumerate() {
            if model.row_data(index).as_ref() != Some(&row) {
                vec_model.set_row_data(index, row);
            }
        }
    } else {
        vec_model.set_vec(rows);
    }
    true
}

pub(in crate::app) fn apply_terminal_pane_layout(ui: &AppWindow, layout: PaneLayout) -> bool {
    update_terminal_pane_layout_models(
        &ui.get_terminal_panes(),
        &ui.get_terminal_dividers(),
        layout,
    )
}

pub(super) fn update_terminal_pane_layout_models(
    panes: &ModelRc<TerminalPaneView>,
    dividers: &ModelRc<TerminalPaneDividerView>,
    layout: PaneLayout,
) -> bool {
    if panes.row_count() != layout.panes.len() || dividers.row_count() != layout.dividers.len() {
        return false;
    }

    let pane_updates = layout
        .panes
        .into_iter()
        .enumerate()
        .map(|(index, placement)| {
            let mut pane = panes.row_data(index)?;
            if pane.terminal.terminal_id.as_str() != placement.tab_id.to_string() {
                return None;
            }
            let changed = pane.x != placement.x
                || pane.y != placement.y
                || pane.width != placement.width
                || pane.height != placement.height
                || pane.focused != placement.focused;
            pane.x = placement.x;
            pane.y = placement.y;
            pane.width = placement.width;
            pane.height = placement.height;
            pane.focused = placement.focused;
            Some(changed.then_some((index, pane)))
        })
        .collect::<Option<Vec<_>>>();
    let divider_updates = layout
        .dividers
        .into_iter()
        .enumerate()
        .map(|(index, placement)| {
            let divider = dividers.row_data(index)?;
            if divider.id != placement.id || divider.vertical != placement.vertical {
                return None;
            }
            let updated = TerminalPaneDividerView {
                id: placement.id,
                x: placement.x,
                y: placement.y,
                width: placement.width,
                height: placement.height,
                ratio: placement.ratio,
                vertical: placement.vertical,
            };
            Some((divider != updated).then_some((index, updated)))
        })
        .collect::<Option<Vec<_>>>();
    let (Some(pane_updates), Some(divider_updates)) = (pane_updates, divider_updates) else {
        return false;
    };

    for (index, pane) in pane_updates.into_iter().flatten() {
        panes.set_row_data(index, pane);
    }
    for (index, divider) in divider_updates.into_iter().flatten() {
        dividers.set_row_data(index, divider);
    }
    true
}

pub(super) fn terminal_view_from_snapshot(
    tab_id: Uuid,
    snapshot: ActiveTabSnapshot,
    settings: TerminalRenderSettings,
    current: Option<&TerminalViewState>,
    ui: &AppWindow,
) -> TerminalViewState {
    let media = snapshot.media;
    let connected = snapshot.connected;
    let snapshot_connection_id = snapshot.connection_id;
    let selection_revision = snapshot.selection_revision;
    let notice = snapshot.notice;
    let snapshot = snapshot.terminal.unwrap_or_else(empty_terminal_snapshot);
    let renderer = TerminalRenderer::with_terminal_defaults(
        settings,
        snapshot.foreground_color,
        snapshot.background_color,
    );
    let current_lines = current.map(|current| &current.render_lines);
    let lines = render_snapshot_lines(&snapshot, &renderer, current_lines);
    let cursor_state = terminal_cursor_state(&snapshot, &renderer, lines.get(snapshot.cursor_row));
    TerminalViewState {
        terminal_id: tab_id.to_string().into(),
        media_status: media.status.into(),
        media_mode: media.mode.into(),
        transcript: media.transcript.into(),
        connected,
        connection_id: terminal_connection_id(snapshot_connection_id),
        selection_revision,
        notice: terminal_notice_view(notice),
        render_lines: ModelRc::new(VecModel::from(lines)),
        cursor_state: ModelRc::new(VecModel::from(vec![cursor_state])),
        content_columns: snapshot.max_columns.min(i32::MAX as usize) as i32,
        fixed_columns: snapshot.fixed_columns.unwrap_or_default() as i32,
        font_family: ui.get_terminal_font_family(),
        emoji_font_family: font_bridge::terminal_emoji_font_family().into(),
        shortcut_fonts: terminal_shortcut_fonts(ui),
        font_registry_generation: ui.get_font_registry_generation(),
        font_size: ui.get_terminal_font_size() as f32,
        line_height_percent: ui.get_terminal_line_height_percent(),
        foreground: to_slint_color(renderer.foreground()),
        background: to_slint_color(renderer.background()),
        selection_background: to_slint_color(renderer.selection_background()),
        compact_rendering: ui.get_terminal_compact_rendering(),
        row_render_cache: ui.get_terminal_row_render_cache(),
        pointer_shape: terminal_pointer_shape(snapshot.pointer_shape),
        mouse_button_reporting: snapshot.mouse_button_reporting_active,
        mouse_wheel_reporting: snapshot.mouse_wheel_reporting_active,
        bell_revision: snapshot.bell_revision.min(i32::MAX as u64) as i32,
        display_offset: snapshot.display_offset.min(i32::MAX as usize) as i32,
        viewport_detached: matches!(
            snapshot.viewport_mode,
            ax_ssh::terminal::TerminalViewportMode::Detached
        ),
        alternate_screen: matches!(
            snapshot.viewport_mode,
            ax_ssh::terminal::TerminalViewportMode::AlternateScreen
        ),
        right_click_copy_or_paste: ui.get_right_click_copy_or_paste(),
        copy_selection_on_select: ui.get_copy_selection_on_select(),
        option_as_meta: ui.get_option_as_meta(),
        copy_selection_shortcut: ui.get_copy_selection_shortcut(),
        paste_shortcut: ui.get_paste_shortcut(),
        select_all_shortcut: ui.get_select_all_shortcut(),
        mouse_local_selection_priority: ui.get_terminal_mouse_local_selection_priority(),
    }
}

pub(super) fn render_snapshot_lines(
    snapshot: &TerminalSnapshot,
    renderer: &TerminalRenderer,
    current: Option<&ModelRc<TerminalRenderLine>>,
) -> Vec<TerminalRenderLine> {
    let render_cache_key = renderer.cache_key();
    let render_cache_key_low = render_cache_key as u32 as i32;
    let render_cache_key_high = (render_cache_key >> 32) as u32 as i32;
    snapshot
        .lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            current
                .and_then(|current| current.row_data(index))
                .filter(|current| {
                    current.source_revision_low == line.revision as u32 as i32
                        && current.source_revision_high == (line.revision >> 32) as u32 as i32
                        && current.render_cache_key_low == render_cache_key_low
                        && current.render_cache_key_high == render_cache_key_high
                })
                .unwrap_or_else(|| terminal_render_line(renderer.render_line(line)))
        })
        .collect()
}

fn terminal_view_from_snapshot_incremental(
    tab_id: Uuid,
    snapshot: ActiveTabSnapshot,
    settings: TerminalRenderSettings,
    current: &TerminalViewState,
    ui: &AppWindow,
) -> TerminalViewState {
    let media = snapshot.media;
    let connected = snapshot.connected;
    let snapshot_connection_id = snapshot.connection_id;
    let selection_revision = snapshot.selection_revision;
    let notice = snapshot.notice;
    let snapshot = snapshot.terminal.unwrap_or_else(empty_terminal_snapshot);
    let renderer = TerminalRenderer::with_terminal_defaults(
        settings,
        snapshot.foreground_color,
        snapshot.background_color,
    );
    let render_cache_key = renderer.cache_key();
    let cache_key_matches = current.render_lines.row_data(0).is_some_and(|line| {
        line.render_cache_key_low == render_cache_key as u32 as i32
            && line.render_cache_key_high == (render_cache_key >> 32) as u32 as i32
    });
    let row_count_matches = current.render_lines.row_count() == snapshot.lines.len();
    let full_refresh = snapshot.full_refresh || !row_count_matches || !cache_key_matches;

    let mut terminal = current.clone();
    if full_refresh {
        let lines = render_snapshot_lines(&snapshot, &renderer, Some(&current.render_lines));
        if !update_terminal_render_lines(&terminal.render_lines, &lines) {
            terminal.render_lines = ModelRc::new(VecModel::from(lines));
        }
    } else if !update_terminal_render_lines_dirty(
        &terminal.render_lines,
        &snapshot.lines,
        &snapshot.dirty_rows,
        &renderer,
    ) {
        // A non-VecModel is not expected on the production path, but falling
        // back here keeps a custom model implementation correct.
        let lines = render_snapshot_lines(&snapshot, &renderer, None);
        terminal.render_lines = ModelRc::new(VecModel::from(lines));
    }

    let line = terminal.render_lines.row_data(snapshot.cursor_row);
    let cursor_state = terminal_cursor_state(&snapshot, &renderer, line.as_ref());
    if !replace_vec_model_rows(&terminal.cursor_state, vec![cursor_state.clone()]) {
        terminal.cursor_state = ModelRc::new(VecModel::from(vec![cursor_state]));
    }

    terminal.terminal_id = tab_id.to_string().into();
    terminal.media_mode = media.mode.into();
    terminal.media_status = media.status.into();
    terminal.transcript = media.transcript.into();
    terminal.connected = connected;
    terminal.connection_id = terminal_connection_id(snapshot_connection_id);
    terminal.selection_revision = selection_revision;
    terminal.notice = terminal_notice_view(notice);
    terminal.content_columns = snapshot.max_columns.min(i32::MAX as usize) as i32;
    terminal.fixed_columns = snapshot.fixed_columns.unwrap_or_default() as i32;
    terminal.font_family = ui.get_terminal_font_family();
    terminal.emoji_font_family = font_bridge::terminal_emoji_font_family().into();
    terminal.shortcut_fonts = terminal_shortcut_fonts(ui);
    terminal.font_registry_generation = ui.get_font_registry_generation();
    terminal.font_size = ui.get_terminal_font_size() as f32;
    terminal.line_height_percent = ui.get_terminal_line_height_percent();
    terminal.foreground = to_slint_color(renderer.foreground());
    terminal.background = to_slint_color(renderer.background());
    terminal.selection_background = to_slint_color(renderer.selection_background());
    terminal.compact_rendering = ui.get_terminal_compact_rendering();
    terminal.row_render_cache = ui.get_terminal_row_render_cache();
    terminal.pointer_shape = terminal_pointer_shape(snapshot.pointer_shape);
    terminal.mouse_button_reporting = snapshot.mouse_button_reporting_active;
    terminal.mouse_wheel_reporting = snapshot.mouse_wheel_reporting_active;
    terminal.bell_revision = snapshot.bell_revision.min(i32::MAX as u64) as i32;
    terminal.display_offset = snapshot.display_offset.min(i32::MAX as usize) as i32;
    terminal.viewport_detached = matches!(
        snapshot.viewport_mode,
        ax_ssh::terminal::TerminalViewportMode::Detached
    );
    terminal.alternate_screen = matches!(
        snapshot.viewport_mode,
        ax_ssh::terminal::TerminalViewportMode::AlternateScreen
    );
    terminal.right_click_copy_or_paste = ui.get_right_click_copy_or_paste();
    terminal.copy_selection_on_select = ui.get_copy_selection_on_select();
    terminal.option_as_meta = ui.get_option_as_meta();
    terminal.copy_selection_shortcut = ui.get_copy_selection_shortcut();
    terminal.paste_shortcut = ui.get_paste_shortcut();
    terminal.select_all_shortcut = ui.get_select_all_shortcut();
    terminal.mouse_local_selection_priority = ui.get_terminal_mouse_local_selection_priority();
    terminal
}

fn terminal_shortcut_fonts(ui: &AppWindow) -> super::super::TerminalShortcutFonts {
    let [
        control,
        control_bold,
        control_italic,
        control_bold_italic,
        command,
        command_bold,
        command_italic,
        command_bold_italic,
    ] = font_bridge::terminal_shortcut_font_families(
        ui.get_terminal_font_family().as_str(),
        ui.get_font_registry_generation(),
    );
    super::super::TerminalShortcutFonts {
        control: control.into(),
        control_bold: control_bold.into(),
        control_italic: control_italic.into(),
        control_bold_italic: control_bold_italic.into(),
        command: command.into(),
        command_bold: command_bold.into(),
        command_italic: command_italic.into(),
        command_bold_italic: command_bold_italic.into(),
    }
}

fn terminal_cursor_state(
    snapshot: &TerminalSnapshot,
    renderer: &TerminalRenderer,
    line: Option<&TerminalRenderLine>,
) -> TerminalCursorState {
    let visual_column = snapshot
        .lines
        .get(snapshot.cursor_row)
        .and_then(|line| {
            line.logical_to_visual
                .get(snapshot.cursor_column)
                .copied()
                .map(|column| {
                    let rtl = line.visual_rtl.get(column).copied().unwrap_or(false);
                    column.saturating_sub(if rtl {
                        snapshot.cursor_cells.saturating_sub(1)
                    } else {
                        0
                    })
                })
        })
        .unwrap_or(snapshot.cursor_column);
    let column = visual_column.min(i32::MAX as usize) as i32;
    let cells = snapshot.cursor_cells.clamp(1, 2) as i32;
    let block_line = line.filter(|_| {
        snapshot.cursor_visible
            && snapshot.cursor_shape == ax_ssh::terminal::TerminalCursorShape::Block
    });
    let covers_cursor = |start: i32, width: i32| {
        column >= start && column.saturating_add(cells) <= start.saturating_add(width)
    };
    let shaped_run = block_line
        .and_then(|line| {
            line.shaped_runs
                .iter()
                .find(|run| covers_cursor(run.column, run.cells))
        })
        .unwrap_or_default();
    let symbol_run = block_line
        .and_then(|line| {
            line.runs
                .iter()
                .find(|run| run.column == column && !run.symbol_path.is_empty())
        })
        .unwrap_or_default();
    let icon_run = block_line
        .and_then(|line| {
            line.runs
                .iter()
                .find(|run| run.column == column && run.icon_ink_left < run.icon_ink_right)
        })
        .unwrap_or_default();
    TerminalCursorState {
        row: snapshot.cursor_row.min(i32::MAX as usize) as i32,
        column,
        cells,
        visible: snapshot.cursor_visible,
        shape: terminal_cursor_shape(snapshot.cursor_shape),
        blinking: snapshot.cursor_blinking,
        color: to_slint_color(renderer.cursor_color(snapshot.cursor_color)),
        text: snapshot.cursor_text.as_str().into(),
        shaped_run,
        symbol_path: symbol_run.symbol_path,
        symbol_stroke: symbol_run.symbol_stroke,
        symbol_braille: symbol_run.symbol_braille,
        icon_run,
        font_role: terminal_font_role(super::super::terminal_render::text_font_role(
            &snapshot.cursor_text,
        )),
    }
}

fn terminal_cursor_shape(shape: ax_ssh::terminal::TerminalCursorShape) -> i32 {
    match shape {
        ax_ssh::terminal::TerminalCursorShape::Block => 0,
        ax_ssh::terminal::TerminalCursorShape::Underline => 1,
        ax_ssh::terminal::TerminalCursorShape::Beam => 2,
        ax_ssh::terminal::TerminalCursorShape::HollowBlock => 3,
    }
}

fn update_terminal_render_lines_dirty(
    current: &ModelRc<TerminalRenderLine>,
    lines: &[Arc<ax_ssh::terminal::TerminalStyledLine>],
    dirty_rows: &[usize],
    renderer: &TerminalRenderer,
) -> bool {
    let Some(current_lines) = current
        .as_any()
        .downcast_ref::<VecModel<TerminalRenderLine>>()
    else {
        return false;
    };
    for &index in dirty_rows {
        let Some(line) = lines.get(index) else {
            continue;
        };
        let mut updated = terminal_render_line(renderer.render_line(line));
        if let Some(current_line) = current.row_data(index) {
            reuse_terminal_render_line_models(&current_line, &mut updated);
        }
        current_lines.set_row_data(index, updated);
    }
    true
}

fn terminal_notice_kind(kind: state::TerminalNoticeKind) -> TerminalNoticeKind {
    match kind {
        state::TerminalNoticeKind::None => TerminalNoticeKind::None,
        state::TerminalNoticeKind::ClipboardRead => TerminalNoticeKind::ClipboardRead,
        state::TerminalNoticeKind::FileReceive => TerminalNoticeKind::FileReceive,
        state::TerminalNoticeKind::Reconnecting => TerminalNoticeKind::Reconnecting,
        state::TerminalNoticeKind::Ended => TerminalNoticeKind::Ended,
        state::TerminalNoticeKind::Failed => TerminalNoticeKind::Failed,
    }
}

fn terminal_notice_view(notice: TerminalNoticeSnapshot) -> TerminalNoticeViewState {
    TerminalNoticeViewState {
        visible: notice.visible,
        severity: notice.severity.into(),
        kind: terminal_notice_kind(notice.kind),
        message: notice.message.into(),
        primary_action: notice.primary_action.as_ref().into(),
        restart: notice.restart,
        secondary_action: notice.secondary_action.as_ref().into(),
    }
}

pub(super) fn apply_sftp_snapshot(ui: &AppWindow, snapshot: SftpBrowserSnapshot) {
    let transfer_active_count = snapshot
        .transfers
        .iter()
        .filter(|transfer| transfer.phase.active())
        .count() as i32;
    let transfer_failed_count = snapshot
        .transfers
        .iter()
        .filter(|transfer| {
            matches!(
                transfer.phase,
                SftpTransferPhase::Failed | SftpTransferPhase::Cancelled
            )
        })
        .count() as i32;
    let transfer_completed_count = snapshot
        .transfers
        .iter()
        .filter(|transfer| {
            matches!(
                transfer.phase,
                SftpTransferPhase::Completed | SftpTransferPhase::Skipped
            )
        })
        .count() as i32;
    ui.set_sftp_available(snapshot.available);
    ui.set_sftp_open(snapshot.open);
    ui.set_sftp_loading(snapshot.loading);
    ui.set_sftp_upload_ready(snapshot.upload_ready);
    ui.set_sftp_home(snapshot.home.into());
    ui.set_sftp_path(snapshot.path.into());
    let icon_revision = global_provider().revision();
    ui.set_sftp_entries(update_file_rows(
        ui.get_sftp_entries(),
        snapshot.entries,
        &snapshot.selected,
        icon_revision,
        sftp_entry_rows,
    ));
    ui.set_sftp_sort_column(snapshot.sort.column_name().into());
    ui.set_sftp_sort_descending(snapshot.sort.descending);
    ui.set_sftp_has_more(snapshot.has_more);
    ui.set_sftp_truncated(snapshot.truncated);
    ui.set_sftp_status(snapshot.status.into());
    if let Some(conflict) = snapshot.transfer_conflict {
        ui.set_sftp_transfer_conflict_upload(conflict.upload);
        ui.set_sftp_transfer_conflict_open(true);
        ui.set_sftp_transfer_conflict_id(conflict.transfer_id.to_string().into());
        ui.set_sftp_transfer_conflict_name(conflict.name.into());
        ui.set_sftp_transfer_conflict_size(
            conflict
                .target_size
                .map(|size| format_file_size(size, false))
                .unwrap_or_else(|| "-".to_owned())
                .into(),
        );
        ui.set_sftp_transfer_conflict_modified(
            conflict
                .target_modified
                .map(format_timestamp)
                .unwrap_or_else(|| "-".to_owned())
                .into(),
        );
    } else {
        ui.set_sftp_transfer_conflict_open(false);
        ui.set_sftp_transfer_conflict_id("".into());
        ui.set_sftp_transfer_conflict_name("".into());
        ui.set_sftp_transfer_conflict_size("".into());
        ui.set_sftp_transfer_conflict_modified("".into());
    }
    ui.set_sftp_can_go_back(snapshot.can_go_back);
    ui.set_sftp_can_go_forward(snapshot.can_go_forward);
    ui.set_sftp_can_go_up(snapshot.can_go_up);
    ui.set_sftp_selected_count(snapshot.selected_count as i32);
    ui.set_sftp_all_selected(snapshot.all_selected);
    ui.set_local_sftp_loading(snapshot.local.loading);
    ui.set_local_sftp_loaded(snapshot.local.loaded);
    ui.set_local_sftp_upload_selection_ready(snapshot.local.upload_selection_ready);
    ui.set_local_sftp_path(snapshot.local.path.into());
    ui.set_local_sftp_entries(update_file_rows(
        ui.get_local_sftp_entries(),
        snapshot.local.entries,
        &snapshot.local.selected,
        icon_revision,
        local_entry_rows,
    ));
    ui.set_local_sftp_sort_column(snapshot.local.sort.column_name().into());
    ui.set_local_sftp_sort_descending(snapshot.local.sort.descending);
    ui.set_local_sftp_has_more(snapshot.local.has_more);
    ui.set_local_sftp_truncated(snapshot.local.truncated);
    ui.set_local_sftp_status(snapshot.local.status.into());
    ui.set_local_sftp_can_go_back(snapshot.local.can_go_back);
    ui.set_local_sftp_can_go_forward(snapshot.local.can_go_forward);
    ui.set_local_sftp_can_go_up(snapshot.local.can_go_up);
    ui.set_local_sftp_selected_count(snapshot.local.selected_count as i32);
    ui.set_local_sftp_all_selected(snapshot.local.all_selected);
    let mut active = Vec::new();
    let mut failed = Vec::new();
    let mut completed = Vec::new();
    for transfer in snapshot.transfers {
        match transfer.phase {
            SftpTransferPhase::Queued
            | SftpTransferPhase::AwaitingConflict
            | SftpTransferPhase::Downloading
            | SftpTransferPhase::Uploading
            | SftpTransferPhase::Pausing
            | SftpTransferPhase::Paused
            | SftpTransferPhase::Resuming
            | SftpTransferPhase::Cancelling => active.push(transfer),
            SftpTransferPhase::Failed | SftpTransferPhase::Cancelled => failed.push(transfer),
            SftpTransferPhase::Completed | SftpTransferPhase::Skipped => completed.push(transfer),
        }
    }
    ui.set_sftp_active_transfers(update_sftp_rows(
        ui.get_sftp_active_transfers(),
        sftp_transfer_rows(active),
        |old, new| old.id == new.id,
    ));
    ui.set_sftp_failed_transfers(update_sftp_rows(
        ui.get_sftp_failed_transfers(),
        sftp_transfer_rows(failed),
        |old, new| old.id == new.id,
    ));
    ui.set_sftp_completed_transfers(update_sftp_rows(
        ui.get_sftp_completed_transfers(),
        sftp_transfer_rows(completed),
        |old, new| old.id == new.id,
    ));
    ui.set_sftp_transfer_active_count(transfer_active_count);
    ui.set_sftp_transfer_failed_count(transfer_failed_count);
    ui.set_sftp_transfer_completed_count(transfer_completed_count);
    ui.set_sftp_transfers_paused(snapshot.transfers_paused);
    ui.set_sftp_transfer_selected_active_count(snapshot.transfer_selected_active_count as i32);
    ui.set_sftp_transfer_selected_pausable_count(snapshot.transfer_selected_pausable_count as i32);
    ui.set_sftp_transfer_selected_resumable_count(
        snapshot.transfer_selected_resumable_count as i32,
    );
    ui.set_sftp_editor_path(snapshot.editor_path.unwrap_or_default().into());
    ui.set_sftp_editor_local_path(snapshot.editor_local_path.into());
    ui.set_sftp_editor_status(snapshot.editor_status.into());
    ui.set_sftp_editor_can_upload(snapshot.editor_can_upload);
    ui.set_sftp_rename_name(snapshot.rename_name.into());
    ui.set_sftp_editor_auto_upload(snapshot.editor_auto_upload);
}

pub(super) fn apply_security_prompt(ui: &AppWindow, prompt: ActiveSecurityPrompt) {
    match prompt {
        ActiveSecurityPrompt::None => {
            ui.set_host_key_dialog_open(false);
            ui.set_password_dialog_open(false);
            ui.set_password_dialog_tab_id("".into());
        }
        ActiveSecurityPrompt::HostKey(prompt) => {
            ui.set_host_key_endpoint(format!("{}:{}", prompt.host, prompt.port).into());
            ui.set_host_key_fingerprint(prompt.fingerprint.into());
            ui.set_host_key_changed(prompt.changed);
            ui.set_host_key_revoked(prompt.revoked);
            ui.set_password_dialog_open(false);
            ui.set_password_dialog_tab_id("".into());
            ui.set_host_key_dialog_open(true);
        }
        ActiveSecurityPrompt::Authentication {
            tab_id,
            profile,
            vault_unlock_only,
            credential_unavailable,
        } => {
            let Some(ssh) = profile.ssh() else {
                ui.set_host_key_dialog_open(false);
                ui.set_password_dialog_open(false);
                ui.set_password_dialog_tab_id("".into());
                return;
            };
            let (private_key, key_path) = match &ssh.auth {
                AuthMethod::Password => (false, String::new()),
                AuthMethod::PrivateKey { path } => (true, path.display().to_string()),
                AuthMethod::SshAgent => {
                    ui.set_host_key_dialog_open(false);
                    ui.set_password_dialog_open(false);
                    ui.set_password_dialog_tab_id("".into());
                    return;
                }
            };
            let vault_storage = vault_unlock_only
                && !private_key
                && ssh.credential_storage == Some(CredentialStorage::EncryptedVault);
            ui.set_host_key_dialog_open(false);
            ui.set_host_key_revoked(false);
            ui.set_password_endpoint(profile_endpoint(&profile).into());
            ui.set_password_private_key(private_key);
            ui.set_password_vault_storage(vault_storage);
            ui.set_password_vault_unlock_only(vault_unlock_only);
            ui.set_password_credential_unavailable(credential_unavailable);
            ui.set_password_key_path(key_path.into());
            ui.set_password_dialog_tab_id(tab_id.to_string().into());
            ui.set_password_dialog_open(true);
        }
    }
}

pub(super) fn terminal_image_span(span: ax_ssh::terminal::TerminalImageSpan) -> TerminalGridImage {
    use std::sync::Weak;

    use ax_ssh::terminal::InlineImage;

    type CachedImage = (Weak<InlineImage>, slint::Image);
    thread_local! {
        static CACHE: std::cell::RefCell<Vec<CachedImage>> = const {
            std::cell::RefCell::new(Vec::new())
        };
    }
    let tile = span.tile;
    let image = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|(source, _)| source.strong_count() > 0);
        let source = Arc::downgrade(&tile.image);
        if let Some((_, cached)) = cache.iter().find(|(key, _)| key.ptr_eq(&source)) {
            return cached.clone();
        }
        let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            &tile.image.rgba,
            tile.image.width,
            tile.image.height,
        );
        let image = slint::Image::from_rgba8(pixels);
        // The current and incremental Slint rows also retain their own handles.
        if cache.len() >= 64 {
            cache.remove(0);
        }
        cache.push((source, image.clone()));
        image
    });
    let width = tile.image.width / u32::from(tile.columns);
    let height = tile.image.height / u32::from(tile.rows);
    TerminalGridImage {
        image,
        column: span.column as i32,
        cells: span.cells as i32,
        source_x: (u32::from(tile.column) * width) as i32,
        source_y: (u32::from(tile.row) * height) as i32,
        source_width: (span.cells as u32 * width) as i32,
        source_height: height as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_color_override_accepts_canonical_hex_only() {
        assert_eq!(
            semantic_color_override(" #17A8CD "),
            Some(RgbColor::new(23, 168, 205))
        );
        for value in ["", "17A8CD", "#FFF", "#17A8CD00", "#17A8CZ"] {
            assert_eq!(semantic_color_override(value), None, "{value:?}");
        }
    }
}
