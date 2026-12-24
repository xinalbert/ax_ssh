# AxSSH egui Guidelines

## Build And Ownership

- Use the eframe and egui APIs resolved by `Cargo.lock`. Develop and exercise
  the `ax_ssh_egui` executable with only `egui-preview` enabled.

  ```bash
  cargo run --locked --no-default-features --features egui-preview --bin ax_ssh_egui
  ```

- `crates/axssh-app/src/egui_preview.rs` composes the workspace. Keep views,
  gestures, and egui-specific adapters in its child modules. Keep persistent
  profiles, the terminal model, and the transport worker in their current
  owner crates. Reuse existing profile, terminal, and credential contracts
  when migrating a workflow.
- Keep Slint generated components, models, and build inputs confined to
  `slint-ui`. Translate any legacy UI event at the adapter boundary before
  passing it to shared application code. Keep Cargo feature and dependency
  validation separate from the default release target.

## Event Loop And Presentation

- Keep `eframe::App` responsive. `Session` owns a bounded command channel and
  the receiver for the latest owned frame. Parse terminal output and run
  filesystem, credential, and network work on the appropriate background
  task. Use `Context::request_repaint` to wake the UI when a visible snapshot
  is available. Keep the existing focused and hidden refresh policies.
- Use stable application IDs for tabs, panes, dialogs, and repeated rows.
  Keep widget state local to its view. Submit intents after explicit user
  actions and scope asynchronous results to the originating tab or attempt.
  Cancel and retire the worker when its view closes, including pending trust
  and credential prompts.
- Keep terminal resizing, selection, cursor, and IME geometry on the same
  character grid. Reuse the domain snapshots and input encoders. When
  snapshots are coalesced, compare the saved row identities or revisions with
  the current rows before reusing cached drawing data.
- Install the production font definitions in offscreen fixtures that draw a
  terminal pane. Test visible glyphs at their actual cell widths. In epaint
  0.36.2, `has_glyph` can reject a glyph whose face also supplies the
  replacement glyph. The font regression checks the requested glyph advances
  and the mesh of a joined Emoji sequence.
- Prefer keyboard-accessible controls and readable labels. Verify the native
  focus and shortcut path before opening or dismissing a modal. Keep secret
  edit buffers transient and clear widget undo state for secret fields.

## Migration Checks

- Compare behavior, settings defaults, and rendering with the existing AxSSH
  workflow when migrating it. Record which interactions passed on a native
  target and which still need user acceptance in the implementation tracker.
- Run the egui-only dependency tree and lint commands in `AGENTS.md`. Check
  both frontends when changing shared behavior. Use equivalent release and
  feature configurations when comparing package sizes or performance.
