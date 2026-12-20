
# The Slint winit Backend

This crate is the default backend of Slint on desktop, iOS, and the web with WebAssembly.
Built on winit, it opens and manages the app's windows, or a canvas element in the browser.
With the `accessibility` feature, it exposes the UI to screen readers and other assistive technologies through [AccessKit](https://accesskit.dev).
The `slint` crate enables it by default.
For direct access to the winit API, such as the underlying `winit::window::Window`,
enable the `unstable-winit-030` feature of the `slint` crate and use its [`slint::winit_030`](https://slint.dev/docs/rust/slint/winit_030/) module.

**NOTE**: This library is an **internal** crate of the [Slint project](https://slint.dev).
This crate should **not be used directly** by applications using Slint.
You should use the `slint` crate instead.

**WARNING**: This crate does not follow the semver convention for versioning and can
only be used with `version = "=x.y.z"` in Cargo.toml.

## AxSSH patches

The baseline is the crates.io `i-slint-backend-winit` 1.19.1 package from
upstream commit `5d235f5fbf237c74d18c1c6af4dd1821fe46acd0`. Its SHA-256 is
`2d170c0918bd38f3afd3dcced2056f8741b8652867ab2554d58a47ad870eab09`.

- `renderer/sw.rs` uses the local softbuffer surface's presentation layout,
  invalidation and full-frame fallback.
- `winitwindowadapter.rs` invalidates retained software surfaces when showing
  a window and when Windows restores focus.
- `drag_resize_window.rs` blocks Windows edge resize while maximized or full
  screen. `pointer_input.rs` cancels pointer capture on a native Wayland leave.
- `Cargo.toml` retains AxSSH's `webbrowser` minimum of 1.2.2.
