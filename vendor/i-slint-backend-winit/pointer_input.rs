// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use winit::raw_window_handle::RawWindowHandle;

/// Return whether the backend should dispatch an exit to Slint.
pub(crate) fn handle_pointer_leave(pressed: &Cell<bool>, handle: Option<RawWindowHandle>) -> bool {
    // Wayland's compositor takes pointer focus for an interactive move. The
    // client can receive a leave without a release, so cancel its capture.
    let cancel_capture =
        cfg!(target_arch = "wasm32") || matches!(handle, Some(RawWindowHandle::Wayland(_)));
    if pressed.get() && !cancel_capture {
        return false;
    }
    pressed.set(false);
    true
}
