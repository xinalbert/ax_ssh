//! AppKit integration for the egui main window's tab bar.

use std::cell::Cell;
use std::ffi::CStr;

use anyhow::{Context, Result};
use eframe::egui::{self, Event, PointerButton, Pos2, RawInput};
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::{NSApplication, NSEvent, NSView};
use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};

const CONTENT_CLASS: &CStr = c"AxSSHEguiTitleBarContentView";

thread_local! {
    static OUTSIDE_RELEASE: Cell<Option<Pos2>> = const { Cell::new(None) };
}

pub(super) fn application_active() -> Option<bool> {
    MainThreadMarker::new().map(|marker| NSApplication::sharedApplication(marker).isActive())
}

pub(super) fn configure_tab_bar(creation: &eframe::CreationContext<'_>) -> Result<()> {
    let _main_thread =
        MainThreadMarker::new().context("configuring the tab bar off the main thread")?;
    let handle = creation
        .window_handle()
        .context("getting the egui window handle")?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        anyhow::bail!("egui did not create an AppKit window");
    };
    // SAFETY: The borrowed main-thread window handle owns this live NSView.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    view.window()
        .context("the egui content view has no AppKit window")?
        .setMovableByWindowBackground(false);

    let original = view.class();
    let subclass = if let Some(subclass) = AnyClass::get(CONTENT_CLASS) {
        if original == subclass {
            return Ok(());
        }
        anyhow::ensure!(
            subclass.superclass() == Some(original),
            "unexpected egui content view class"
        );
        subclass
    } else {
        let mut builder = ClassBuilder::new(CONTENT_CLASS, original)
            .context("subclassing the egui content view")?;
        // SAFETY: The functions match the Objective-C signatures of the BOOL
        // getter and the void responder method that takes an NSEvent.
        unsafe {
            builder.add_method(
                sel!(mouseDownCanMoveWindow),
                mouse_down_can_move_window as extern "C-unwind" fn(_, _) -> _,
            );
            builder.add_method(sel!(mouseUp:), mouse_up as extern "C-unwind" fn(_, _, _));
        };
        builder.register()
    };
    // SAFETY: This is a direct subclass without additional ivars. It preserves
    // Winit's instance layout and input handlers and affects only this view.
    unsafe { AnyObject::set_class(view, subclass) };
    Ok(())
}

pub(super) fn restore_tab_release(ctx: &egui::Context, input: &mut RawInput, dragging: bool) {
    if let Some(position) = OUTSIDE_RELEASE.take().filter(|_| dragging && input.focused) {
        let position = egui::pos2(
            position.x / ctx.zoom_factor(),
            position.y / ctx.zoom_factor(),
        );
        let modifiers = ctx.input_for(input.viewport_id, |state| state.modifiers);
        restore_release(input, position, modifiers);
    }
}

fn restore_release(input: &mut RawInput, position: Pos2, modifiers: egui::Modifiers) {
    // egui-winit drops releases after CursorLeft or uses the last cursor
    // position it received. Use the actual release point in either case.
    if let Some(Event::PointerButton { pos, .. }) = input.events.iter_mut().rev().find(|event| {
        matches!(
            event,
            Event::PointerButton {
                button: PointerButton::Primary,
                pressed: false,
                ..
            }
        )
    }) {
        *pos = position;
    } else {
        input.events.push(Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed: false,
            modifiers,
        });
    }
}

extern "C-unwind" fn mouse_up(view: &NSView, _cmd: Sel, event: &NSEvent) {
    let point = view.convertPoint_fromView(event.locationInWindow(), None);
    let bounds = view.bounds();
    let x = point.x - bounds.origin.x;
    let y = point.y - bounds.origin.y;
    if x < 0.0 || y < 0.0 || x > bounds.size.width || y > bounds.size.height {
        let y = if view.isFlipped() {
            y
        } else {
            bounds.size.height - y
        };
        OUTSIDE_RELEASE.set(Some(egui::pos2(x as f32, y as f32)));
    }
    if let Some(superclass) = AnyClass::get(CONTENT_CLASS).and_then(AnyClass::superclass) {
        // SAFETY: The registered subclass is installed on this NSView. Its
        // Winit superclass implements mouseUp: with the same NSEvent and ABI.
        unsafe { msg_send![super(view, superclass), mouseUp: event] }
    }
}

extern "C-unwind" fn mouse_down_can_move_window(_view: &NSView, _cmd: Sel) -> Bool {
    // egui owns the pointer from mouse-down through release. Only its blank
    // tab-bar regions send StartDrag; AppKit's window buttons are separate views.
    Bool::NO
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_release_after_cursor_left_supplies_the_actual_position_once() {
        let outside = egui::pos2(180.0, -40.0);
        let release = |pos| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [
            vec![Event::PointerGone],
            vec![Event::PointerGone, release(egui::pos2(180.0, 12.0))],
        ] {
            let mut input = RawInput {
                events,
                ..Default::default()
            };
            restore_release(&mut input, outside, egui::Modifiers::NONE);
            assert_eq!(input.events, [Event::PointerGone, release(outside)]);
        }
    }
}
