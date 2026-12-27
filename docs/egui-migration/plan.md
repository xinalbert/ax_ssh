[简体中文](plan.zh.md) · [Documentation](../README.md)

# egui Migration Plan

As of 2026-12-21, egui supports local PTYs, saved SSH sessions, and independent SFTP tabs. The sidebar can find, switch to, and close connections. The terminal has basic selection, text copy and paste, and IME input. SFTP supports two-pane navigation, remote pagination, bidirectional batches, name-conflict decisions, batch pause and resume, drag-and-drop between panes, and uploads from the system file manager. The tracker records an egui-only build and 37 passing application tests on macOS ARM64. Native window and real-server acceptance is pending. [Preview usage](../usage.md#connect-from-the-egui-preview) · [Implementation record](../project-implementation-tracker/changes/2026/12.md#2026-12-20-egui-侧栏连接导航)

## Implementation Order

The [terminal protocol plan](terminal-protocols.md) tracks Codex image compatibility and the remaining terminal protocol work.

The [egui menu parity plan](menu-parity.md) tracks the remaining Slint menu workflows and their acceptance criteria.

Start with E0 and E1 so that the preview reports accurate terminal capabilities and can create and connect to a server entirely in egui. Follow with E2 and E3. E4 file operations can proceed once the E1 connection and authorization workflows are stable. Terminal file links also need the E2 link interaction. E2 has started with Copy, Paste and Select visible text in the terminal context menu. Terminal images now use egui Painter. Native acceptance is pending. Record implementation and acceptance in the [project tracker](../project-implementation-tracker/current.md).

### E0 Preview Regression Checks and Capability Reporting

- Establish a regression baseline for local PTYs, SSH authentication and disconnect, SFTP panes and drag-and-drop, and sidebar navigation. Complete native window acceptance for those workflows.
- egui uses `TERM_PROGRAM=AxSSH` for local PTYs and SSH and ignores direct and tmux-wrapped Kitty Graphics. Slint retains its original identity. Both SFTP panes now use the system default application, with temporary copies for remote files.

**Acceptance** covers capability reporting and queries through a local PTY and loopback SSH, plus a regression check of Slint graphics. Check tab focus, IME, basic transfers, and file manager drops in a native window.

### E1 Sessions, Trust, and Settings

The egui sidebar supports copying, duplicating, and deleting saved servers and groups, creating and renaming groups, and saving basic SSH profile fields. **Save & connect** in the new SSH server dialog opens a terminal after the profile is saved. The File menu can export the sidebar selection to the clipboard, import AxSSH server and group exports, and preview and import OpenSSH profiles.

The Settings tab supports category navigation, cross-category search and background saves. General, Appearance, Terminal, SFTP, Workspace, and Shortcuts expose commonly used options.
Fluent covers Settings, saved session forms, and SSH prompts in all 12 bundled locales. The language setting takes effect after saving, and search accepts the selected language and English.

The SSH profile editor exposes the remote and local starting directories and per-server transfer limits for new SFTP tabs.

- The egui server editor saves new SSH passwords to the configured credential store and accepts separately verified host-key fingerprints. Check reuse after restart.
- Password and profile writes share a background operation with credential rollback. The connection prompt authorizes the observed fingerprint for that connection. Changed and revoked system trust records continue to block connections.
- Add live settings preview. Migrate remaining feature settings with E4, E5, and E6.

**Acceptance** covers creating, saving, and connecting to an SSH server from empty configuration, then using the accepted trust and credentials after restart. Test existing configuration with both frontends, revoked keys, cancellation and late replies, recovery from failed credential writes, and exports without credentials or trust records.

### E2 Terminal Input and Presentation

- Migrate TUI mouse and wheel routing, the terminal context menu, and shortcut actions. Connect Kitty/CSI-u press, repeat, release, and modifier events. Check selection, the text clipboard, focus, and IME.
- Settings exposes local selection priority, right-click copy or paste, and copy on select. Shift+right-click keeps the terminal menu available, and clipboard paste follows the clicked pane.
  A drag shorter than 200 ms keeps the selection available for manual copy and skips automatic copying. Empty and whitespace-only selections leave the clipboard unchanged. Double-clicking a word or triple-clicking a line still follows the copy-on-select setting.
- The preview underlines HTTP(S) and remote path links while Cmd (macOS) or Ctrl (Windows/Linux) is held. Clicking opens web links in the default browser and routes remote paths to SFTP as described in E4. Continue shell integration and bell feedback.
- The egui terminal embeds font fallbacks for mathematics, legacy graphics, Han ideographs, and monochrome Emoji. Verify cell alignment and clipping at native display scales. Continue migrating the existing geometric glyph renderer. [Font sources and licenses](../../assets/fonts/README.md)
- Draw Sixel and OSC 1337 images from shared terminal snapshots. Cover the primary screen, alternate screen, and scrollback. Migrate DEC line transforms, fixed-column horizontal scrolling, and bidirectional cursor and selection mapping in focused batches.

**Acceptance** covers tmux, vim, IME, CJK and combining characters, window resizing, and selection in local and SSH terminals. Check key and mouse routing, image placement, and clearing with byte fixtures or real clients. Use the existing scope in the [terminal graphics guide](../usage.md#terminal-graphics) and [P1 plan](../project-implementation-tracker/notes/p1/plan.md).

### E3 Workspace, Session Lifecycle, and Protocols

The Pane menu switches between SSH and SFTP tabs for the same saved profile. It opens the companion if there is room for a new tab.

The egui tab bar supports drag reordering and moving a live session into a detached window. Closing the window returns the session to the main workspace. Both moves retain the original tab ID and worker.

Terminal tabs support nested right and down splits in both windows. Pane IDs, proportions, and workers survive tab switches and detached-window round trips. Each added pane can close independently.

The preview uses the existing workspace format for autosave, file open, Save As, and recent workspaces. It restores windows, layout, visible terminal text, and SFTP paths. Restored connections use the normal authentication and shutdown flow. Native window placement and detached multi-tab groups still need parity.

- SSH, Telnet and Serial terminals retry dropped connections with bounded backoff. Closing the terminal stops retries. The profile editor creates and edits Telnet and Serial profiles and lists serial ports on a background worker. A first launch without an egui checkpoint can read the previous Slint workspace. Native serial-device and desktop acceptance is pending.

**Acceptance** covers terminal, transfer, and focus state through pane and window moves. Verify restoration from a valid Slint workspace and handling of damaged or stale entries. Use loopback sessions and native devices to verify disconnect, reconnect, cancellation, and close. An explicit disconnect suppresses automatic reconnect.

### E4 SFTP File Management and Transfer Recovery

- Migrate remote directory creation, rename and delete. Add local open and reveal, directory auto-refresh, sorting, hidden files, resizable splitters, and drag-out to Finder on macOS.
- Use the default app to edit remote files and explicitly upload saved changes. A version conflict preserves the local copy. SFTP can reconnect in the same tab and offer checkpoint recovery, including after workspace restart. Keep batch pause and resume in the regression suite.
- The SFTP settings expose the platform defaults, custom filename patterns, and a reset action. New batches use the saved filters in open tabs.
- Remote directory links now enter their destination in the companion SFTP browser for the active SSH pane. Remote file links select and reveal the entry, including when it is on a later page. To complete parity, open linked files automatically using the existing bounded download and system opener after the current connection confirms publication.

**Acceptance** covers directory changes and late replies, name and edit conflicts, cancellation and close, file integrity after recovery, and file manager interactions. Ordinary clicks retain existing terminal routing. Explicit link gestures can initiate lookup or download. [Terminal link guidelines](../../.agents/skills/ax-ssh-rust-egui/references/terminal-links.md)

### E5 SSH Tools

The egui remote command panel runs a confirmed command on a separate channel of the connected SSH pane. It shows stdout, stderr, and exit status, and allows cancellation. [Preview usage](../usage.md#connect-from-the-egui-preview)

- Port Forwarding and Forwarding Manager are wired into egui. Enabled rules start when a new terminal connects, including workspace restoration. Native acceptance is tracked in the [menu parity plan](menu-parity.md).
- The server editor saves SSH Agent and X11 forwarding choices. Settings → X11 configures the local X server. A loopback server verifies that denied forwarding is reported and the shell stays interactive. Verify successful Agent relay and X11 application display with native systems.

**Acceptance** covers independent channels, command output and cancellation, forwarding rule scope, and cleanup on close and reconnect in loopback tests. Verify enabled and rejected paths on the target platforms under the existing security contract. [SSH tools guide](../usage.md#ssh-tools)

### E6 Desktop Integration and Terminal Extensions

The egui sidebar uses the shared icon catalog and saved icon preferences. It shows server details and tab status on hover and supports Shift+F10 on focused menu targets.

The macOS system menu and the in-window menu share actions and shortcut bindings for sessions, editing, the sidebar, and tabs. Terminal copy and paste follow their own bindings, and text fields use platform editing shortcuts.

The egui interface uses a bundled proportional font with localized fallbacks. Linux and Windows share the in-window menu and its control spacing. The tab bar fits more of each title within the configured width and shows long titles on hover. The local shell card wraps its description. Icons align to physical pixel edges at the window's current display scale.

On Linux and Windows, the main window places the menu and window buttons in one title bar. Drag its empty space to move the window, double-click to maximize or restore, and drag the edges or corners to resize. Detached sessions put their title, split controls, return button, and window buttons in one row. Closing the detached window returns the live session to the main workspace. On every platform, the tab bar places the connection status dot after the title, with separate space for the icon and tab number.

- Finish migrating application shortcuts, About, and diagnostics. Use the 12 bundled Fluent catalogs for new controls and presentation notices as workflows are migrated. Menus, tabs, the sidebar, terminal context menus, and SFTP browser and transfer controls already use them. Complete system icons, connection latency, keyboard navigation, and accessible labels in the sidebar and tabs.
- Migrate desktop notification effects, clipboard authorization and confirmation, and file receipt for existing OSC extensions. Complete clipboard image attachments and the SSH microphone bridge. Reuse platform permissions, rate limits, attachment size bounds, and resource cleanup.

**Acceptance** covers native menus and shortcuts, language switching, permission approval and denial, cancellation, and cleanup on close. Verify late effects after a tab switch or connection change. [Extended OSC](../usage.md#extended-osc)

### E7 Platform Acceptance and Release Evaluation

- The existing CI target matrix runs egui-only builds, checks, strict Clippy, dependency inspection and applicable native tests. Record the matrix results before release. Continue checking shared changes and Slint compatibility in the default workspace.
- Use the actual release paths to verify platform packages, configuration and workspace compatibility, startup and shutdown, real SSH/SFTP, and migrated everyday workflows. Record remaining differences and the release decisions.
- Once the release workflows and targets pass acceptance and the architecture and release decision is recorded, switch `ax_ssh` from `slint-ui` to egui. Keep the executable name and update CI and packaging together. [Branch and release rules](../../AGENTS.md#frontend-development-on-the-egui-branch)
- After verifying the packaged egui entry, remove `slint-ui`, the legacy `src/app.rs` and `src/app/` bridge, `.slint` files, Slint code generation, and Slint-only rendering code, dependencies, and patches. Preserve shared settings, translations, and assets used by egui. Verify that the normal, build, and dev dependency graphs exclude `slint`, `slint-build`, and `i-slint-*`.

**Acceptance** requires build and package verification for supported release targets. Record native interactions individually and obtain user confirmation for GUI visuals.

## Shared Boundaries and Verification

- The egui workspace owns layout, input, focus, and frontend task adapters. Reusable flows expose frontend-independent commands and owned snapshots from the application layer. Configuration, terminal emulation, media, and transport remain in their owning crates. The UI thread handles presentation and explicit actions. Background tasks own I/O, credential access, terminal parsing, and cancellable worker lifetimes. [Architecture](../architecture.md#experimental-egui-workspace)
- Run focused regressions and the applicable [repository gates](../../AGENTS.md#verification) for each batch. Enable only `egui-preview` when checking that runtime, build, and test dependencies exclude Slint. Verify the default workspace for shared changes. Record automation, native platform acceptance, and user visual acceptance independently.
