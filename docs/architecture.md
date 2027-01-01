[简体中文](architecture.zh.md) · [Documentation index](README.md)

# AxSSH Architecture

## Boundary

AxSSH is an independent Rust binary. The reference checkout at
`third_package/axshell` is deliberately outside the build graph. It may inform
product behavior and review questions, but no source file, type, or dependency
is imported from it.

Terminal input and output use one redacted application-boundary contract across
Local PTY, SSH, Telnet, and Serial. Each transport emits a bounded
`TerminalOutputChunk` containing bytes and the transport receive timestamp. The
application monitor records only source, byte count, result, and worker-to-
monitor age before sending the chunk through the shared parser, protocol-
response, and presentation pipeline. Application input receives a sequence
number and one of `key`, `paste`, `pointer`, `focus`, `protocol`, or `command`;
diagnostics never contain terminal content.

The application state owns bounded SFTP directory request IDs and forwards the
same ID through the SSH worker and browser. A tab accepts only pages and
failures associated with its current request, while the initial browser page is
explicitly unassociated with a navigation request. Late responses from an older
navigation therefore cannot overwrite the current directory view.

The `ax_ssh` package lives in `crates/axssh-desktop/` and provides the desktop
executable and logging. The virtual workspace sets it as the default member.
These are the production dependencies among the seven workspace members.

```text
ax_ssh           -> axssh-app, axssh-core, axssh-config, axssh-media, axssh-terminal, axssh-transport
axssh-app        -> axssh-core, axssh-config, axssh-media, axssh-terminal, axssh-transport
axssh-config     -> axssh-core
axssh-media      -> axssh-core
axssh-terminal   -> axssh-core
axssh-transport  -> axssh-core, axssh-config, axssh-media, axssh-terminal
```

`axssh-app` owns the egui frontend in `src/app.rs` and `src/app/`. The desktop
entry starts eframe on the main thread and passes build and logging metadata to
the app. Shared code exchanges owned commands and snapshots; Tokio owns I/O
and cancellation, and russh owns the live SSH connection.

## egui workspace

`cargo run --locked` builds the same `ax_ssh` entry used for packaging.

Unix development builds can start the opt-in [screenshot endpoint](development.md#development-screenshot-endpoint).
The egui adapter owns a private Unix socket and accepts one capture at a time.
The workspace resolves the requested viewport and submits a one-shot
eframe readback. A background task encodes the frame as PNG and returns it
to the requesting client. The endpoint writes no image files and is excluded
from release builds.

The egui editor saves passwords through the protected credential store and rolls back on failure. The server editor accepts a separately verified host-key pin. The connection prompt pins the observed key for the current attempt and can request that the transport save the verified key. Telnet and serial connections use their existing workers. On an unexpected terminal disconnect, the session reloads the saved connection before retrying and creates a fresh input queue for each attempt.

The sidebar uses saved profile UUIDs to group SSH and SFTP tabs. The workspace handles switching and closing by tab ID. The sidebar keeps group and server disclosure state across layout changes and temporarily expands search results.

egui child modules own the sidebar menus, profile editor tabs and confirmation dialogs. Each editor tab owns its draft and receives save and serial discovery results by tab ID. Switching tabs keeps the draft in memory. The private-key selector uses the existing transport discovery on the blocking pool and receives only usable paths from the local account’s `~/.ssh` directory. A background task reloads the session store, validates and writes through `ConfigStore`, then returns sidebar data after success. `session_transfer.rs` owns the clipboard format, validation, sanitization, and import naming . The egui File menu requests paste through eframe. Its root input adapter consumes the resulting clipboard event and passes bounded text to the saved-session worker. Credential removal and the profile write run in one background operation that restores the credential if the save fails.

If credential cleanup fails while deleting a server, egui retains the profile and offers a retry. An explicit profile-only action revalidates and deletes the profile without accessing the credential store.

The workspace uses the release-to-icon mapping in `crates/axssh-app/src/system_icons.rs`. After a successful SSH or SFTP connection, egui requests a bounded release probe for automatic profiles without valid cached detection. The saved-session worker checks the current destination before writing the result and refreshes the sidebar and tab icons. The Local Shell icon uses local startup discovery.

The egui workspace menu defines typed commands in `app/menu.rs`. macOS adds AppKit menus on the main thread and delivers commands through a bounded queue. The in-window menu uses the same commands and enablement rules. Workspace commands reuse the existing tab and profile actions, and Edit acts on the focused terminal or text field.

`app/session/clipboard.rs` reads the clipboard and encodes images on the blocking pool for a user-initiated terminal paste. The originating session holds one paste at a time and owns local temporary PNGs. It reuses the current SSH worker's bounded SFTP attachment upload for remote images. The session encodes the resulting path for its live terminal's paste mode and releases the temporary files on shutdown.

The desktop entry passes build metadata and the existing log directory to egui. eframe receives the bundled AxSSH PNG as the native viewport icon, and the About page uses the same decoded image. The AppKit and in-window About commands open that Settings page. A background task opens support destinations, and the clipboard payload is built only from version, revision, platform, build type and interface.

On macOS, the local egui launcher passes its optimized binary to the standard macOS packager to produce `target/AxSSH.app` and starts it through Launch Services. eframe presents the main window, and the initial local terminal takes widget focus when the window receives native keyboard focus.

The tab bar routes window dragging through its blank regions and applies tab reordering on release. On macOS, `app/macos_window.rs` disables AppKit's automatic dragging on the main content view and recovers the release position when a tab drag ends outside it. The native window buttons keep their own AppKit views. The overlapping-window button and the tear-off gesture move the live tab to an eframe deferred viewport. Its ID, terminal panes, and SFTP state travel with the view. Worker updates wake the owning viewport. The return button and native close restore the tab to the main workspace. The destination viewport receives native focus and restores the last focused terminal pane once the window is active. Detached windows handle their own input and file drops. On macOS, the detached viewport draws its session title, system icon, split controls, and return button over the transparent native title bar, using the terminal or SFTP theme background. Shell title updates reach both the visible title and the native window title through the detached viewport.

The egui pane tree owns layout, focus and divider proportions for a terminal tab. A split launches another terminal session using the local shell or the saved SSH or Telnet profile. Closing an added pane collapses its branch and cancels its worker. A local or SSH shell exit publishes an end reason distinct from a connection failure and wakes the root workspace, even for a hidden tab. The workspace removes the ended pane and closes the tab or detached viewport when its last pane exits.

`app/workspace.rs` maps window geometry, tab IDs, pane trees and SFTP directories to the shared versioned `WorkspaceSnapshot`. A single background writer coalesces layout changes and writes a final private checkpoint on quit. A layout outside the snapshot schema limits is skipped, keeping the last valid checkpoint. Terminal workers publish bounded plain text and finish publishing after their frame receivers close. Explicit file operations run on the blocking pool, validate before replacing the current workspace, and wait for the old workers to finish. Each terminal pane and SFTP worker holds a lifetime receiver through connection, recovery, and cleanup. The workspace uses those receivers to wait for teardown without imposing a session quota. Automatic checkpoints live under `egui/` in the private configuration directory. Named workspace files use the same format as Slint. On first launch without an egui checkpoint, the application reads the existing Slint snapshot. Startup and explicit opens launch fresh sessions through the standard trust and authentication flow. SFTP tab IDs survive reconnection and workspace restore. The transport matches recovery records against the actual authenticated server identity. The background writer saves sidebar mode and disclosure changes in the private `egui/sidebar-state.json` file through `axssh-config`. Startup restores the mode and matching group names and profile UUIDs before creating the window. On upgrade without the JSON file, startup reads the mode from `egui/sidebar-state`. Search disclosure remains temporary. The writer saves sidebar state even when the tab layout exceeds checkpoint limits and retries on quit if needed. The macOS Quit menu asks eframe to close the root viewport so the application can finish checkpointing.

The focused egui terminal pane anchors the system input method's candidate window to the cursor cell. The terminal view uses the same grid and clip for the candidate anchor and inline composition, even when the remote program hides its cursor. The candidate anchor stays within the pane while a resize is pending, and the terminal command queue receives committed text.

The egui terminal embeds its font fallbacks. JetBrains Mono supplies the cell metrics and the terminal snapshot supplies each text run's column and span. The regular and bold families try the JuliaMono subset before Maple Mono NF CN, then use the bundled Hangul, Nerd Font, Han and additional Noto script and music subsets. The terminal uses Noto Color Emoji by default for supported Emoji graphemes. A bounded cache shared by egui viewports shapes and decodes the bundled bitmap on the blocking pool, then the view fits the texture inside the existing cell span. Text presentation, unsupported sequences and the Monochrome setting use the text path. The shared appearance settings store the preference. If a non-ASCII run exceeds its assigned grid span, the view fits its ink inside that span. [Font sources and licenses](../assets/fonts/README.md)

The egui terminal view routes pointer gestures using the visible terminal modes and the pointer position at each event. The pane tracks consecutive local primary clicks in the same cell and maps display columns to logical columns for selection. It keeps wheel accumulation in the pane and reserves space in the bounded input queue for a release before sending a program-bound press. While a button is held, the pane reports motion only when the character cell or, in SGR pixel mode, the pixel position changes. The session worker encodes the event against the live terminal modes. It resolves double-clicks against the shared text-target parser and terminal word boundaries, and triple-clicks against the terminal's logical line boundaries, using the requested frame revision.

Local PTYs and SSH terminals advertise Kitty Graphics through `TERM_PROGRAM`. The session worker decodes Kitty packets with the shared terminal model, which accepts only in-band image data and bounds image dimensions, transfers and retained rasters. The model projects visible images into cell spans. The egui view reuses the bounded texture cache for Kitty Graphics, Sixel and OSC 1337.

The session worker maps web links and file references to visible terminal cells. It uses OSC 8 targets and the plain text recognizer. The terminal model parses file URIs and path references and retains directory context for OSC 8 file cells on both screens. The session worker resolves relative targets from that context and checks the reported host against the session. Hover and activation share the owning pane's link map. The view can activate an OSC 8 target on an ordinary left-button release. It leaves dragging on that target to local selection. Targets recognized from plain text use the platform link modifier. The worker validates the live session, cell, and frame revision for activation. Web and local file opening run on the blocking pool. A remote target carries its optional source position and SSH endpoint to the workspace. The workspace checks the saved profile before selecting or opening the matching SFTP tab. Its worker resolves the path through paged navigation. For a source position, the worker uses the regular SFTP download queue to stream into a dedicated directory under the local system temporary directory. The tab tracks the transfer ID and destination and opens the copy after publication. On shutdown it stops the transfer worker before cleaning up temporary copies.

Each terminal pane uses a bounded command queue and receives the latest owned terminal snapshot. A background task owns the `TerminalModel` and the existing local PTY or SSH worker handle. It parses output and sends protocol replies independently of frame publication. The workspace publishes one live refresh policy for all terminal sessions. macOS reads AppKit's application activation state. Other platforms use the native focus state of AxSSH's viewports. Visible panes use the configured foreground or background rate, with a toggle to use the foreground rate throughout. Saving changes updates running sessions. Hidden tabs coalesce snapshots at 4 FPS and text-only updates leave the window asleep. Showing a tab or reactivating the app makes pending visible output eligible to publish immediately, subject to the terminal's synchronized output mode. Connection-state and title changes still wake the window. Closing a terminal tab drops its panes' snapshot receivers, cancels their connection flows, and shuts down and joins their workers. The application waits for worker cleanup after the event loop exits.

The egui terminal draws single-cell box and block runs on the physical pixel grid. Adjacent cells derive their common edge from the same grid coordinate. The shared model keeps a two-cell ZWJ sequence together when an incoming text-default symbol would fit with VS16, even if the selector arrives in another read. The probe never inserts a selector into the stored text.

For ordinary foreground output, the session waits for a short pause between redraw fragments before publishing the next snapshot. At 60 FPS the pause is about 16.7 ms, and the coalescing window ends at most 33.3 ms after the first fragment. Both windows shorten at higher configured rates. The configured frame-rate limit still applies. Mode 2026 holds the previous snapshot until the synchronized update ends or times out. A synchronized update that begins and ends within a single read skips the ordinary coalescing window.

The SSH and SFTP frontend uses the transport host probe. First-time confirmation pins the exact fingerprint in a per-connection profile copy. When the user confirms with saving enabled, the worker verifies the key in the real handshake and writes it to the user's `known_hosts` on the blocking pool before user authentication. The write rechecks current trust records. A mismatched or revoked key blocks authentication. The dialog sends transient secrets via a bounded reply channel. Background tasks read credentials. The application supports saved passwords, password entry, private keys and runtime agent authentication.

Terminal recovery publishes a typed offer with the ended frame. The owning pane renders the card inside its clipped bounds and sends a revision-bound decision over a separate bounded channel. The worker reloads the saved profile, preserves the terminal model, and allocates a fresh input queue after connecting. SFTP uses the same card within its tab and retains its own worker route and directory checkpoint. SSH attempts follow the existing host-key and authentication flow.

Each egui SSH terminal passes the saved profile’s forwarding choices and current X11 preferences to the existing worker at startup. The worker owns request acknowledgement and relay authorization. The tab and detached connection tooltips show X11 status from the live panes on that tab. When any of those panes reports an X11 failure, the tooltip shows the distinct failure reasons. SSH agent forwarding failures appear in the owning pane. The Settings tab discovers local X servers on the blocking pool. SFTP-only workers do not request forwarding.

Each egui SFTP tab owns an independently authenticated SFTP worker. The adapter retains the first remote directory page sent before the worker reports readiness. It scopes later pages to their directory request IDs. Local directory reads run on the blocking pool. The adapter publishes bounded listings to egui, with up to 2,000 entries displayed per pane. A selection or a drop on the opposite file list creates a batch bound to the displayed directory revisions. Internal drag payloads retain the originating tab and source selection. Native drop events carry paths only. The active SFTP tab confirms the server and current remote directory before queueing an upload from those paths. The batch adapter revalidates the destination before scanning. The adapter streams local upload discovery through a bounded channel and queues remote download roots through the existing worker. The worker handles recursive downloads, relative paths, transfer policy, filters, and conflict validation. A directory stays in the transfer list until its final summary arrives. Pause, resume, and cancel target the active batch. Conflict decisions can apply to an individual file or its batch. Closing the tab cancels pending authentication or shuts down discovery and transfer tasks.

## SSH security contract

The transport rejects unknown, changed, or revoked host keys during the actual handshake.
A first-contact prompt binds acceptance to the observed key and current attempt.
Passwords and key passphrases are transient inputs, and saved passwords use the
configured credential store. SFTP sessions authenticate independently.

## Logging lifecycle

The desktop entry keeps its logging guard through worker shutdown. Diagnostics
expose build and platform metadata; avoid logging secrets and terminal content.

See [Development](development.md) for packaging and [Using AxSSH](usage.md) for the user workflow.
The pre-cutover architecture remains in Git at `a9a1d3e`.
