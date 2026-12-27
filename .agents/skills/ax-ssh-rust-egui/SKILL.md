---
name: ax-ssh-rust-egui
description: Implement and review AxSSH Rust and egui changes, including terminal rendering, input, SSH/SFTP workflows, Cargo upgrades and frontend isolation. Use for Slint compatibility when the existing release is affected.
---

# AxSSH Rust And egui

Develop new UI in `ax_ssh_egui` with only `egui-preview`. The default
`ax_ssh` release still uses `slint-ui` until the documented cutover.
Use the [repository instructions](../../../AGENTS.md) for verification and
the [migration plan](../../../docs/egui-migration/plan.md) for release decisions.

## Workflow

1. Read the root `AGENTS.md`, `Cargo.toml`, the relevant source files, and
   matching rows of `docs/project-implementation-tracker/project-map.md`.
   Search by affected path or symbol before opening large files.
2. Read [rust-layout.md](references/rust-layout.md) completely for Cargo, Rust,
   module, API, error, concurrency, or test changes.
3. Read [egui-guidelines.md](references/egui-guidelines.md) for frontend
   development, performance work, migration, or build isolation. Read
   [slint-guidelines.md](references/slint-guidelines.md) for compatibility work
   that touches `.slint`, Slint models or callbacks, or Slint build logic.
4. For shared UI/application/worker boundary changes, read the Rust reference
   and the guidance for each affected frontend. Read `docs/architecture*.md`
   before changing ownership or flow.
   For terminal targets, tmux click routing, or SFTP downloads triggered by
   terminal links, also read [terminal-links.md](references/terminal-links.md).
5. Define the layer that owns the new state, operation, and lifetime. Keep the
   smallest public contract that allows the adjacent layer to use it.
6. Implement a focused change and preserve the deny-by-default SSH trust
   boundary. Never import, depend on, link to, generate from, or copy source
   from `third_package/axshell`.
7. Review data crossing layers for ownership, size bounds, thread affinity,
   cancellation, secret lifetime, and error propagation.
8. Update paired documentation and full tracker records only when the change
   affects their declared scope.

## Reusable Lessons

When a failure, correction, or surprising behavior may recur, search headings
and matching lines under `references/lessons/` by symptom, symbol, or feature.
Read only matching sections and verify them against current source. Keep the
required workflow references above. Do not load the entire collection or
follow every link. If a lesson is missing or stale, apply the
[recording guide](references/recording.md) while the evidence is available.

## Architecture Decisions

- Keep process setup in `crates/axssh-desktop/src/egui_main.rs` or the existing
  `main.rs`. Keep the `ax_ssh` library entry in `crates/axssh-desktop/src/lib.rs`.
- Implement new frontend work in `crates/axssh-app/src/egui_preview.rs` and its
  children. Keep shared application behavior independent of the frontend.
- Keep the compatibility Slint bridge and generated types in
  `crates/axssh-app/src/app.rs` under `slint-ui`. The egui-only build must
  exclude Slint dependencies and generated types.
- Keep session and settings persistence in `crates/axssh-config/`.
- Keep russh types and protocol state in `crates/axssh-transport/`.
- Pass owned DTOs and commands between layers. Keep live handles, receivers,
  runtime-specific errors, and secrets inside their owning layer.
- Prefer extending these boundaries over adding a new abstraction. Add one only
  when it removes real duplication or establishes a required ownership point.

## Security Gates

- Fail closed in the SSH handshake. For first contact in egui, bind confirmation
  to the exact probed fingerprint and the current connection attempt. Reject
  changed or revoked keys. Keep deterministic trust checks in tests.
- Keep credentials ephemeral and redact them from logs, errors, fixtures, and
  persisted configuration.
- Bound terminal output, queues, retries, timeouts, and reconnect behavior.
- Make disconnect and task cancellation observable and testable.

## Verification

Run focused checks first, then the required checks in `AGENTS.md`. For egui or
shared changes, validate the egui-only build and its dependency tree separately
from the default Slint configuration. Respect explicit requests to skip Slint
verification and report the remaining coverage gap. A default workspace check
includes Slint even when Cargo runs offline.

For agent/document-only changes, validate relative Markdown links, run the
skill and tracker validators, and run `git diff --check`. Also run Cargo check
when the documented build entry, module path, dependency, or command changed.
Record any GUI, platform, network, or cold-cache verification that could not be
performed; do not replace it with an assumption.
