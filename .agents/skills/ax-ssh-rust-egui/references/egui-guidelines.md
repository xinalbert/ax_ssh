# AxSSH egui Guidelines

## Build And Ownership

- Use the eframe and egui APIs resolved by `Cargo.lock`. Run the desktop with
  `cargo run --locked`.
- `crates/axssh-app/src/app.rs` composes the workspace. Keep views, gestures
  and egui adapters in its child modules. Persistent profiles, the terminal
  model, and transport workers stay in their owner crates.

For upgrades, check the resolved eframe, egui and epaint versions together.
Keep the workspace MSRV separate from the local stable compiler. Inspect the
egui tree for duplicate font libraries before adapting Emoji shaping.

## Event Loop And Presentation

- Keep `eframe::App` responsive. `Session` owns a bounded command channel and
  the receiver for the latest owned frame. Parse terminal output and run
  filesystem, credential, and network work on the appropriate background
  task. Use `Context::request_repaint` to wake the UI when a visible snapshot
  is available. Use application activation for foreground refresh and view
  visibility for hidden output coalescing.
- Use stable application IDs for tabs, panes, dialogs, and repeated rows.
  Keep widget state local to its view. Submit intents after explicit user
  actions and scope asynchronous results to the originating tab or attempt.
  Cancel and retire the worker when its view closes, including pending trust
  and credential prompts.
- If navigation changes the active tab partway through a root pass, request
  another pass before drawing the active content so navigation and content
  agree in the submitted frame. Register detached viewports in every root
  pass, including discarded passes, so egui retains their window state.
- Draw recovery controls within the affected terminal pane or SFTP tab. Bind
  retry decisions to the displayed recovery state. Keep terminal input queues
  specific to a single live attempt so input from the old session cannot reach
  the replacement.
- Keep terminal resizing, selection, cursor, and IME geometry on the same
  character grid. Reuse the domain snapshots and input encoders. When
  snapshots are coalesced, compare the saved row identities or revisions with
  the current rows before reusing cached drawing data.
- Install the production font definitions in offscreen fixtures that draw a
  terminal pane. Test visible glyphs at their actual cell widths. Check family
  coverage with `FontsView::characters` separately from the painted mesh. A fallback glyph may have a valid cmap entry and still be
  clipped by the primary font's cell dimensions. Keep the snapshot's cell
  positions and fit overflowing ink in the view. Include supplementary-plane
  characters, joined Emoji, and fullwidth punctuation such as `／` (U+FF0F)
  in regressions.
- Prefer keyboard-accessible controls and readable labels. Verify the native
  focus and shortcut path before opening or dismissing a modal. Keep secret
  edit buffers transient and clear widget undo state for secret fields.
- When a custom `ComboBox::show_ui` option accepts a selection, call
  `ui.close()` from its activation handler. The forwarding server picker regression
  activates an option through AccessKit and checks that the menu closes.
- In egui 0.38.1, newly opened menus and modals can omit accessible children
  during the sizing pass. In AccessKit tests, advance one frame without input
  before finding those children. Keep the original focus and action assertions.
- When testing a move between tab tooltips, advance empty input frames with a
  deterministic clock before checking the new label. egui allows one tooltip
  per layer and sizes the new tooltip before painting its content. The X11
  tooltip regression checks both tabs through the normal hover path.
- When a form moves inputs between columns and stacked rows, derive the
  field scopes from the same parent ID in both layouts. The profile editor
  regression verifies that the focused field keeps its ID on resize.
- Allocate an explicit row height for right-aligned modal actions.
  `Ui::with_layout` with vertical centering can reuse the previous modal's
  available height and leave a short confirmation stretched. The controls
  regression verifies that the footer stays next to the body when the same
  modal ID previously held taller content.
- Align system icon image rectangles in physical pixels using the painter's
  current `pixels_per_point`. Fractional viewport scale can put a bitmap's
  edges between pixels even when its rectangle uses whole logical points.
  The sidebar icon regression checks the image mesh at 1×, 1.25×, 1.5×,
  and 2× without capturing screenshots.
- Reserve borderless window resize grips in the existing root layout. A new
  scope around the workspace changes panel and input IDs, including when
  toggling maximize if the scope is conditional. Keep resize grips out of the
  maximized and fullscreen layouts. The desktop title bar regressions check
  root widget identities and resize command routing. End the egui drag when
  passing it to the window manager, which may consume the pointer release.

## Terminal diagnostics

- Check Kitty Graphics through the normal session startup. The local PTY and
  SSH regressions check `TERM_PROGRAM` and the image in the published snapshot.
  When emitting a test placement with `C=1`, advance to the next row before
  returning to the shell prompt so the prompt does not overwrite the image cell.
- For broken borders, check the source columns in the snapshot and the
  pixel edges in `app/terminal/box_drawing.rs`. Reuse the shared
  `terminal_render/geometry.rs` definitions. Test fractional scales and mixed
  junctions with the [32-column fixture](../../../../crates/axssh-app/src/app/terminal/box_samples.txt).
- For an offset after Emoji, compare the terminal cursor column with the
  producer's width before changing painting. Exercise ZWJ and VS16 across
  byte splits in `axssh-terminal`. Keep the original selected text intact.
  Wait for pending glyph jobs before shutting down a test runtime.
- For performance work, compare equivalent workloads on the same build.
  Report offscreen mesh counts and timings separately from native CPU and
  memory. Confirm the running executable path before attributing a sample to
  an installed build. Leave visual acceptance to the user.

## Verification

- Record native interactions separately from user visual acceptance.
- Run the workspace checks and dependency inspection in `AGENTS.md`.
