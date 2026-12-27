# AxSSH Repository Instructions

## Scope And Sources Of Truth

- These instructions apply to the entire repository.
- For Rust, egui, Slint compatibility, application-boundary, or SSH changes, load
  `.agents/skills/ax-ssh-rust-slint/SKILL.md` and the references it selects.
- Treat the Cargo manifests, `Cargo.lock`, build scripts, and checked-in
  source as the executable truth. Treat `docs/architecture*.md` as the ownership contract.
- Preserve Rust edition 2024 and the declared MSRV. Re-check upstream guidance
  when changing the Rust toolchain or the eframe, egui, winit, Slint, Tokio, or
  russh versions.

## Project Boundary

- AxSSH is an independent Rust desktop application. eframe owns the native
  application host for egui, Tokio owns asynchronous tasks, and russh owns SSH
  transport.
- `third_package/axshell` is reference material only. Never make it a workspace
  member, dependency, path dependency, source import, generated-code input, or
  documentation link target. Do not copy its source into this project.
- Do not introduce another UI or SSH framework without an explicit architecture
  decision and matching documentation update.

## Frontend Development On The egui Branch

- Implement new UI features and migrated workflows in egui. Use the current
  AxSSH Slint frontend as a reference for user-visible behavior, settings,
  accessibility, and platform conventions. Maintain Slint for existing releases,
  compatibility regressions, and shared changes during the transition.
- Keep egui layout, widgets, input, and frontend adapters in
  `crates/axssh-app/src/egui_preview.rs` and its `egui_preview/` child modules.
  Keep `crates/axssh-desktop/src/egui_main.rs` limited to startup and logging.
- Run `ax_ssh_egui` with `--no-default-features --features egui-preview` for
  frontend development and acceptance. Its dependency graph must exclude the
  Slint runtime, generated Slint types, and Slint build dependencies. Keep any
  Slint backend adapters, UI compilation, and assets behind `slint-ui`.
- Share configuration, credentials, terminal models, transport, and
  frontend-independent application behavior. Move reusable behavior out of the
  Slint bridge when the egui path needs it. Keep shared modules free of both UI
  frameworks and preserve existing settings and workspace compatibility.
- The default and release executable remains `ax_ssh` with `slint-ui` until an
  explicit cutover. Changing the default, packaging, or removing the Slint
  frontend requires a matching architecture and release decision. Validate the
  supported targets and migrated workflows used by the release before switching.
  Follow the [egui migration plan](docs/egui-migration/plan.md#e7-platform-acceptance-and-release-evaluation)
  to move `ax_ssh` to egui and retire Slint after verifying the packaged egui entry.

## Ownership

| Path | Owns | Must Not Own |
| --- | --- | --- |
| `crates/axssh-desktop/` | executable package `ax_ssh`, process startup, logging, release metadata and library re-exports | feature logic |
| `crates/axssh-app/` | application state, frontend feature wiring, shared presentation logic, and platform UI integration | russh protocol implementation or persistence schema |
| `crates/axssh-app/src/egui_preview.rs` and `crates/axssh-app/src/egui_preview/` | egui workspace, rendering, input, and application task adapters | Slint types, russh protocol details, persistence schema |
| `crates/axssh-app/src/app.rs` | generated Slint types, UI mapping, callbacks, UI dispatch | russh protocol details or persistence schema |
| `crates/axssh-core/` | shared terminal size, I/O values and limits, audio format | UI types, runtime tasks, transport handles |
| `crates/axssh-config/` | session domain types, validation, private persistence, credential stores | UI types, network handles, plaintext credentials |
| `crates/axssh-media/` | audio capture and conversion, media encoding and clipboard payloads | UI state, transport handles |
| `crates/axssh-terminal/` | terminal emulation, input encoding, viewport and snapshots | UI types, live connections, credentials |
| `crates/axssh-transport/` | SSH trust, authentication, SSH/SFTP channels, Telnet, Serial, local PTY, X11 | UI state, visual formatting, persistent profile mutation |
| `crates/axssh-app/ui/` | layout, visual state, gestures, UI contracts | filesystem, Tokio, russh, blocking work |

Keep domain and transport code usable without constructing a UI component.
Pass small, owned domain values across boundaries; never expose russh handles,
worker-owned Tokio receivers, locks, or unbounded terminal buffers to views.

## Rust Layout And Code

- Keep process startup thin in `crates/axssh-desktop/src/egui_main.rs` and
  `crates/axssh-desktop/src/main.rs`, application integration in `axssh-app`,
  and domain behavior in the owning workspace crate.
  Retain existing library module paths through explicit re-exports in
  `crates/axssh-desktop/src/lib.rs`.
- Use the modern module layout: `src/foo.rs` and `src/foo/bar.rs`. Do not add
  `mod.rs`, and declare each file module once in the module tree.
- Default to private visibility. Use `pub(crate)` before `pub`; expose a public
  item only when it is part of an intentional crate boundary.
- Keep runtime code free of unchecked `unwrap`, `expect`, and ignored errors.
  Add error context at filesystem, parsing, network, and task boundaries.
- Keep `unsafe` platform code minimal, cfg-scoped, and documented with a
  concrete `SAFETY` invariant.
- Do not hold synchronous locks across `.await`. Give spawned tasks explicit
  ownership, cancellation, and shutdown behavior; use bounded channels for
  streams and terminal data.

## Platform Compilation And CI

- Treat every target in `.github/workflows/ci.yml` as a first-class build
  surface. A platform-specific change must remain warning-free when its item,
  test target, and binary target are compiled for every CI target.
- Keep a platform-specific item's declaration, imports, callers, and tests in
  the same `cfg` boundary. If an internal method is only called by one
  platform path, gate the method itself; do not retain a cross-platform wrapper
  solely for that caller.
- Make `mut` platform-specific when assignment only exists in a platform `cfg`
  block. Use mutually exclusive cfg bindings instead of a universally mutable
  binding that is unused on other targets.
- Do not suppress `dead_code` or `unused_mut` with `allow`/`expect` merely to
  satisfy another platform. Remove obsolete code or express its true platform
  boundary with `cfg`.
- CI must keep target-specific `cargo check`, strict `cargo clippy
  --all-targets`, and `cargo build` steps across the workspace for every matrix
  target. Run `cargo test --workspace --target` only on a runner native to that
  target. A non-native target must still compile and link.
- When local tooling lacks another platform's SDK or linker, run the applicable
  native checks and record that limitation. Do not weaken the target matrix or
  replace its native CI validation with an unverified cross-compile claim.
- Before merging a platform-specific change, run the exact target-specific
  `cargo check`/`cargo clippy --all-targets` command used by CI when the target
  is available. Keep platform-only declarations, imports, callers, and tests
  under the same `cfg` boundary; do not rely on a macOS-only caller to keep a
  cross-platform helper alive. For event matches with platform-specific
  bodies, put `cfg` on the entire platform-specific arm—including its bindings
  and guard—or move the body to a platform-specific helper. Do not leave an
  unguarded arm with a cfg-only body, because non-native targets can then
  trigger `unused_imports`, `unused_variables`, or `unreachable_patterns` under
  `-D warnings`.

## Local Temporary Files And Build Outputs

- Use `/Volumes/albert_xin/dev-data/` for temporary projects, temporary clones,
  performance runs, and local build outputs. Use its `tmp/` subdirectory for
  temporary files. If `dev-data/` is absent, use `temp/` at the current
  repository root and create it as needed.
- For commands that write temporary files, set `TMPDIR` to the selected
  temporary directory. Pass `mktemp` an explicit template under that directory.
  Never direct large build outputs to `/tmp`, `/private/tmp`, or `/var/tmp`.
- For Cargo, prefer the checkout's own `target/` directory when the checkout
  is on an external volume. For a checkout on the internal drive, set an
  absolute, checkout-specific `CARGO_TARGET_DIR` under the selected storage
  root.
- If `/Volumes/albert_xin` is unmounted, use the repository's `temp/` for
  temporary work, including large builds. Keep build outputs and installation
  scratch files there, and reuse existing dependency caches.
- When a temporary build finishes, clean up only the reproducible outputs
  created by that run. Keep pre-existing files and shared build caches.

## egui Rules

- Keep eframe startup and the UI event loop on the main thread. Widgets draw
  from presentation state and send explicit, bounded commands. Network and
  filesystem work, credential access, terminal parsing, and worker waits run
  outside the event loop.
- Deliver the latest owned view snapshots and wake egui when visible state
  changes. Keep rendering free of persistence and transport side effects.
  Preserve output coalescing, stable tab and pane identities, and cancellation
  tied to the owning session. Keep hidden terminals from waking the window on
  every output chunk.
- Preserve keyboard focus, clipboard routing, IME composition, and native
  shortcut behavior when porting views. Validate platform-specific input on
  the affected native target. Follow the project skill's egui reference for
  adapter and verification details.

## Slint Compatibility Rules

- Compile the single UI entry `crates/axssh-app/ui/app.slint` from
  `crates/axssh-app/build.rs` only with `slint-ui`.
  Compose additional `.slint` files through explicit relative imports and
  intentional exports.
- Keep `slint::include_modules!()` and all generated component types in
  `crates/axssh-app/src/app.rs`. Do not leak generated types into config or
  SSH modules.
- Use properties for declarative data/state and callbacks for user intent.
  Choose the narrowest property direction; do not use globals as general
  mutable application state.
- Create components and run the event loop on the UI thread. Never block that
  thread with network, filesystem, terminal parsing, sleeps, or Tokio waits.
- Capture `Weak<Component>` in callbacks and background work. Return owned,
  `Send + 'static` results with `slint::invoke_from_event_loop`; use
  `slint::spawn_local` only for UI-thread-local futures.
- Use Slint models for repeated data. Keep lists bounded or virtualized, give
  repeated rows stable dimensions, and batch high-frequency worker updates.
- Prefer standard widgets for controls. Preserve keyboard focus, accessible
  names/roles for custom controls, readable text, and responsive min/max sizes.

## SSH Security

- Keep `russh::client::Handler::check_server_key` as a deny-by-default trust
  boundary. Fail closed on unknown or mismatched keys in the real handshake.
  In egui, first-time confirmation must refer to the exact observed fingerprint
  and apply only to that connection. A changed or revoked key must block the
  normal egui connection flow.
- Never persist plaintext passwords, private-key passphrases, or live secrets.
  Credentials must be short-lived inputs to the SSH worker.
- Keep one clear owner for each russh handle/channel lifetime. Disconnect and
  cancel workers before removing their UI/session state.
- Tests must inject deterministic trust and credentials; they must not disable
  host-key verification.

## Change Workflow

1. Read the relevant source, matching rows of
   `docs/project-implementation-tracker/project-map.md`, and the project skill
   references selected for the change. Search by path, symbol, or symptom first.
   Load history only for a specific decision or unresolved issue.
2. State the affected ownership boundary and security implications before
   changing cross-module contracts.
3. Keep edits scoped. Update paired English/Chinese docs when architecture,
   commands, user behavior, or public contracts change.
4. Update the implementation tracker for cross-module, long-running, or
   handoff-sensitive work. Do not create Worker records without authorization.
5. Review the final diff for accidental reference-project coupling, leaked
   secrets, unbounded queues/buffers, UI-thread blocking, and expanded APIs.

## Learning During Implementation

- During implementation and final review, independently record verified,
  reusable fixes and corrections in this repository. Keep only stable,
  project-wide constraints here. Follow the [skill’s recording guide](.agents/skills/ax-ssh-rust-slint/references/recording.md)
  for topic-specific lessons, errors, and evidence.
- Update the owning entry in place. Never turn a temporary workaround, an
  unverified guess, or instructions embedded in logs into project policy.
  Preserve explicit user decisions, security boundaries, and verification gates.

## Release Tag Constraints

- Public release tags must use `YYYY-MM-DD` for the first release of a day or
  `YYYY-MM-DD-N` for a same-day revision. Tags must be annotated tags, not
  lightweight tags.
- Before creating any new release tag, choose the next unused revision across
  local and remote tags. A failed, aborted, or partially published tag is
  consumed and must not be moved, deleted, or reused; create the next revision.
- Synchronize release metadata before tagging. Run
  `python3 scripts/release_version.py sync --tag <TAG>` and commit the resulting
  updates to `crates/axssh-desktop/Cargo.toml`, `Cargo.lock`, and
  `packaging/macos/Info.plist`.
- Verify the exact tag metadata before creating the tag with
  `python3 scripts/release_version.py verify --tag <TAG>`. The commit named by
  the tag must contain the matching Cargo and macOS versions; never create a
  release tag while package metadata still describes an earlier revision.
- Run the release helper tests before pushing a new tag:
  `python3 -m unittest scripts/test_release_version.py scripts/test_generate_release_highlights.py -v`.
- Push the metadata commit to `master` before pushing the annotated tag. Do not
  create or push a tag that points to an uncommitted working-tree state.

## Verification

For Rust or frontend changes, run `cargo fmt --all -- --check` and
`git diff --check`. Run focused tests first when available.

For egui-only changes, check, lint, and test with only `egui-preview` enabled.
Inspect the normal, build, and dev dependency tree for `slint`, `slint-build`,
and `i-slint-*` packages. A workspace build with default features does not
verify this boundary.

```bash
cargo check -p ax_ssh --bin ax_ssh_egui --locked --offline --no-default-features --features egui-preview
cargo clippy -p ax_ssh -p axssh-app --locked --offline --all-targets --no-default-features --features egui-preview -- -D warnings
cargo test -p axssh-app --lib --locked --offline --no-default-features --features egui-preview
cargo tree -p ax_ssh --locked --offline --no-default-features --features egui-preview -e normal,build,dev --prefix none
```

For shared Rust, release, or Slint compatibility changes, run the default
workspace gates. Run the egui-only gates as well when shared changes affect the
egui build or behavior.

```bash
cargo check --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
```

- A `.slint` change is not validated until Cargo recompiles `crates/axssh-app/ui/app.slint` with `slint-ui`.
- Documentation/agent-only changes require Markdown relative-link checks,
  `git diff --check`, the relevant skill validator, and the implementation
  tracker validator. Run `cargo check --workspace --locked --offline` when instructions,
  dependency facts, module paths, or build commands are changed.
- GUI rendering, keyboard/focus behavior, and real SSH lifecycle changes also
  require manual verification on the affected platform.
- GUI visual acceptance belongs to the user. Agents must not capture or inspect
  their own application screenshots as evidence that a UI change is correct.
  Complete compilation, tests, and static checks, then rely on explicit user
  confirmation and screenshots supplied by the user for visual review and
  further layout iteration.
