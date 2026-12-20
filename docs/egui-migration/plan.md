[简体中文](plan.zh.md) · [Documentation](../README.md)

# egui Migration Plan

As of 2026-12-21, egui supports local PTYs, saved SSH sessions, and independent SFTP tabs. The sidebar can find, switch to, and close connections. The terminal has basic selection, text copy and paste, and IME input. SFTP supports two-pane navigation, remote pagination, bidirectional batches, name-conflict decisions, batch pause and resume, drag-and-drop between panes, and uploads from the system file manager. The tracker records an egui-only build and 31 passing application tests on macOS ARM64. Native window and real-server acceptance is pending. [Preview usage](../usage.md#connect-from-the-egui-preview) · [Implementation record](../project-implementation-tracker/changes/2026/12.md#2026-12-20-egui-侧栏连接导航)

## Implementation Order

Start with E0 and E1 so that the preview reports accurate terminal capabilities and can create and connect to a server entirely in egui. Follow with E2 and E3. E4 file operations can proceed once the E1 connection and authorization workflows are stable. Terminal file links also need the E2 link interaction. All stages are pending. Record implementation and acceptance in the [project tracker](../project-implementation-tracker/current.md).

### E0 Preview Regression Checks and Capability Reporting

- Establish a regression baseline for local PTYs, SSH authentication and disconnect, SFTP panes and drag-and-drop, and sidebar navigation. Complete native window acceptance for those workflows.
- Tie terminal capability reporting to rendering. The shared transport sets `TERM_PROGRAM=AxSSH-KittyGraphics` for local shells and requests the same variable for SSH. Check the egui identifier and graphics query responses first. Advertise the corresponding capability for egui after E2 rendering passes verification. [Transport program identifier](../../crates/axssh-transport/src/lib.rs) · [egui rendering](../../crates/axssh-app/src/egui_preview/terminal.rs)

**Acceptance** covers capability reporting and queries through a local PTY and loopback SSH, plus a regression check of Slint graphics. Check tab focus, IME, basic transfers, and file manager drops in a native window.

### E1 Sessions, Trust, and Settings

- Migrate the SSH editor and Save & Connect first. Follow with server and group management, AxSSH configuration import and export, OpenSSH configuration import preview, and saved password management.
- Reuse configuration transactions, credential reads and writes, and the existing host trust flow. First-time persistent trust binds the observed fingerprint. Changed keys require a dedicated confirmation flow. The normal connection path rejects a changed key, and revocation always rejects the connection.
- Add Settings, search, live preview, and save. Start with commonly used General, Appearance, Terminal, Workspace, and Shortcuts controls. Add feature-specific controls and labels with E4, E5, and E6.

**Acceptance** covers creating, saving, and connecting to an SSH server from empty configuration, then using the accepted trust and credentials after restart. Test existing configuration with both frontends, revoked keys, cancellation and late replies, recovery from failed credential writes, and exports without credentials or trust records.

### E2 Terminal Input and Presentation

- Migrate TUI mouse and wheel routing, the terminal context menu, and shortcut actions. Connect Kitty/CSI-u press, repeat, release, and modifier events. Check selection, the text clipboard, focus, and IME.
- Add Ctrl/Cmd-click activation, shell integration, dynamic titles, and bell feedback. Terminal file and directory links use the SFTP routing in E4.
- Draw Kitty, Sixel, and OSC 1337 images from shared terminal snapshots. Cover the primary screen, alternate screen, and scrollback. Migrate DEC line transforms, fixed-column horizontal scrolling, bidirectional cursor and selection mapping, and existing font and glyph fallback in focused batches.

**Acceptance** covers tmux, vim, IME, CJK and combining characters, window resizing, and selection in local and SSH terminals. Check key and mouse routing, image placement, and clearing with byte fixtures or real clients. Use the existing scope in the [terminal graphics guide](../usage.md#terminal-graphics) and [P1 plan](../project-implementation-tracker/notes/p1/plan.md).

### E3 Workspace, Session Lifecycle, and Protocols

- Migrate tab reorder, horizontal and vertical splits, detach and return, and SSH/SFTP companion switching. Stable tab and pane IDs preserve identity, active focus, and worker ownership.
- Use the existing workspace format for autosave, open, Save As, and recent workspaces. Restore windows, layouts, bounded terminal history, and SFTP paths. Restored connections use normal authentication and shutdown.
- Add bounded automatic reconnect and manual recovery. Then connect Telnet and Serial to the editor and terminal adapter, preserving protocol-specific parameters, serial device selection, and cancellation.

**Acceptance** covers terminal, transfer, and focus state through pane and window moves. Verify restoration from a valid Slint workspace and handling of damaged or stale entries. Use loopback sessions and native devices to verify disconnect, reconnect, cancellation, and close. An explicit disconnect suppresses automatic reconnect.

### E4 SFTP File Management and Transfer Recovery

- Migrate remote directory creation, rename, delete, and external editing with upload. Add local open and reveal, directory auto-refresh, sorting, hidden files, resizable splitters, and drag-out to Finder on macOS.
- Add per-file records and actions for active, failed, and successful transfers. Surface recovery after a dropped connection, reconnect, or restart. Keep current batch pause and resume in the regression suite.
- Route E2 remote directory links to the companion SFTP tab for the current SSH session. For file links, locate the entry and reuse bounded download and caching. Launch the system opener after the current connection confirms publication of the downloaded file.

**Acceptance** covers directory changes and late replies, name and edit conflicts, cancellation and close, file integrity after recovery, and file manager interactions. Ordinary clicks retain existing terminal routing. Explicit link gestures can initiate lookup or download. [Terminal link guidelines](../../.agents/skills/ax-ssh-rust-slint/references/terminal-links.md)

### E5 SSH Tools

- Add the remote command panel, port forwarding dialog, and Forwarding Manager. Reuse existing application and transport behavior for saving rules, controlling the current connection, and starting rules after reconnect.
- Add SSH Agent and X11 forwarding and their settings. Preserve saved opt-in policy, platform choices, and failure feedback.

**Acceptance** covers independent channels, command output and cancellation, forwarding rule scope, and cleanup on close and reconnect in loopback tests. Verify enabled and rejected paths on the target platforms under the existing security contract. [SSH tools guide](../usage.md#ssh-tools)

### E6 Desktop Integration and Terminal Extensions

- Migrate platform menus, application shortcuts, language selection and translations, About, and diagnostics. Complete system icons, connection latency, keyboard navigation, and accessible labels in the sidebar and tabs.
- Migrate desktop notification effects, clipboard authorization and confirmation, and file receipt for existing OSC extensions. Complete clipboard image attachments and the SSH microphone bridge. Reuse platform permissions, rate limits, attachment size bounds, and resource cleanup.

**Acceptance** covers native menus and shortcuts, language switching, permission approval and denial, cancellation, and cleanup on close. Verify late effects after a tab switch or connection change. [Extended OSC](../usage.md#extended-osc)

### E7 Platform Acceptance and Release Evaluation

- Run egui-only builds, checks, strict Clippy, and applicable native tests on the existing CI target matrix. Continue checking shared changes and Slint compatibility in the default workspace.
- Use the actual release paths to verify platform packages, configuration and workspace compatibility, startup and shutdown, real SSH/SFTP, and migrated everyday workflows. Record remaining differences and the release decisions.
- The default and release entry point is `ax_ssh` (`slint-ui`). A cutover requires a separate architecture and release decision with coordinated packaging and acceptance changes. [Branch and release rules](../../AGENTS.md#frontend-development-on-the-egui-branch)

**Acceptance** requires build and package verification for supported release targets. Record native interactions individually and obtain user confirmation for GUI visuals.

## Shared Boundaries and Verification

- The egui workspace owns layout, input, focus, and frontend task adapters. Reusable flows expose frontend-independent commands and owned snapshots from the application layer. Configuration, terminal emulation, media, and transport remain in their owning crates. The UI thread handles presentation and explicit actions. Background tasks own I/O, credential access, terminal parsing, and cancellable worker lifetimes. [Architecture](../architecture.md#experimental-egui-workspace)
- Run focused regressions and the applicable [repository gates](../../AGENTS.md#verification) for each batch. Enable only `egui-preview` when checking that runtime, build, and test dependencies exclude Slint. Verify the default workspace for shared changes. Record automation, native platform acceptance, and user visual acceptance independently.
