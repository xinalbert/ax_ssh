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

`axssh-app` owns the Slint sources, application state, and callback wiring. With
the default `slint-ui` feature, its build script compiles `crates/axssh-app/ui/app.slint`, and
`crates/axssh-app/src/app.rs` includes the generated types. The repository root
provides shared assets, translations, and packaging inputs. The desktop package
initializes the process and logging and passes the executable's version and
build revision to `axssh-app`. Its `src/lib.rs` re-exports the existing library
modules. The transport crate owns the authenticated connection, channel pool,
and worker shutdown shared by SSH and SFTP.

## Experimental egui workspace

egui disables Kitty Graphics at terminal startup and selects the AxSSH identity through the transport’s `TerminalProgram`. Each SFTP tab owns its file open requests and reuses the session’s bounded read operation for remote files. Background tasks use the shared `file_open` module to validate files and invoke the default application.

On the `egui` branch, egui is the target for new frontend work and migration. The existing Slint frontend is the behavior reference and current release path. New egui features must build and be testable with `slint-ui` disabled. Shared application and domain code uses owned snapshots, commands, and settings without depending on either UI toolkit. The release cutover moves `ax_ssh` to egui and updates packaging inputs and validation together. Slint retirement follows verification of the packaged egui entry. [Migration plan](egui-migration/plan.md#e7-platform-acceptance-and-release-evaluation)

The `egui-preview` feature adds a separate `ax_ssh_egui` executable for evaluating the current AxSSH workspace in egui. `crates/axssh-desktop/src/egui_main.rs` provides startup and logging. `crates/axssh-app/src/egui_preview.rs` and its `egui_preview/` child modules own egui layout, keyboard focus, clipboard gestures, and session coordination. The default `ax_ssh` executable requires `slint-ui`. Selecting only `egui-preview` builds the preview without Slint runtime or build dependencies. Both frontends use the session grouping and terminal color and row rendering logic in `axssh-app`. Slint-specific markup, font metrics generation, and the Slint compiler are gated by `slint-ui`.

The preview uses the Slint window size, sidebar and tab layout, AxSSH palettes, and terminal font size and line height. It reads saved profiles from `axssh-config` and opens saved SSH profiles in terminal or standalone SFTP tabs. Saved Telnet and serial profiles also open in the workspace.

The egui editor saves passwords through the same protected credential store and rollback logic as Slint. The server editor accepts a separately verified host-key pin. The connection prompt pins the observed key for the current connection while the transport continues to enforce system trust. Telnet and serial connections use their existing workers. On an unexpected terminal disconnect, the session reloads the saved connection before retrying and creates a fresh input queue for each attempt.

The sidebar uses saved profile UUIDs to group SSH and SFTP tabs. The workspace handles switching and closing by tab ID. The sidebar keeps group and server disclosure state across layout changes and temporarily expands search results.

egui child modules own the sidebar menus, profile editor tabs and confirmation dialogs. Each editor tab owns its draft and receives save and serial discovery results by tab ID. Switching tabs keeps the draft in memory. The private-key selector uses the existing transport discovery on the blocking pool and receives only usable paths from the local account’s `~/.ssh` directory. A background task reloads the session store, validates and writes through `ConfigStore`, then returns sidebar data after success. `session_transfer.rs` owns the clipboard format, validation, sanitization, and import naming for both frontends. The egui File menu requests paste through eframe. Its root input adapter consumes the resulting clipboard event and passes bounded text to the saved-session worker. Credential removal and the profile write run in one background operation that restores the credential if the save fails.

If credential cleanup fails while deleting a server, egui retains the profile and offers a retry. An explicit profile-only action revalidates and deletes the profile without accessing the credential store.

Both frontends use the release-to-icon mapping in `crates/axssh-app/src/system_icons.rs`. After a successful SSH or SFTP connection, egui requests a bounded release probe for automatic profiles without valid cached detection. The saved-session worker checks the current destination before writing the result and refreshes the sidebar and tab icons. The Local Shell icon uses local startup discovery.

The egui workspace menu defines typed commands in `egui_preview/menu.rs`. macOS adds AppKit menus on the main thread and delivers commands through a bounded queue. The in-window menu uses the same commands and enablement rules. Workspace commands reuse the existing tab and profile actions, and Edit acts on the focused terminal or text field.

`egui_preview/session/clipboard.rs` reads the clipboard and encodes images on the blocking pool for a user-initiated terminal paste. The originating session holds one paste at a time and owns local temporary PNGs. It reuses the current SSH worker's bounded SFTP attachment upload for remote images. The session encodes the resulting path for its live terminal's paste mode and releases the temporary files on shutdown.

The desktop entry passes build metadata and the existing log directory to egui. eframe receives the bundled AxSSH PNG as the native viewport icon, and the About page uses the same decoded image. The AppKit and in-window About commands open that Settings page. A background task opens support destinations, and the clipboard payload is built only from version, revision, platform, build type and interface.

On macOS, the local egui launcher passes its optimized binary to the standard macOS packager to produce `target/AxSSH.app` and starts it through Launch Services. eframe presents the main window, and the initial local terminal takes widget focus when the window receives native keyboard focus.

The tab bar routes window dragging through its blank regions and applies tab reordering on release. On macOS, `egui_preview/macos_window.rs` disables AppKit's automatic dragging on the main content view and recovers the release position when a tab drag ends outside it. The native window buttons keep their own AppKit views. The overlapping-window button and the tear-off gesture move the live tab to an eframe deferred viewport. Its ID, terminal panes, and SFTP state travel with the view. Worker updates wake the owning viewport. The return button and native close restore the tab to the main workspace. The destination viewport receives native focus and restores the last focused terminal pane once the window is active. Detached windows handle their own input and file drops. On macOS, the detached viewport draws its session title, system icon, split controls, and return button over the transparent native title bar, using the terminal or SFTP theme background. Shell title updates reach both the visible title and the native window title through the detached viewport.

The egui pane tree owns layout, focus and divider proportions for a terminal tab. A split launches another terminal session using the local shell or the saved SSH or Telnet profile. Closing an added pane collapses its branch and cancels its worker. A local or SSH shell exit publishes an end reason distinct from a connection failure and wakes the root workspace, even for a hidden tab. The workspace removes the ended pane and closes the tab or detached viewport when its last pane exits.

`egui_preview/workspace.rs` maps window geometry, tab IDs, pane trees and SFTP directories to the shared versioned `WorkspaceSnapshot`. A single background writer coalesces layout changes and writes a final private checkpoint on quit. A layout outside the snapshot schema limits is skipped, keeping the last valid checkpoint. Terminal workers publish bounded plain text and finish publishing after their frame receivers close. Explicit file operations run on the blocking pool, validate before replacing the current workspace, and wait for the old workers to finish. Each terminal pane and SFTP worker holds a lifetime receiver through connection, recovery, and cleanup. The workspace uses those receivers to wait for teardown without imposing a session quota. Automatic checkpoints live under `egui/` in the private configuration directory. Named workspace files use the same format as Slint. On first launch without an egui checkpoint, the preview reads the existing Slint snapshot. Startup and explicit opens launch fresh sessions through the standard trust and authentication flow. SFTP tab IDs survive reconnection and workspace restore. The transport matches recovery records against the actual authenticated server identity. The background writer saves sidebar mode changes immediately in the private `egui/sidebar-state` file and retries on the final checkpoint if needed. The macOS Quit menu asks eframe to close the root viewport so the application can finish checkpointing. Startup reads it before creating the window. The mode can be saved even when the tab layout exceeds the checkpoint limits.

The focused egui terminal pane anchors the system input method's candidate window to the cursor cell. The terminal view uses the same grid and clip for the candidate anchor and inline composition, even when the remote program hides its cursor. The candidate anchor stays within the pane while a resize is pending, and the terminal command queue receives committed text.

The egui terminal embeds its font fallbacks. JetBrains Mono supplies the cell metrics and the terminal snapshot supplies each text run's column and span. The regular and bold families try the JuliaMono subset before Maple Mono NF CN, then use the bundled Hangul, Nerd Font, Han and additional Noto script and music subsets. The terminal uses Noto Color Emoji by default for supported Emoji graphemes. A bounded cache shared by egui viewports shapes and decodes the bundled bitmap on the blocking pool, then the view fits the texture inside the existing cell span. Text presentation, unsupported sequences and the Monochrome setting use the text path. The shared appearance settings store the preference. If a non-ASCII run exceeds its assigned grid span, the view fits its ink inside that span. [Font sources and licenses](../assets/fonts/README.md)

The egui terminal view routes pointer gestures using the visible terminal modes and the pointer position at each event. The pane tracks consecutive local primary clicks in the same cell and maps display columns to logical columns for selection. It keeps wheel accumulation in the pane and reserves space in the bounded input queue for a release before sending a program-bound press. The session worker encodes the event against the live terminal modes. It resolves double-clicks against the shared text-target parser and terminal word boundaries, and triple-clicks against the terminal's logical line boundaries, using the requested frame revision.

The session worker maps web and SSH path links to visible terminal cells using terminal metadata and the plain text recognizer shared with Slint. Hover and activation use the same map from the owning pane's frame. For a modifier click the worker checks the live connection, cell, and frame revision. It opens web targets on the blocking pool and returns remote paths with the owning SSH endpoint. The workspace checks the saved profile before selecting or opening a matching SFTP tab. Its worker resolves the path using the current directory listing and existing paged navigation.

Each terminal pane uses a bounded command queue and receives the latest owned terminal snapshot. A background task owns the `TerminalModel` and the existing local PTY or SSH worker handle. It parses output and sends protocol replies independently of frame publication. The workspace publishes one live refresh policy for all terminal sessions. macOS reads AppKit's application activation state. Other platforms use the native focus state of AxSSH's viewports. Visible panes use the configured foreground or background rate, with a toggle to use the foreground rate throughout. Saving changes updates running sessions. Hidden tabs coalesce snapshots at 4 FPS and text-only updates leave the window asleep. Showing a tab or reactivating the app makes pending visible output eligible to publish immediately, subject to the terminal's synchronized output mode. Connection-state and title changes still wake the window. Closing a terminal tab drops its panes' snapshot receivers, cancels their connection flows, and shuts down and joins their workers. The application waits for worker cleanup after the event loop exits.

The egui terminal draws single-cell box and block runs on the physical pixel grid. Adjacent cells derive their common edge from the same grid coordinate. The shared model keeps a two-cell ZWJ sequence together when an incoming text-default symbol would fit with VS16, even if the selector arrives in another read. The probe never inserts a selector into the stored text.

For ordinary foreground output, the session waits for a short pause between redraw fragments before publishing the next snapshot. At 60 FPS the pause is about 16.7 ms, and the coalescing window ends at most 33.3 ms after the first fragment. Both windows shorten at higher configured rates. The configured frame-rate limit still applies. Mode 2026 holds the previous snapshot until the synchronized update ends or times out. A synchronized update that begins and ends within a single read skips the ordinary coalescing window.

The SSH preview uses the transport host probe and still runs the worker's host-key check in the real handshake. The first-time confirmation pins the exact fingerprint in a per-connection profile copy. It leaves the saved profile and `known_hosts` unchanged. A mismatched or revoked host key blocks authentication. The dialog sends transient secrets via a bounded reply channel. Both frontends use the same background credential reads. The preview supports saved passwords, password entry, private keys and runtime agent authentication.

Terminal recovery publishes a typed offer with the ended frame. The owning pane renders the card inside its clipped bounds and sends a revision-bound decision over a separate bounded channel. The worker reloads the saved profile, preserves the terminal model, and allocates a fresh input queue after connecting. SFTP uses the same card within its tab and retains its own worker route and directory checkpoint. SSH attempts follow the existing host-key and authentication flow.

Each egui SSH terminal passes the saved profile’s forwarding choices and current X11 preferences to the existing worker at startup. The worker owns request acknowledgement and relay authorization. The pane shows forwarding events from its own worker and the Settings tab discovers local X servers on the blocking pool. SFTP-only workers do not request forwarding.

Each egui SFTP tab owns an independently authenticated SFTP worker. The adapter retains the first remote directory page sent before the worker reports readiness. It scopes later pages to their directory request IDs. Local directory reads run on the blocking pool. The adapter publishes bounded listings to egui, with up to 2,000 entries displayed per pane. A selection or a drop on the opposite file list creates a batch bound to the displayed directory revisions. Internal drag payloads retain the originating tab and source selection. Native drop events carry paths only. The active SFTP tab confirms the server and current remote directory before queueing an upload from those paths. The batch adapter revalidates the destination before scanning. The adapter streams local upload discovery through a bounded channel and queues remote download roots through the existing worker. The worker handles recursive downloads, relative paths, transfer policy, filters, and conflict validation. A directory stays in the transfer list until its final summary arrives. Pause, resume, and cancel target the active batch. Conflict decisions can apply to an individual file or its batch. Closing the tab cancels pending authentication or shuts down discovery and transfer tasks.

See the [development instructions](development.md#egui-workspace-preview) for the launch command and current scope.

## Shared application flows

- Session duplication, import and group changes share a serialized blocking
  transaction. It snapshots profiles/groups under a short application-state
  lock, reloads committed settings and writes through `ConfigStore` without that
  lock, then publishes only profiles/groups after success. An owned persistence
  gate remains with the blocking operation even if its async caller is cancelled;
  Settings previews remain independent of both the disk candidate and completion.
- `crates/axssh-app/src/app/worker_shutdown.rs` owns cleanup tasks independently of visible tabs.
  Tab close cancels reconnect/media/clipboard intents and probes and requests
  disconnect before removing the tab route. The registry reaps completed tasks
  and process exit drains both earlier tab closes and remaining live workers under
  the existing 25-second deadline. Workspace replacement and local-shell cleanup
  retain completion receipts while the registry retains task ownership.
  Removing a worker from tab state and registering its cleanup use the same
  state lock, so a concurrent exit drain cannot miss the transferred worker.
- `SettingsPane` passes its draft through one `submit-draft` function for preview
  and save. The tab ID and close flag select persistence; bundled-font reads run
  on Tokio blocking tasks and registration stays on the Slint UI thread.
- Local and remote SFTP directories share the bounded history transition.
  Directory reads, path validation and request IDs keep their
  existing owners. Each native window creates only its visible `SftpPane`;
  detached windows do not create the hidden main-layout copy or export its geometry.
- Telnet and Serial retain separate workers and adapt their events into one
  application monitor, preserving attempt checks, timestamps, protocol replies,
  presentation deadlines and reconnect policy.
- New and restored SSH tabs share one cancellable host-key probe. Only the
  matching tab, profile, target and probing phase may consume the result.
  Unknown, changed and revoked observations still require the existing trust
  policy; transport `check_server_key` independently enforces trust.
- The window router is installed once before callbacks. UI updates use its
  bounded refresh gate. SFTP browser/transfer tasks belong to the SFTP-only
  worker; the terminal worker owns shell and X11 tasks.
- After an SSH session reports `Connected`, its worker may open a separate,
  bounded exec channel to read a short remote release label. Each worker probes at most once, with a
  four-second timeout and a 2 KiB output cap, never writes into the interactive
  terminal, and reports no label when the remote shell or release source is
  unavailable. The application deduplicates probes across a profile's SSH/SFTP tabs,
  skips them for manual choices or valid caches, and binds successful metadata to
  the current destination and attempt. Config owns the persistent cache schema;
  a blocking task saves only that metadata under the process-wide persistence gate,
  waiting for pending profile/credential mutations and preserving Settings previews.
  Results from
  detached windows also refresh the main connection model; the existing
  connected state remains the fallback.
- User exports and private configuration share temporary-file write, fsync,
  close, atomic replacement and cleanup. Their wrappers retain distinct parent
  permission rules: exports preserve the directory, private storage restricts it.

## Module responsibilities

| Area | Owns | Must not own |
| --- | --- | --- |
| `crates/axssh-app/ui/` | Main composition, feature components, Settings category pages, visual states, user gestures, generated callback contracts | Filesystem access, Tokio tasks, russh handles |
| `crates/axssh-app/build.rs` | Single Slint entry and bundled translations | Executable resources, executable revision metadata, or language registry generation |
| `crates/axssh-app/src/app.rs` | Generated Slint type declaration, process-level UI startup, and callback composition | Renderer/runtime configuration, window lifecycle, platform helpers, feature implementations, SSH protocol details, or JSON schema details |
| `crates/axssh-app/src/app/runtime.rs` | Renderer selection, bounded Tokio runtime/thread configuration, and startup bundled-font loading | Generated Slint types, feature callbacks, transport, or persistence |
| `crates/axssh-app/src/app/window_bridge.rs` | Detached workspace creation/restore/return/close, window activation hook, native titlebar actions, and explicit Slint window-resource release | Transport ownership, persistence schema, or worker internals |
| `crates/axssh-app/src/app/platform_support.rs` | Clipboard access, build-only diagnostics, external opener calls, and macOS application-menu wiring | Secrets, session state persistence, or SSH/worker state |
| `crates/axssh-app/src/app/window_state.rs` | UI-thread normal window geometry capture, monitor/DPI fitting and maximized restoration | Filesystem, workers, credentials or generated component declarations |
| `crates/axssh-app/src/app/workspace_autosave.rs` | Debounced checkpoints, one latest pending snapshot and serialized background writes with shutdown drain | Native window ownership, credentials or SSH state |
| `crates/axssh-app/src/app/worker_shutdown.rs` | Worker cleanup task ownership, completion receipts and deadline-based exit drain | Slint types, visible Tab state, transport implementation or persistence |
| `crates/axssh-app/src/app/window_router.rs` | Private multi-window route, detached-transfer and pane-tree ownership | Generated type declaration, feature implementations, SSH protocol details, or JSON schema details |
| `crates/axssh-app/src/app/macos_window.rs` | Main-thread AppKit title-bar setup, running-application icon, and standard application-menu action binding | Generated Slint types, persisted settings, SSH or worker state |
| `crates/axssh-app/src/app/native_file_drop.rs` | Windows and Linux native cursor lookup for external file-manager drops, with logical-coordinate conversion and safe fallback boundaries | Filesystem access, SFTP state, transfer queue, or target selection |
| `crates/axssh-app/src/app/workspace.rs` and `crates/axssh-app/src/app/workspace/` | Private workspace facade plus focused Tab lifecycle, Session Editor transaction, and profile/group management wiring | Generated type declaration, transport implementation, persistence schema, or broader public API |
| `crates/axssh-app/src/app/{connection,connection_monitor,terminal_bridge,settings_bridge,view,serial_bridge,sftp_bridge}.rs`, `crates/axssh-app/src/app/{connection,view,sftp_bridge,terminal_bridge}/` | Private application-bridge feature wiring and cohesive snapshot/Slint mapping modules, including protocol dispatch, SSH trust/authentication, direct workers, serial discovery, SFTP intents, detached opener dispatch, pane models and settings/options mapping | Generated type declaration, transport implementation, or persistence schema |
| `crates/axssh-app/src/file_icons.rs` and `crates/axssh-app/src/file_icons/platform/` | Bounded process-local file-icon keys/cache and owned RGBA fallbacks; cfg-scoped platform resolvers | Slint models, SFTP sessions, arbitrary path inspection, or persistent cache state |
| `crates/axssh-app/src/app/local_files.rs` | Local directory metadata and regular-file revalidation without UI state | Slint types, file mutation, persistence, or SSH handles |
| `crates/axssh-app/src/sftp_uploads.rs` | Streaming local upload discovery shared by both frontends | UI state, worker handles, or network I/O |
| `crates/axssh-app/src/app/state.rs` and `crates/axssh-app/src/app/state/` | UI-independent workspace tabs, per-tab terminal/worker state, attempt transitions, and their tests | Slint component/model types or russh protocol details |
| `crates/axssh-app/src/{session_groups,terminal_render}.rs` and `crates/axssh-app/src/app/{input,credential_tasks}.rs` | Testable input/group/render mapping, theme-aware terminal defaults, and blocking credential task boundary | Window ownership, transport handles, or mutable UI state |
| `crates/axssh-app/src/app/diagnostics.rs` | Redacted keyboard classification, fixed diagnostic route/action fields, and the dedicated tracing target | Raw terminal/clipboard text, paths, profile labels, hosts, credentials, or transport state |
| `crates/axssh-core/` | Bounded terminal I/O values, grid dimensions, input limits, and audio format | UI types, runtime tasks, transport handles |
| `crates/axssh-media/` | Audio capture, conversion, transcription payloads, and image/clipboard preparation | Slint state, transport handles |
| `crates/axssh-config/src/config.rs` and `crates/axssh-config/src/config/` | Stable config entry and explicit exports; session/profile domain, settings, theme normalization, legacy migration, private JSON persistence and atomic replacement | Slint types, network connections, plaintext password storage |
| `crates/axssh-config/src/credentials.rs` | Profile-scoped system-keyring and encrypted-vault records | UI state, plaintext configuration, SSH transport handles |
| `crates/axssh-terminal/src/terminal.rs`, `crates/axssh-terminal/src/terminal/model.rs`, `crates/axssh-terminal/src/terminal/render.rs`, `crates/axssh-terminal/src/terminal/selection.rs`, `crates/axssh-terminal/src/terminal/input.rs`, and `crates/axssh-core/src/terminal_dimensions.rs` | Bounded terminal DTOs and model, shared dimension contract, cell styles/snapshots, viewport and selection behavior, and terminal key encoding | Slint types, network handles, credentials |
| `crates/axssh-transport/src/local_shell.rs` | Cross-platform shell discovery and one bounded worker-owned local PTY process per tab | Slint state, SSH trust, persisted terminal contents |
| `crates/axssh-transport/src/x_server.rs` | Platform X-server provider options, system application discovery with standard-path fallback, local display candidates, and bounded process startup | SSH channels, UI state, cookies, profile mutation, or remote server configuration |
| `crates/axssh-transport/src/ssh.rs` | russh handler, host-key decision, password/private-key/runtime-agent authentication, shell and server-opened X11 channel boundary | Window updates, persistent session mutation, UI formatting, agent identity management |
| `crates/axssh-transport/src/ssh/private_keys.rs` | Local `.ssh` private-key discovery and blocking key loading | Passphrase persistence, UI state, host trust decisions |
| `crates/axssh-transport/src/ssh/x11.rs` | X11 authentication gating, local DISPLAY/xauth resolution, bounded preparation delegated to `XServerPlan`, setup rewrite, endpoint connection, and relay | UI state, profile mutation, cookie persistence, provider-specific process launching, or remote access-control changes |
| `crates/axssh-transport/src/ssh/worker.rs` and `crates/axssh-transport/src/ssh/worker/` | Bounded session startup/commands, plus private shell/X11 and SFTP-only lifecycle modules; coalesced resize, batched events, cancellation and shutdown | UI state or profile persistence |
| `crates/axssh-transport/src/sftp.rs`, `crates/axssh-transport/src/sftp/edit.rs`, `crates/axssh-transport/src/sftp/transfer.rs`, and `crates/axssh-transport/src/sftp/transfer/cache.rs` | Bounded SFTP v3 packet adapter, directory browser, worker-owned chunked download/upload, guarded byte edits, rename/delete and private temporary publication/cleanup | Slint types, credentials, profile persistence, detached opener calls, or russh trust decisions |
| `crates/axssh-transport/src/telnet.rs` | Plaintext TCP lifetime, RFC 854 option filtering, NAWS, bounded input/output, cancellation and shutdown | Credentials, SSH trust, UI state or terminal rendering |
| `crates/axssh-transport/src/serial.rs` | Non-opening port discovery, stable USB identity matching, serial parameter mapping, and one bounded device worker | Automatic device opening/probing, UI state or persisted profile mutation |
| `crates/axssh-desktop/src/logging.rs` | Global tracing subscriber, log directory, daily rolling writer, retention and flush guard | Credentials, feature state, UI or SSH handles |
| `crates/axssh-desktop/src/main.rs` | Process startup and logging-guard lifetime | Feature logic |

The SFTP application facade composes private `sftp_bridge/{navigation,files,drag,transfers}.rs` modules; both frontends use the local upload discovery in `crates/axssh-app/src/sftp_uploads.rs`. The terminal facade composes input, native events, geometry, output, clipboard, targets, pane actions and local-shell monitoring. `workspace/startup.rs` owns checkpoint recovery and recent-file reconciliation. Generated Slint types remain declared only in `crates/axssh-app/src/app.rs`.

`config/settings.rs` aggregates category modules with explicit exports; `state/tabs.rs` keeps Tab lifecycle while its children own refresh batching, snapshots and terminal state. SFTP transfer children own control, upload, download and discovery; worker handles and public DTOs retain their existing facade. `crates/axssh-app/ui/sftp/{types,directory,transfers}.slint` are imported explicitly by the pane. These moves preserve schema, callback payloads, layout and transport ownership.

Larger regression suites live in private child modules alongside their owner:
`local_shell/tests.rs`, `sftp/tests.rs`, `ssh/x11/tests.rs`,
`terminal/input/tests.rs`, and the application input, font, settings,
presentation and rendering `tests.rs` files. Their parents declare each module
once under `cfg(test)`. Test helpers stay private; moving them does not widen the
runtime API or move domain/transport ownership into the UI.

`CredentialStore::with_entry_factory` and `PasswordEntry` form the intentional library boundary for protected providers and isolated application tests. The adapter returns owned values and generic errors; platform errors stay inside credentials. This avoids real keyring access or process-global backend replacement in tests. Private persistence restricts temporary-file permissions before replacement and reports directory-sync failures with context. A sync failure after replacement means the new file may already be published; it does not report durable success. Upload publication requires successful writes, source validation and remote CLOSE, and cancellation observed before publication cannot report `Published`.

SFTP filesystem state retains the original canonical path for directory history,
refresh, file identity and transfers. The local address bar uses the stateless
`PathPresentation.local-path` formatter: ordinary Windows extended drive paths
become `D:\...`, and extended UNC paths become `\\server\share\...`. This complete
readable value also seeds editing, accessibility and both copy actions. Device or
volume namespaces and components with verbatim-only semantics retain their prefix.
Slint’s remote bar uses `PathPresentation.remote-path` to present Windows SFTP drive
addresses such as `/G:/work` as `G:\work`, including editing, accessibility and both
copy actions. `crates/axssh-app/src/sftp_paths.rs` owns this pure presentation and input mapping.
When the server's current or home directory establishes the `/X:/` convention,
direct navigation accepts absolute Windows drive paths with either separator,
including Explorer's quoted Copy as path values, and submits `/X:/...` through the
existing validated request. POSIX sessions retain literal quotes and backslashes;
UNC addresses are not mapped to remote drive paths. Both frontends share the path conversion. egui retains the remote home so the
address bar accepts drive paths at the server root. The new folder dialog binds
to its SFTP tab’s connection and directory revision. The app worker revalidates
that destination before queuing the write and matches the result by operation ID.

Slint measures bounded display candidates with the same font as the visible text
and performs a bounded binary search outside layout bindings. Middle elision
preserves UTF-8 character boundaries, prioritizes the suffix, and caps a candidate
at 4096 characters. Resizing and font changes restart fitting. Both path bars place
Back, Forward, and Parent directory buttons before the path; existing history and
loading state control availability. Elided text never becomes a navigation target.
Header Upload/Download actions retain their selection/readiness contract;
persistence, transport and credentials remain with their existing owners.

## Application icon ownership

`assets/ion/terminal_icon.svg` is the only canonical icon source. The generated
PNG, ICO, and ICNS files are build/package inputs, not UI or transport state.
`crates/axssh-app/ui/app.slint` selects the 256px PNG for the Slint/winit window. Windows
compiles the multi-size ICO into the executable from
`packaging/windows/axssh.rc`. On macOS, the application bridge sets the running
Dock icon on the UI thread, while the `.app` bundle uses the ICNS named by its
`Info.plist`. Linux package metadata installs the desktop entry and matching
PNG sizes in the hicolor hierarchy. None of these paths reads the reference
checkout or bypasses the font resource-loading contract.

## Slint component state ownership

`crates/axssh-app/ui/app.slint` exports `AppWindow` as the sole Rust-facing Slint contract. It
owns top-level composition, the cross-platform menu tree, and generated
callbacks/properties only. The root maps the existing Rust-facing flat snapshot
properties declaratively into small UI DTOs, rather than letting Rust reach into
arbitrary internal component instances:

```text
Rust
  <-> AppWindow properties / callbacks
  <-> WorkspaceShell / OverlayHost
  <-> TerminalPane / SettingsPane / SessionEditorPane
```

`SessionNavigation` owns the sidebar collapse state. `WorkspaceShell` composes
the sidebar, tabs, and content and manages picker visibility and dismissal. `ConnectionPicker`
owns the search text and initial focus. Its pure Rust callback filters the supplied
read-only model by display name and masked endpoint. The workspace's tab,
profile, terminal, and settings data is a read-only `WorkspaceViewState`; it
sends user intent such as activation, close, connect, save, or cancel upward by
callback. `TerminalPaneGroup` renders bounded per-window lists of normalized
`TerminalPane` placements and internal split dividers. Each `TerminalPane` receives a read-only
`TerminalViewState` and owns only terminal-local focus, IME proxy, selection,
cursor blink, and measured sizing. Its selection clears when the logical pane or
transparent native input loses focus, while the terminal context menu retains it
through a Copy action. `AppState` also publishes a bounded selection revision
when a real normalized resize or an effective local scroll changes the viewport
identity; `TerminalPane` clears its
local coordinates when that revision changes. Output snapshots update the grid
without advancing the revision, so a selection can remain active while the
screen refreshes. Copy then extracts the latest cells under the unchanged local
selection coordinates. Duplicate resize callbacks, zero or clamped scrolling,
and empty output do not advance it. The revision carries no selection
coordinates or text. The pane never owns a worker, a terminal buffer, or
connection state.
While a local selection or drag is active, `TerminalPane` pauses its blink timer
and resets the cursor phase to visible so the cursor does not flicker through the
selection highlight.
In either mouse-routing mode, a left click with the platform primary modifier
opens a recognized target through AxSSH. `Shift` requests local selection.
For other clicks, Local selection priority keeps ordinary left clicks,
double/triple clicks and drags local; only Alt/Option button gestures reach a
reporting TUI. AxSSH consumes Alt/Option when it serves as the routing key.
There is no release-time click replay. `TerminalPane` records the owner at
button press and reuses it in the later double/triple-click callbacks, even if
modifiers or reporting change before release. A remote-owned press clears the
local selection before forwarding, preventing an old overlay from persisting
over a new remote selection.
`TerminalModel` keeps the viewport policy explicit alongside the upstream
`display_offset`: `Follow` is the live bottom, `Detached` is user scrollback,
and `AlternateScreen` is the remote full-screen buffer. Output preserves a
detached offset, while valid keyboard input and paste return the viewport to
the live bottom. Entering or leaving alternate screen clears local scrollback
follow state, and mouse
reporting does not change the local viewport. The snapshot exposes bounded
offset and mode metadata so the UI can add return-to-bottom or unread-output
affordances without inferring user intent from geometry alone.
The Rust model remains the owner across Tab activation and pane recreation;
when a main-screen detached viewport is resized, it restores the bounded
`display_offset` after `Term::resize` instead of resetting the user to the
live bottom or the oldest available row. A new `TerminalPane` delays its
initial resize report for two frames so a transient minimum grid cannot
rewrite the terminal model during layout settlement.
Workspace text restoration stages the bounded text at the minimum terminal
grid before the first real pane resize. This lets a restored logical line
reflow while the pane grows, instead of shrinking a mostly empty default
screen and moving its leading rows into scrollback.
For an identity-preserving visible terminal, `TerminalModel` uses upstream
`TermDamage` and stable `Arc<TerminalStyledLine>` identities to rebuild only
damaged visible rows. Resize, scrollback-offset changes, and full upstream
damage still inspect the complete bounded viewport and reuse a prior row only
when its styled runs remain equal. The UI renderer caches each row by its 64-bit
source revision and a 64-bit key covering every render setting, then reuses the
existing outer `TerminalRenderLine` model and nested run models. It updates only
rows whose source or settings changed and resets the same model only when the
visible row count changes; it does not replace the dynamic line repeater on
every output snapshot. This optimization is UI-model ownership only and does
not change selection, worker, or transport contracts.
The terminal grid retains Tab cells and their upstream tab-stop positions for
content and selection extraction. Styled text runs and cursor text project a
Tab cell as one blank display cell, so Slint never receives a control character
for glyph drawing; following cells keep their original columns.
When the pane owns the gesture, a left-button double-click selects a semantic
range. Holding Shift gives the pane ownership for local selection, including
over recognized targets and with remote mouse reporting enabled. The gesture
selects a complete valid HTTP(S) URL first, including across soft
wraps but excluding trailing terminal punctuation. Otherwise `TerminalModel`
creates a temporary `alacritty_terminal::SelectionType::Semantic` and returns
only a bounded, viewport-relative range DTO; it does not retain the upstream
`Selection`. Semantic boundaries include the terminal core's punctuation,
whitespace, and matching-bracket rules. A third left click in the same short
sequence replaces that range with a temporary `SelectionType::Lines` range: it
joins soft-wrapped physical rows into one logical line, keeps hard line boundaries
intact, and is clipped before crossing the application callback. `TerminalPane`
keeps an explicit local-valid bit so a one-cell selection remains copyable even
when its anchor and focus coordinates are equal. Slint's `double-clicked` event
overrides the preceding ordinary click state, and the existing copy-on-select
preference applies once to each resulting range. `TerminalGrid` tracks
consecutive clicks by character cell and expires the sequence after the
double-click interval. Drag selection uses insertion boundaries within a
press, while repeat clicks can land on either half of the same cell.
Terminal panes intentionally have no visual frame, and `AppWindow` does not add
an additional client-area frame around the application window.
The Rust-owned terminal snapshot may also carry one small, tab-local connection
notice. A failed connection, unexpected disconnect, reconnect countdown, or
exhausted retry budget appears as a centered, size-limited non-blocking card in
the current window, including split-pane and detached Terminal windows. The
card represents the active pane's notice; switching Tabs or panes remains
available. Details wrap and scroll within the card, and narrow windows stack
the actions. The notice does not reduce the terminal grid. Its Retry and Close intents
carry the pane UUID back to the application, which revalidates the window route
before restarting the existing worker route or closing the affected tab. The
notice is deliberately absent while a host-key or authentication security phase
is active; those existing blocking security overlays remain authoritative.
Snapshots carry a typed notice kind, stable action IDs and technical details.
Slint owns translated titles, Retry/Restart/Close labels and the OSC 52
Allow/Deny question and labels, including their accessible text. Language changes
update existing notices without changing authorization or retry decisions.
Only a newly created `TerminalPane` queues one input focus retry until its first
layout pass completes, then rechecks visibility, pane focus, and blocking notices.
A connected pane focuses its native IME proxy; a connecting pane focuses a
non-text `FocusScope` instead. That waiting scope consumes Enter/Space without
buffering or sending input, so the previously focused sidebar row cannot open
another connection. The IME proxy and remote input remain gated on `connected`,
and security overlays retain focus. Identity-preserving terminal identity,
split-pane focus, connection, visibility, and divider-release requests use the
same focus choice synchronously. Terminal input, resize, scroll, and selection callbacks
carry the terminal Tab UUID, which the application validates against the
current window's pane tree before acting.
Mouse input follows the same ownership boundary. `TerminalModel` exposes
separate button and wheel capabilities from the active private mouse modes and
emits the format selected by the application: default X10, UTF-8 1005, URXVT
1015, SGR 1006, or SGR pixel-coordinate 1016. The raw DEC-private-mode tracker
survives split transport reads and applies combined mode parameters before
encoding a report. SGR 1016 uses the measured physical pointer position; it
never substitutes character cells for pixels. SGR 1006 release preserves the
pressed button, reads modifiers from the release event, and terminates with
lowercase `m`, while legacy X10 release uses button code 3. Vertical wheel maps to xterm buttons
4/5, horizontal wheel to 6/7, and Winit's portable Back/Forward side buttons to
8/9. The domain encoder also bounds the standard auxiliary 10/11 codes, but
unclassified platform buttons have no portable identity and are never guessed.
The protocol encoder is independent from the UI interaction policy. Settings
expose two policies.
Standard xterm mode forwards unmatched reporting gestures normally and uses
`Shift` as the local-selection bypass; `Alt`/`Option` remains only the xterm
modifier bit. Recognized target clicks are handled first, except when `Shift`
is held.
The default is standard xterm mode. The opt-in **Local selection priority** mode
keeps direct left dragging local and requires `Alt`/`Option` to start a remote
button gesture. `TerminalPane` omits this routing modifier from all reports
for that gesture and from pointer motion routed by the same key. Wheel events
still follow active reporting in either mode, while
`Shift` + wheel uses local scrollback. Each normalized wheel unit emits one
standards-compatible xterm wheel report; the UI-to-application input is bounded
to 256 reports per source event. `TerminalPane` chooses the gesture owner at button down;
Slint pointer capture preserves that owner through motion and release outside the
grid, and cancellation emits the matching release at the last bounded cell before
clearing the owner. Cancellation uses the modifiers from the last pointer event.
Motion is coalesced to the newest cell once per display frame. The bridge
validates the pane UUID before sending bytes to its worker and treats a full
motion queue as normal lossy backpressure; press, release, closed-worker, and
routing failures remain observable. Tokio command queues retain one slot for
those reliable events. When reporting is off, direct local selection and
scrolling remain in control. Moving focus to another pane, a divider, or another window control clears
that local selection; the terminal context-menu Copy action retains it until the
action completes. While reporting is active, the context menu is opened explicitly
only for the local owner: `Shift` + right-click in standard mode, or ordinary
right-click in Local selection priority mode; `Alt`/`Option` + right-click remains
remote in the latter mode.
Alternate-screen alternate-scroll is enabled by the terminal's default mode
and enables only the wheel capability while on its alternate screen; it never
enables button reporting. With mouse reporting off, wheel steps become Up/Down
key sequences selected by the active application-cursor mode. This lets tmux
copy mode accept the wheel with `mouse off`; neither the model nor the bridge
recognizes tmux by name. `TerminalSettings::alternate_scroll_to_home` is an
opt-in application input policy, defaulting to false for both new and older
configurations. The bridge reads the current setting for each pointer event
and repeats at most 256 complete `Up/Down + Home` pairs for alternate-scroll input.
Each unmodified Home follows its direction key to request the destination
line's start; the receiving application's key bindings determine the result.
Home uses the existing application-cursor-aware encoder, and all bytes enter
the same worker command. Mouse reporting retains priority; normal-screen, horizontal, rejected,
and non-wheel input gain no Home. No program-name detection or cursor-rendering
override is involved, and keyboard input is unchanged.
Both main-window and detached-window `TerminalPaneGroup` instances forward
`terminal-pointer-input` through `WorkspaceShell` to the application bridge,
preserving the terminal UUID and pointer DTO. Headless Slint regressions dispatch
the same wheel event through both layouts; testing a detached window alone does
not cover the main window's callback wiring.
Focus tracking is separate from pointer reporting. When the terminal requests
DEC private mode 1004, only its visible, connected, focused pane in an active
non-modal window reports xterm `CSI I` on focus-in and `CSI O` on focus-out.
`TerminalPane` publishes only the terminal UUID and a boolean; the application
bridge validates that the destination pane still belongs to the reporting
window and is connected before changing focus or clearing pressed keys.
The terminal view also observes its current connection identity so a reconnect
published without an intermediate disconnected frame reports focus-in to the
replacement worker. The bridge checks this identity under the application
state lock. An extended repeat or release for a known physical key requires a
press already queued for the focused connection.
An accepted transition sends the fixed bytes through the reliable worker
path. Switching tabs or panes, losing window activation,
opening a blocking modal, disconnecting, and removing a detached workspace all
clear the previously reported focus state.
Terminal Edit-menu intent stays in Slint as a validated command plus bounded
revision. Every pane observes that signal, but only the focused pane invokes its
existing local copy, paste, or select-all operation; selection coordinates and
text are not promoted into application state for menu routing.
Divider gestures carry only the stable preorder divider ID and a normalized
ratio. `WindowRouter` validates them against the active `PaneTree`, which owns
the bounded ratio and republishes both leaf geometry and divider geometry. When
the pane UUIDs, divider identities, and row counts still match, the bridge
updates those existing Slint model rows in place, preserving the divider's
repeater instance and pointer capture; a mismatch falls back to the normal
full snapshot refresh.
Pane focus callbacks use the same identity-checked in-place layout update, so
clicking a split pane does not replace its repeater or transparent IME proxy
before the next key event. A stale or structurally changed model falls back to
the full snapshot refresh path.
Worker-driven multi-window refreshes share the bounded, generation-based
`AppState` pending gate. Output requests carry dirty terminal UUIDs; one UI
event snapshots only matching panes in currently visible pane trees, while a
structural or non-terminal request falls back to a full routed view. Requests
received before snapshot construction join the current batch, and only requests
received after that snapshot schedule one follow-up. Hidden terminal output
therefore remains in Rust state until a later full route refresh instead of
entering the Slint event queue.
`crates/axssh-app/src/app/terminal_presentation.rs` owns a separate dirty-driven presentation
decision for each Local, Serial, SSH, or Telnet monitor. The current
`WindowRouter` route classifies a terminal in an active `PaneTree` as focused or
visible-unfocused; a terminal outside every active tree is hidden. Every focused
pending batch coalesces redraw fragments until a quiet period of at most one
nominal 60 Hz frame (about 16.7 ms, shorter with a higher configured rate), with
a fixed cap of twice that interval from the batch's first fragment (about
33.3 ms by default). Later fragments may move the quiet deadline, but cannot
extend that cap; continuous output still publishes without becoming idle.
Admission also respects the existing frame-rate deadline, so these are
coalescing budgets rather than guarantees of on-screen latency. A 250 ms quiet
period resets a burst. GPU and other non-software renderers use 16/33/50 ms as
a burst passes 500 ms and two seconds; software uses the configured focused
interval without that reduction. Continuous output without a quiet gap can
approach 30 FPS with the default coalescing budget; configured FPS is a ceiling,
not a guaranteed minimum rate.
`AppearanceSettings` persists independent focused and
visible-unfocused refresh caps as FPS, clamped to 1-120 FPS and defaulting to 60
FPS and 4 FPS; the configured value caps subsequent output on every renderer.
A visible-unfocused split pane presents at most once per configured
interval, while a hidden Tab has no presentation deadline.

`AppState` admits only one queued or in-progress UI refresh batch: output
before the UI takes that batch is coalesced into it, and output after snapshot
construction schedules at most one follow-up. The terminal keeps one bounded
pending snapshot. Output parsing marks the next frame pending, so unrelated UI
refreshes keep the last admitted snapshot until the presentation deadline. Each
new admission replaces the pending state with the latest snapshot and merges
earlier damage. A slow UI therefore keeps the newest admitted cursor even if
more unadmitted fragments arrive; those fragments still wait for their own
deadline. No earlier dirty rows are lost. If an initial snapshot
has no dirty rows and its cursor, viewport, and mouse-reporting state match the
last published snapshot, it never enters the Slint queue; control-only terminal
sequences therefore do not cause a redraw. Settings preview and save publish the
new policy through `WindowRouter`, waking monitors with pending
output immediately. Route revisions wake only monitors with pending output, so a
pane focus or Tab change applies the new policy without polling. If either
route/policy watch sender is gone, its receiver is removed after that one wakeup
and no closed wait branch is retried. Native window activation is runtime-only: the
Slint `WindowActiveChanged` event hook matches each event's native window handle
to its `AppWindow` route and publishes changes through the same route revision.
On macOS, a UI-thread poll also reads each `NSWindow.isKeyWindow()` every 500 ms
as a fallback when a platform activation event or native handle is unavailable.
While a window is inactive, every visible terminal in that window
uses the configured visible-unfocused FPS cap, including the pane that was last
focused. Hidden terminals still have no presentation deadline. A monitor with
no dirty output has no timer wakeup.
Parsing, protocol responses, worker errors, disconnect, and shutdown still run
immediately; SSH retains the earliest worker receive timestamp across a
coalesced presentation batch.

Cursor visibility follows [DECTCEM](https://www.invisible-island.net/xterm/ctlseqs/ctlseqs.html):
`CSI ?25l` hides the model cursor and `CSI ?25h` shows it at its current
position. Both changes reach the next ordinary presentation without a separate
cursor timer or a retained-frame grace period. Visibility is independent of
the local blink preference and does not declare a redraw transaction.
Beyond ordinary frame coalescing, [synchronized output](https://github.com/contour-terminal/vt-extensions/blob/master/synchronized-output.md)
retains the last published frame while DEC private mode 2026 is set. The
same VTE parser applies incoming text and control sequences immediately.
DSR and DECRQM replies use the current protocol state and return through the
session worker. Individual and combined DEC mode resets end the hold, as do
RIS, entry into VT52, and a 150 ms deadline measured from the first set.
Repeated sets within a hold keep the original deadline. Cell selection reads
and link activation resume when the updated frame is published.

Before scheduling a terminal redraw, all four protocol monitors process up to
64 already queued worker events in order. They then yield to Tokio and give an
eligible redraw priority before receiving more events. This follows Alacritty's
bounded read-before-wakeup approach within AxSSH's worker-channel ownership:
available redraw fragments can restore the cursor before publication, while
continuous output cannot starve presentation or other tasks. The queue read
adds no further wait beyond the frame deadline, no additional output queue is created, and existing focused,
unfocused, and hidden presentation policies remain in force. An application
that leaves its cursor visible during unsynchronized drawing, shows it before
restoring its position across separate arrivals, or exceeds the synchronization
timeout can still expose intermediate positions; AxSSH does not infer a final
input position from screen contents.

For a matching pane, the bridge also retains the existing render-line and run
`VecModel` identities. It writes new rows through those subscribed models, or
resets the same model when its row count changes, before updating the outer pane
row. Unchanged pane/divider rows do not emit parent-model notifications, and a
terminal-only batch does not rebuild SFTP or unrelated workspace properties.
The visible `TerminalGrid` therefore receives a direct model notification for
output without waiting for a later focus change.
The cursor uses a retained, bounded one-row model for the same reason. Each
snapshot updates its row, column, visibility, shape, blink request, color, and
displayed cell through that model. This is the only cursor state in
`TerminalViewState`: there are no parallel scalar fields or fallback reads.
Full and incremental refreshes share one snapshot-to-cursor conversion. Slint
derives the grid cursor, preedit position, and transparent IME proxy position
from the retained model, so cursor-only protocol changes do not depend on a
focus-triggered outer DTO refresh or replace the focused input proxy.
After a terminal-only batch applies its pane model updates, the application
bridge also calls the native winit window's `request_redraw()`. This is a
presentation wake-up only: it does not alter `TerminalSnapshot`, dirty-row
selection, parser behavior, transport timing, or the bounded refresh gate. It
covers Windows and Linux software surfaces where a Slint model notification can
arrive without scheduling the next native frame, so continuous output remains
visible without requiring a click or focus change. Other platforms use the same
small request to keep the application-side contract consistent.
The process enables both Slint's Skia and software renderers. `AppearanceSettings`
owns the persisted `RendererPreference` DTO: Automatic selects `winit-skia` on
macOS and `winit-software` on Windows/Linux, GPU selects `winit-skia`, and
Software selects `winit-software`. Configuration loading and renderer selection
finish before the first `AppWindow` exists, so the Settings draft may save and
display the preference but cannot hot-switch an active renderer; it takes effect
after restart. An explicit `SLINT_BACKEND` environment value takes priority and
is left to Slint, so `SLINT_BACKEND=winit-software` remains a bounded diagnostic
fallback without changing terminal models or worker flow. The macOS Skia default
uses Metal and retains Slint's softbuffer fallback. Without an environment
override, a Skia backend-selection failure before Slint has bound its global
platform is retried once with `winit-software`. Renderer faults propagated by
window creation, show, or event-loop startup are classified into bounded
`ax_ssh::diagnostics` records; Automatic macOS persists only a non-secret local
fallback marker after a GPU/Skia/Metal fault and uses software on the next
Automatic launch. A clean Skia run clears the marker. This deliberately does
not claim to capture Skia's stderr-only generated Metal shader source: Slint's
renderer is process-global and cannot be safely switched once a Metal surface
is live. The copyable diagnostics report therefore labels shader fault counts
as application-errors-only and includes the renderer source, fallback reason,
Metal device, and live window count.
`RendererPreference` selects the process-wide Slint backend; the independent
`TerminalDrawingPreference` selects the terminal grid drawing implementation
inside that backend. `item-tree` is the only implemented and active path: the
existing `TerminalGrid` retained Slint item tree remains unchanged. The
persisted `canvas` enum value reserves a future batched custom-paint path, but
Settings displays it as unavailable and does not allow selecting or saving it
until that renderer and its compatibility checks exist. This preference does
not alter `TerminalModel`, parser behavior, PTY geometry, or backend selection.
`AppearanceSettings::software_presentation` independently selects the macOS
CPU presentation implementation. Startup maps `layer-images` or
`damage-backing-store` into a process-local softbuffer switch before the first
window creates a surface. Existing surfaces are never hot-switched, and other
platform backends do not consume this value.
Only non-root leaves of a `PaneTree` are independently closable. Their close
intent is revalidated against the owning window route, collapses that leaf in
the tree, removes exactly that runtime Tab, cancels a pending probe, and shuts
down any surviving worker asynchronously. A normal local-shell exit, or an SSH
shell's explicit protocol EOF/close, uses the same path for a child pane. The
same normal exit from the workspace root closes its visible Terminal Tab and its
entire pane tree; the regular Tab-close selection then chooses the following
Tab, or the preceding Tab when no following Tab exists. An SSH event stream that
ends without EOF/close remains a transport disconnect, so connection,
authentication, and transport failures remain visible; closing a visible
Terminal Tab still owns whole-tree shutdown.
Its internal `TerminalGrid` receives the smaller `TerminalGridView` and
`TerminalSelectionView` DTOs: it renders the bounded snapshot and turns
pointer, semantic double-click, logical-line triple-click, scroll, and context-menu gestures into callbacks, while `TerminalPane`
retains the focus, IME input, selection draft, and resize lifecycle. Pointer
callbacks carry both the containing cell and the nearest insertion boundary.
`TerminalPane` stores a mouse drag as a half-open, row-major boundary range, so
crossing one cell produces exactly one selected cell; it normalizes that draft
once into the same inclusive first/last cells used for painting and clipboard
reads. Semantic and logical-line ranges remain inclusive at the Rust boundary
and are converted explicitly into the same local half-open representation.
Terminal target activation follows the same boundary. While the platform primary
modifier is held (`Cmd` on macOS and `Ctrl` elsewhere), a pointer move or primary
modifier press asks the application bridge about the current visible row and
cell to show a complete-target underline while local or remote mouse routing is
active. The bridge uses the same primary modifier check when handling a left
click. A recognized target opens through the local URL/file handler or the SSH
SFTP companion and consumes the click. A handled click also skips the source
pane focus callback, so the companion can remain the active tab. The private
parser returns the complete bounded target character range,
which `TerminalModel` maps back to a half-open cell range; `TerminalPane` holds
only that short-lived `TerminalTargetHighlight`, and `TerminalGrid` draws its
accent underline and pointer cursor across the complete target. The highlight is
cleared on modifier release, pointer exit, text selection, or scrolling. A target
click revalidates the pane UUID and reads that single row from the
terminal model before parsing it. The private parser accepts only
`http://`/`https://` URLs and Unix-style remote paths beginning with `/`, `./`,
or `../`, removes terminal punctuation and `:line[:column]` diagnostics, and
rejects controls and overlong text. Textual URL extraction uses a startup-compiled
`regex` followed by balanced ASCII bracket/trailing-punctuation processing and
[rust-url's WHATWG parser](https://docs.rs/url/2.5.8/url/). The matcher stops at
Chinese prose punctuation and quotation marks even without whitespace, so
`#section-15)。HTTP` ends at `#section-15`. This is an AxSSH text extraction
policy, separate from URL validity; percent-encoded punctuation remains valid.
Unicode paths/hosts, IPv6, query strings and fragments are supported, and the
original spelling is retained instead of replacing it with a normalized URL.
Target opening and underline spans use the same character range, mapped through
the terminal's existing wide-cell/soft-wrap logic.
Explicit OSC 8 metadata takes precedence over interpreting the visible label.
HTTP(S) and local PTY file links use the default opener on a blocking worker.
Printed local paths use the same opener, resolving relative paths against a
validated local shell working-directory report.
The local file route validates the authority and canonical path, checks for a
regular file or directory, and rejects executable files and launcher types.
The SSH file route requires the active connection to match its saved endpoint
and checks the URI authority. A hostless file URI uses the current SSH
connection unless the cell's OSC 7 report identifies a different host. A
remote path stays within
the existing SSH/SFTP companion route: an available companion is activated and
navigated, while a companion still in trust, authentication, or SFTP-browser
startup keeps the bounded path on that runtime Tab until its normal flow is
ready. A new SFTP Tab carries the path as tab-local initial state until its
normal, independent SSH authentication starts. Neither target text nor that
initial path is persisted, logged, or sent through Slint as a terminal buffer.
For a terminal link, the matching companion lists and resolves the target
before queuing a bounded download of a regular file. Runtime transfer IDs mark
which successful downloads may invoke the default opener. The attempt check
and SFTP worker still control the transfer lifetime. Settings persist the
parent cache directory and retention days. The SFTP cache writes a private,
atomically published copy in its own marked subdirectory and ages it from its
completion time. Plain source references such as `src/app.rs:42` require a
verified working directory attached to their cells.
The private terminal render mapper can add bounded semantic color to plain
visible cells only when that option is enabled. Its private
`crates/axssh-app/src/terminal_render/highlighting.rs` uses one `regex` matcher with named
captures, compiled once before the first window is created; captures supply
ordered, disjoint byte spans instead of a per-byte classification array.
Log names follow [OpenTelemetry](https://opentelemetry.io/docs/specs/otel/logs/data-model/#severity-fields)
and the [RFC 5424 severity table](https://www.rfc-editor.org/rfc/rfc5424#section-6.2.1):
TRACE/DEBUG/INFO/NOTICE/INFORMATIONAL map to Information, WARN/WARNING to Warning,
and ERROR/FATAL/CRITICAL/ALERT/EMERGENCY to Error, using ASCII whole-word,
case-insensitive matching. The table informs the vocabulary; this overlay does
not parse syslog PRI or infer a record's actual severity.
HTTP captures require a protocol/version response prefix, a quoted request in
[Common/Combined access logs](https://httpd.apache.org/docs/2.4/logs.html#common),
or an explicit `http.response.status_code`, legacy `http.status_code`,
`http_status`, or `http_status_code` attribute. HTTP/1 response syntax follows
[RFC 9112](https://www.rfc-editor.org/rfc/rfc9112.html#section-4); HTTP/2 and HTTP/3
prefixes are accepted as diagnostic text summaries, not wire status lines.
[RFC 9110](https://www.rfc-editor.org/rfc/rfc9110.html#section-15) defines classes
1xx–5xx; AxSSH maps 1xx/3xx to Information, 2xx to Success, 4xx to Warning, and
5xx to Error. Only the status capture is colored, not its context. Naked numbers
and the previous ordinary-word/phrase vocabulary have no fallback matcher.
Eligibility remains an ASCII run of at most 512 bytes with one byte per cell,
default foreground/background, and no inverse/dim/hidden style. Runs and wrapped
rows are not joined. Compilation failure is reported once and disables the
optional overlay; no terminal contents are logged. URLs and actionable Unix
paths are intentionally excluded from this persistent overlay; target clicks
open through AxSSH, and the platform primary modifier controls their temporary
accent underline. Each status category uses the selected terminal palette by
default; an optional normalized `#RRGGBB` Settings override can
replace it. Explicit ANSI 16/256/true-color foregrounds are not replaced by
semantic highlighting. The renderer resolves program colors and inverse first,
selects an optional semantic foreground, and then applies one HSL-lightness
adjustment to the final visible foreground. `dim` is folded into that adjustment;
backgrounds, selection, and the cursor remain unchanged.
Its `key-pressed` handler remains the fallback for special keys and terminal
control chords; printable keys, Shift text, and committed IME text remain in
the native `TextInput.edited` path. The shown Winit window also records the
native modifier snapshot before Slint dispatches each key event. On macOS,
physical Control terminal chords are dispatched from that native boundary and
prevented from reaching the transparent text proxy, while configured
application shortcuts continue to the native menu path. This preserves
event-scoped modifiers for synthetic System Events input without bypassing
ordinary text or IME composition.
The transparent terminal input proxy sends and clears committed text; it does
not own an editable document. After configured terminal edit actions and the
normal terminal key route have had priority, unhandled primary-modifier Z/Y
chords (including Shift+Z) are consumed in both fallback paths. They must not
reach `TextInput` undo/redo with stale positions from cleared text. Physical
Control+Z/Y still use the terminal encoder, and ordinary text fields retain
Slint's standard editing history. Main and detached terminals share this rule.
`AppWindow.log-keyboard-event` reports a handled transient-control key after
shortcut recording and security prompts have been excluded. Native menu
commands report through the separate fixed-ID menu-action route because Slint
does not expose whether activation came from the pointer or an accelerator.
The diagnostics boundary converts every text key or paste to the fixed `Text`
label and accepts only whitelisted route/action values; no raw text or text
length becomes a tracing field.

`SettingsPane` receives a read-only `SettingsViewState`, copies it into its
private editable draft, and emits the candidate when its Settings tab is closed.
All category detail areas are individually scrollable, while the Settings
navigation and search header remain fixed. Its non-persistent global search
matches a bounded static catalog of category names, setting titles, and
descriptions case-insensitively; selecting a result clears the query, opens the
matching category, and returns that category to its top. The query and result
model are UI-local and never enter `AppSettings`, persistence, diagnostics,
workers, or transport.
The tab close intent carries the stable Settings tab ID; Rust persists the
candidate asynchronously and closes that tab only after persistence succeeds. A menu or native
platform request provides a read-only requested section; the pane owns the
currently selected section while navigating. `SessionEditorPane` follows the
same pattern with `SessionEditorViewState`: it resets its private fields only
when the incoming draft identity changes, and never mutates the Rust snapshot
while the user types. Its scroll view sets an explicit viewport height from the
editor content's preferred height, so all fields remain reachable when the
editor is taller than the current window. `in-out` properties remain inside components only where
two nested controls are editing the same local draft. Derived labels, dialog
copy, and visual states are bindings, not duplicate mutable storage.
`AppSettings` also owns bounded `SftpTransferFilterSettings`: a shared system-file preset,
an enable flag, and user filename patterns. Every client includes Windows, Linux,
and macOS names because either transfer endpoint may use another operating system.
Settings > SFTP shows the built-in patterns in a scrollable, read-only, copyable
preview. The application bridge passes the
effective basename patterns into upload and download intents; the SFTP domain
uses the same `*` matcher for direct entries and recursive discovery, keeping
transfer filtering separate from the browser's Hidden display toggle. Resetting
the SFTP-page filters enables the shared preset and clears custom patterns.
Password and vault-password fields are local secret drafts: they are blank on
every editor open, are cleared after submit, and never enter the read-only
source snapshot. A password may be left empty when saving a profile, and the
save-password toggle is explicit intent only; the storage choice is ignored
until saving is enabled.
The editor's saved-password status consumes only the current non-secret backend
reference. **Clear saved password** opens the shared management confirmation;
confirmation submits a separate `clear-saved-password` command with the profile
UUID. It runs immediately without submitting or resetting any local draft.
The editor also carries SSH-only, non-secret `sftp_remote_path` and
`sftp_local_path` fields. They are ordinary local drafts: changing them does
not open either directory, and saving them does not mutate a running Tab.

`OverlayHost` owns the local group/profile-management dialog open state and
draft, deriving its title, message, and button presentation from one action
value. It forwards a management command only after confirmation. Every blocking
dialog uses the shared `ModalFrame`: one overlay, centered surface, responsive
size cap, focus handoff, and Escape-to-cancel behavior. Text-entry dialogs focus
the primary editable field on open. Authentication chooses the password,
passphrase, or vault password field based on the prompt. SSH host-key and
authentication dialogs remain intentionally different in ownership: their
visibility and prompt identity are read-only Rust-owned security phase. The UI
may submit confirm/reject/authenticate/cancel intent, but must not locally hide
either dialog before the Rust state transition accepts it.

`OverlayHost` presents at most one dialog. A security prompt has priority over a
local management or workspace-file dialog; the covered local dialog and its
draft remain intact and resume after the security decision. A second local
request while any dialog is open is ignored rather than replacing unsaved input.
The active terminal pane's non-blocking notice shares this window layer, but
does not set `modal-open`; blocking dialogs temporarily cover it.
Its derived `modal-open` state disables application menu actions and is reported
to `WindowRouter`. The router independently treats the active Tab's pending
security phase as locked, so Tab activation, cycling, reordering, closing, pane
commands, and workspace transfer cannot race the UI-state callback. The
tab-local terminal connection notice deliberately remains non-blocking.

## Event flow

1. A Slint callback produces a small value such as a saved profile ID, unique
   tab ID, terminal key/modifier tuple, draft fields, a save-and-connect intent, a trust
   decision, or one transient secret. Authentication secrets travel through the
   dedicated SecretTextInput, whose UI value is cleared after the application
   accepts it or when the prompt is cancelled.
2. Opening a profile or local shell always creates a new terminal tab UUID,
   even when another tab uses the same target. Saved-connection input, resize,
   output, retry, and close operations route by `tab_id + profile_id +
   attempt_id`; local operations route by `tab_id`. An unknown SSH host starts
   a cancellable probe tied to that tab
   while transport remains rejected. Workspace Tab order is in-memory
   presentation state: a drag completion passes a tab UUID and bounded target
   index to `AppState`, which reorders only the existing Tab list. While held,
   Slint keeps a translucent source slot, highlights the prospective target,
   and renders a non-interactive Tab copy at the pointer; it never creates a
   second runtime Tab. The leading UI ordinal derives from that list index,
   while an instance suffix such as `#1` remains part of the Tab's stable title.
   Previous/Next Tab intent asks `AppState` to activate the adjacent UUID in
   this same list and wraps at either end; zero or one Tab leaves state unchanged.
   The Slint Tab strip keeps an activated Tab visible by adjusting its local
   `Flickable.viewport-x`; this presentation-only scroll is not persisted or
   sent through the application boundary. The Tab strip does not take keyboard
   focus when an activation snapshot arrives. Its `FocusScope` remains reachable
   by keyboard navigation and focuses on direct pointer interaction, while a
   selected terminal pane gives focus to its transparent IME input after layout.
   Each SSH Tab also owns its current connection phase: idle, cancellable host-key
   probe, pending host-key confirmation, pending authentication, or stored-
   credential loading. There is no global pending-probe, trust, or authentication
   slot.
3. After explicit confirmation, the controller atomically persists the exact
   fingerprint. Password profiles load a remembered credential on a Tokio
   blocking boundary or open a password prompt. The session editor may instead
   submit a new password inline; a blank value preserves the existing backend
   reference. A non-empty value is available to **Save & connect** as a
   Tab-scoped one-time secret, and it updates the selected backend before the
   profile save only when **Save password (optional)** is checked. A requested
   encrypted-vault save without a vault password generates a per-profile random
   unlock key, stores that key in the protected system credential store, and keeps
   the SSH password encrypted in the vault. The key is never exposed to Slint. Existing user-managed vault records
   remain vault records and still require their vault password to unlock.
   Private-key profiles
   load the selected path off the UI thread and
   request a transient passphrase only when the encrypted key cannot be opened
   without one. SSH-agent profiles bypass credential storage and the secret
   prompt, then let the worker connect to the current runtime agent after host
   trust is established. The security overlay renders only the active Tab's pending
   phase; inactive Tabs retain their own prompt until activated, and changing an
   authentication prompt clears its secret inputs before it becomes visible. Once
   a blocking dialog is visible, the current window stays on that Tab until the
   dialog is resolved; background prompts on inactive Tabs do not take focus.
4. Settings > General owns the default backend for a newly remembered SSH
   password: the encrypted application vault by default, or the platform
   credential store when explicitly selected.
   Each ordinary password prompt initializes its backend selector from that
   setting and may override it for that prompt; the selector is ignored unless
   **Save password (optional)** is checked. The session editor uses the profile's
   existing backend or the Settings default only to initialize its selector.
   Without **Save password (optional)**, an inline password is used once by **Save &
   connect** and a save-only action discards it. With **Save password (optional)**
   enabled, the
   selected backend is updated transactionally with the profile. A missing vault
   password generates a hidden per-profile unlock key in the system credential store.
   The SSH password remains in the encrypted vault; accessing its automatic
   unlock key may require authorization from the platform credential store.
   The secret is
   never returned in the source snapshot or serialized profile, and changing
   the default neither migrates nor breaks an existing credential. Deleting a profile, switching it
   to private-key or SSH-agent authentication, or rejecting a stored password removes its
   referenced credential transactionally without stopping an already-open
   terminal worker. Explicit **Clear saved password** uses the same credential
   deletion and rollback task, including the protected automatic vault unlock entry and any legacy local file, and
   commits only the cleared backend reference and unlock marker on a clone of
   the expected profile. The editor draft UUID, host trust, system detection,
   and live workers stay intact. Only the referenced profile in the persisted
   store is updated, preserving uncommitted Settings previews in memory.
   The read-only status refreshes without resetting
   local fields. A rollback retains the exact credential-store instance used
   for the mutation. Every `SessionStore` persistence path shares one process-wide
   asynchronous gate, while profile save and delete operations reserve an exclusive
   mutation token per profile. They validate
   the original profile before changing a credential and again before replacing
   `SessionStore`; a superseded operation restores its own credential backup
   before releasing the gate. The credential reference write uses the same token
   commit and is accepted only for a password-authenticated profile. Host-key
   confirmation also takes the shared asynchronous gate and its per-profile
   token: known-hosts/config file work runs in Tokio blocking tasks, and the
   profile is rechecked before every
   commit. Normal confirmation records the known-host first and then pins the
   profile. Revoked-key confirmation clears and commits the profile pin before
   attempting to remove the `@revoked` record; if that removal fails, the
   revoked record remains authoritative and the cleared pin cannot bypass it.
   These two files are not one OS transaction, so the ordering preserves the
   deny-by-default invariant on partial failure. A completed save closes only
   the editor Tab whose Tab and draft identities initiated that save.
   Reconnect timers retain only a profile UUID; when a delay expires they read
   the current profile again, and SSH, Telnet, and Serial worker setup rejects a
   snapshot that no longer equals that definition. Serial repeats this check
   after asynchronous port discovery, immediately before creating the worker.
   Credential reads have a bounded timeout. Credential mutations use a soft
   deadline only for observability and still await the uncancellable blocking
   operation before releasing the persistence gate, preserving write ordering.
5. The terminal surface uses one application keyboard boundary for both Slint
   and native Winit input. The normalized event retains logical key/text,
   physical `KeyCode`, `KeyLocation`, modifier snapshot, composing, repeat, and
   synthetic state. Slint `key-pressed`, committed `edited`, and paste events
   construct the same boundary object as Winit `KeyEvent`; committed text and
   paste intentionally have no physical identity. `crates/axssh-terminal/src/terminal/input.rs`
   emits control bytes, normal CSI, application-cursor SS3 arrow/Home/End
   sequences, and modified xterm navigation/function-key sequences. Physical
   numeric-keypad events are not intercepted for a terminal-private keypad
   mode: their text or logical key follows the same standard Slint/Winit path
   as other keyboard input, while physical `KeyCode`/`KeyLocation` remains
   event metadata. NumLock behavior, IME, and modified keypad input therefore
   keep their platform-standard handling. A
   transparent, cursor-positioned
   `TextInput` is the native text and IME proxy: special keys and terminal
   control chords use the native Winit boundary or the Slint `key-pressed`
   fallback, while printable text, Shift text, and IME commits enter only
   through `edited`; preedit remains local UI state. The application boundary
   records Winit `ModifiersChanged` state before restoring physical Control,
   Command, Option, and Shift semantics. On macOS, physical Control terminal
   chords use that event-scoped snapshot and skip configured application menu
   accelerators; AppKit's aggregate state remains only a fallback for a missing
   modifier update. This keeps synthetic and left/right Control input aligned
   without routing ordinary text through the terminal encoder. Committed IME
   and pasted text explicitly use empty modifiers, so they cannot inherit a
   still-held shortcut key.
   All keyboard callbacks crossing the Slint boundary use typed DTOs from
   `crates/axssh-app/ui/components/keyboard-input.slint`: `KeyboardEvent` is the shared
   logical/physical event, while terminal routing and diagnostics add only
   their owned context. Rust converts each DTO once into
   `NormalizedKeyboardInput`; shortcut formatting, direct-terminal routing,
   logging, and terminal encoding do not reconstruct an event from separate
   text and modifier arguments.
   `TerminalGrid` displays a nonempty local preedit value while connected,
   independently of the remote cursor's visibility or blink phase. A TUI may
   hide the protocol cursor and draw its own cursor without hiding the local
   pinyin composition. Only committed text crosses the terminal input callback;
   no composition text crosses the grid's gesture callbacks.
   `TerminalSettings.option_as_meta` is disabled by default, so Option text and
   dead keys use the text path; when enabled, Option-modified keys are terminal
   Meta input. Windows/Linux retain Alt terminal input while Ctrl+Alt printable
   text can remain AltGr text. Terminal Ctrl combinations take priority while
   the terminal is focused; `Ctrl+C` remains PTY input. Clipboard actions keep
   `Cmd+C/V` on macOS and `Ctrl+Shift+C/V` elsewhere. Workspace commands use the
   platform modifier. Selection copy remains local while paste becomes bounded
   shell input. Paste is one `KeyboardEvent` transaction: the terminal model
   removes ESC bytes, normalizes CRLF/LF to CR, and, when DEC 2004 is active,
   wraps the complete payload in `CSI 200~`/`CSI 201~`. Empty payloads and
   payloads over 4 MiB are rejected; the worker queue accepts the bounded
   transaction once and each transport writes it in 16 KiB chunks, so chunking
   never splits the bracketed-paste semantic wrapper. The default optional right-click action chooses between them
   based on selection state. When `copy_selection_on_select` is enabled, a
   completed pointer selection and Select All copy locally, and direct
   right-click always pastes; this mode supersedes the separate right-click
   preference without promoting selection or clipboard text outside Slint.
   The native Winit filter keeps one event-scoped keyboard snapshot per UI
   thread, tagged by window ID. The focused TerminalPane dispatches it after
   shortcut handling and keeps composition in TextInput until the IME commits.
   The Rust bridge checks pane ownership and connection state before it sends
   bytes. A bounded set of physical keys associates releases with the pane
   that sent the press. `TerminalModel` owns Kitty flags in separate bounded
   primary and alternate screen stacks and owns xterm `modifyOtherKeys` per
   session. The model selects the negotiated encoder and sends query replies
   through the existing bounded protocol event queue. A full reset clears
   the negotiation.
   Native text/IME and application terminal-key routing are disabled until the
   active terminal reports connected. This UI guard is repeated at the Rust
   bridge, so focus or a stale callback cannot enqueue terminal input during
   connection setup.
   Keyboard routing and major application callbacks use the dedicated
   `ax_ssh::diagnostics` debug target. Special keys have stable labels, while
   all printable, IME, password, and pasted text is recorded only as `Text`.
   Function-call events contain fixed action IDs and outcomes, never callback
   path/name/host/secret values. The target is disabled by the default INFO
   filter and is enabled explicitly for troubleshooting.
   The separate `ax_ssh::latency` debug target records only local sequence
   numbers, fixed stages, outcomes, and monotonic microsecond durations. It
   measures UI-to-worker request time, SSH command queue time, russh call time,
   and remote-output-to-UI dispatch/apply time without recording input/output
   values or lengths. `first-output-after-input` is a temporal observation,
   not proof that an asynchronous output chunk is the server echo for that key.
6. Each saved-connection terminal tab owns at most one transport worker. SSH
   starts it only after trust and authentication; Telnet starts a plaintext TCP
   worker immediately; Serial first enumerates metadata and resolves the saved
   USB identity, then opens the selected device only because the user requested
   connection. Bounded command/event queues remain independent between
   duplicate profile tabs. Closing a tab cancels pending local intents/probes and
   requests disconnect before removing its attempt route. Cleanup remains owned
   by the application shutdown registry, so late events cannot update another
   tab and immediate process exit still waits for that worker.
   While SSH trust and authentication are still in progress, the worker keeps
   waiting and discards any already-queued shell or SFTP operation. Only an
   explicit `Disconnect` or a dropped controller cancels that connection
   attempt; operational commands become valid only after `Connected`.
   The shared russh client config explicitly enables `TCP_NODELAY`, so small
   interactive channel-data writes are not held for Nagle aggregation. Telnet
   applies the same socket setting immediately after its TCP connect. The
   bounded input queues add no batching timer: workers send dequeued input
   immediately. These transport settings remove client-side waiting but cannot
   remove the network round trip required for a remote PTY or Telnet server to
   echo input. Interactive SSH PTY
   requests also enable `OPOST` and `ONLCR`, so ordinary remote line feeds
   return to column zero instead of accumulating a column offset in the local
   terminal model. The SSH PTY advertises `xterm-256color` and requests
   `COLORTERM=truecolor` through the channel environment. OpenSSH servers must
   explicitly allow that variable with `AcceptEnv`; rejecting it does not fail
   the shell request.
7. A local terminal tab instead owns one `portable-pty` worker thread. That
   worker owns its child, reader, writer, resize state, bounded command/event
   queues, cancellation flag, child-killer handle, and every thread join for
   the tab lifetime. Shutdown sets cancellation, wakes the worker, force-stops
   the isolated Unix PTY process group or platform child, closes PTY resources,
   and waits asynchronously until the worker is joinable. Repeated requests for
   the already applied row/column size are discarded before calling the platform
   PTY resize operation. A full event queue is cancellation-aware and cannot
   strand the reader. Worker shutdown has a fixed timeout and never waits forever;
   the controller retains its child-killer fallback until worker cleanup clears it.
   Before the child starts, the local PTY sets `TERM=xterm-256color` and
   `COLORTERM=truecolor`. On Unix, immediately after native PTY creation and before the shell starts,
   AxSSH enables `OPOST | ONLCR` in the PTY line discipline. Ordinary child
   `LF` output therefore reaches the terminal as `CRLF`; applications that
   deliberately switch their terminal to raw output remain responsible for
   their own control bytes.
   Shell startup is platform-specific: when `SHELL` is unavailable, macOS
   defaults to `/bin/zsh`; macOS `zsh` receives `-l`, so zsh loads
   its normal system/user login and interactive files; Linux and other Unix
   shells keep their normal interactive startup mode without a forced login
   flag. Before the child starts, an effective `C` or empty Unix locale is
   normalized to a platform UTF-8 locale (`en_US.UTF-8` on macOS,
   `C.UTF-8` elsewhere); an existing UTF-8 locale is preserved. Windows
   `cmd.exe`/PowerShell receive no profile override and retain
   their native startup behavior. For macOS `zsh`, AxSSH also checks the
   standard Homebrew prefixes for an executable `bin/brew` and prepends only
   their existing `bin`/`sbin` directories to that child PTY's `PATH`. Missing
   prefixes leave the inherited path unchanged; AxSSH never invokes
   `brew shellenv` itself or modifies user shell startup files.
8. Each tab that renders a terminal owns one bounded `TerminalModel`. An
   SFTP-only tab deliberately keeps this model absent because it never renders
   terminal cells; its browser state remains independent. `alacritty_terminal`
   owns the rows, cell styles, cursor, scrollback, wide characters, and
   application cursor mode. Terminal-generated protocol responses, including
   cursor-position reports required by Windows ConPTY startup, color queries,
   and text-area-size queries, are collected in a bounded private queue and
   written back only through that Tab's current transport worker. They do not
   enter Slint, persistence, or logs. The unused historical terminal parser copy
   has been removed.
   `TerminalModel` delegates height and width changes to the locked
   `alacritty_terminal::Term::resize`:
   growth restores only actual scrollback rows above the viewport. A detached
   main-screen viewport also restores its bounded display offset after resize;
   Follow and alternate-screen views retain their existing bottom/alternate
   semantics. When history
   is exhausted, existing primary-screen content remains top-aligned and newly
   exposed blank rows stay below it; the model must not scroll content down or
   synthesize blank history to force the cursor to the new bottom edge. Shrinks,
   alternate screens, an active scroll region, a non-bottom cursor, and a user
   viewing scrollback use the terminal grid's resize path. The vendored Alacritty
   patch maps the cursor across soft wraps by counting source cells. A
   right-edge placeholder for a wide character occupies a display cell only.
   Transport output reaches
   the model unchanged: a bare `LF` advances the row without resetting the
   column, and reflow preserves that resulting state. AxSSH does not rewrite
   terminal output in its renderer or presentation path.
   `TerminalSnapshot`
   contains styled visible rows and cursor/mouse metadata only; it does not
   duplicate a flattened text copy. Output for inactive tabs stays in Rust
   state; each visible pane contributes only its bounded cell snapshot across
   the Slint event loop. UI updates use
   `slint::invoke_from_event_loop` and `Weak<AppWindow>` so shutdown does not
   keep a window alive. DEC cursor visibility (`CSI ?25l` and `CSI ?25h`)
   changes the model's cursor visibility immediately, separately from the
   application's bounded redraw coalescing described above. Synchronized output
   (`CSI ?2026h` and `CSI ?2026l`) is the only terminal-controlled presentation
   transaction: the parser keeps consuming output while the last published bounded frame remains
   visible until the standard end sequence or the upstream synchronization
   deadline flushes it; without a prior frame, it publishes no partial frame.
   This neither buffers unbounded output nor changes
   soft-wrap/reflow, mouse-reporting, worker, or SSH transport semantics.
   Snapshots preserve the protocol cursor shape and blink request, plus hidden
   text and each supported SGR underline style and color, so Slint does not replace them
   with a fixed block cursor or local alignment heuristic. Blank-run compaction
   preserves inverse spaces: SGR 7 swaps their foreground into a visible
   background, including when a TUI uses that cell as its own cursor while
   hiding the protocol cursor. SGR 21 uses the existing double underline style
   and preserves bold. LNM (`CSI 20 h/l`) controls LF, VT, FF and the Return
   key. IND keeps its column. DEC private mode 1048 saves or restores the cursor
   on the current screen. Mode 1049 switches screens. Modes 47/1047 switch without
   saving the cursor; 47 retains the alternate contents, while 1047 clears them
   on exit. SGR 5/6/25 carry per-cell slow/rapid/steady text attributes through
   the owned snapshot and render DTOs. Visible blinking rows use a local 250 ms
   four-step Slint timer: slow text changes every 500 ms and rapid text every
   250 ms. Backgrounds, cell geometry, selection, source text and Rust models
   stay stable. Blinking pauses with text visible during local selection,
   loss of terminal input focus or disconnection; cursor blinking is independent.
   DCH clamps its count to the cells at/right of the cursor. CPR uses the
   scrolling-region origin when DECOM is enabled. DECSC/1048 also preserve
   origin mode, autowrap and the active G0/G1 character set independently on
   each screen; 1049 restores the primary saved state on exit.
   XTSAVE (`CSI ? Pm s`) and XTRESTORE (`CSI ? Pm r`) keep one saved value per
   supported switch or mode group in the terminal model. VTE dispatches parameters
   in order, and the protocol handler reuses normal mode transitions. Modes
   47/1047/1049 share the active-buffer slot and restore with a contents-preserving
   switch. Mouse tracking and coordinate encoding each have their own shared slot.
   Mode 1048 uses the current screen's cursor slot. DECSTR preserves the mode slots
   and RIS clears them. A mode without a saved value is skipped. Synchronized
   output mode 2026 retains its separate processor lifecycle.
   `CSI ? 2 l` enters VT100's VT52 compatibility mode. VTE switches byte
   decoding at that sequence boundary and keeps the two-byte `ESC Y` address
   across chunks. `ESC Z` produces `ESC / Z` through the current transport's
   response queue. The grid uses full-page coordinates and temporarily sets
   aside ANSI margins, character sets and write attributes. The model encodes
   VT52 arrow and PF keys and suspends ANSI mouse, focus and bracketed-paste
   reporting. `ESC <` restores ANSI state on the same screen, while `ESC c`
   returns to ANSI through the full reset path. Page size follows the current pane
   or fixed-column mode. A resize resets saved ANSI margins to the full page.
   DECSCNM (`CSI ?5 h/l`) is a core display projection: default foreground/background
   and ANSI black/white pairs (0/7, 8/15) exchange without rewriting cells,
   source text, SGR inverse flags or the logical OSC palette. Other indexed
   and explicit RGB colors retain their identity. Snapshot canvas/cursor colors
   and existing rows refresh even without new text; changing the configured
   palette invalidates reversed default-color projections. OSC set/query
   continues to address logical colors, so its behavior is deliberately
   distinct from xterm's physical palette exchange during reverse video.
   DECSTR (`CSI ! p`, also zero/default parameter) resets the supported cursor,
   insert/origin/application-key modes, character sets, new-output SGR and
   full-page margins/disabled DECLRMM, and resets the active screen's saved cursor to home.
   It preserves the current cursor position, both buffers/history, custom tabs,
   title, logical palette, LNM, DECSCNM and mouse/focus/paste negotiation.
   Autowrap returns to AxSSH's initial enabled state, following xterm 411;
   the DEC table's no-autowrap setting is not the chosen compatibility target.
   DECLRMM (`CSI ?69 h/l`) enables/disables DECSLRM (`CSI Pl;Pr s`): disabling
   resets the horizontal margins to page edges. With mode 69 disabled, only
   default-parameter `CSI s` saves the cursor; nondefault or malformed parameters
   do not overwrite the save slot. The core combines horizontal and vertical
   margins for wrapping, index/reverse-index, scrolling and character/line edits.
   DECOM makes CUP/HPA/VPA and CPR relative to both margins; relative moves do
   not add origin offsets again. Narrow rectangular scrolling preserves side
   cells, does not create history and uses current background for exposed cells.
   A wide glyph split by insertion/deletion, ECH or a rectangle edge is cleared
   as a whole. Rectangular wraps remain physical rows for copy/reflow; EL/ED/ECH
   still erase physical
   lines/pages. Margins span buffer switches and reset to full page on resize,
   DECSTR and RIS. This adds no UI/persistence state or remote permissions.
   DECCOLM (`CSI ?3 h/l`) immediately selects a fixed 132/80-column page,
   clears the active page, homes the cursor and resets both margins/DECLRMM.
   Width changes truncate/extend both buffers without reflowing the erased page
   into history. Repeated requests still clear/home. DECSTR preserves the fixed
   width; RIS returns to the latest measured automatic layout. Mode 3 queries
   report the selected wide/narrow state, independently of automatic layout.
   This page-width policy does not resize the desktop window, change fonts or
   persist settings. `TerminalSnapshot.fixed_columns` drives horizontal scrolling
   and cursor reveal in both window types. The local IME proxy and pointer/selection
   coordinates share the scrolled grid; scrollbar space is reserved below complete
   rows. Layout updates change rows and cell metrics while fixed columns remain
   in force. The application queues the resulting size on the current worker before
   query replies and invalidates page selections even for repeated same-size resets.
   Exact measured advances survive width changes, so PTY pixels, pixel mouse
   coordinates and `CSI 14/16/18 t` agree; measured queries capture dimensions
   when parsed. The terminal parser reports the selected 1015 and 1016 modes at
   the point each DECRQM arrives. Mode 1016
   uses physical pixels when SGR mouse mode is also selected.
   DEC `ESC #6` selects a double-width single-height row; `ESC #3/#4` select
   independent double-height top/bottom rows, and `ESC #5` restores normal size.
   A size change affects only the current physical row, halves its logical column
   capacity, clears content beyond that capacity, and clamps cursor/edit/copy
   coordinates. Sized rows travel with scrollback and screen buffers but never
   reflow into neighboring rows. DECALN, RIS and DECCOLM reset row sizes; enabling
   DECLRMM resets the active page to normal rows, and row-size requests are ignored
   while DECLRMM is enabled. The UI scales and clips glyph/decorations per row and
   uses the same row width for cursor reveal, IME and pointer mapping.
   DECSCA (`CSI Ps " q`) sets protection for subsequently written cells: 1 protects,
   and default/0/2 makes them erasable. Protection is a core cell flag, distinct
   from visual SGR state; SGR 0 preserves it, DECSC/DECRC save and restore it, and
   DECSTR/RIS reset the write attribute. DECSED (`CSI ? Ps J`) and DECSEL
   (`CSI ? Ps K`) erase only unprotected characters for Ps 0/1/2, with the cursor
   included. They use each physical row's logical capacity regardless of scrolling
   margins, keep protected glyphs/styles/links and row dimensions, and never move
   visible rows into history. A touched wide glyph is retained or erased as a
   pair. Blank inserted/erased cells are unprotected and use the current background.
   Ordinary ED/EL/ECH still erase protected cells. Protection travels with cells
   through edits, reflow, history and screen buffers; it adds no Slint or persistent
   state. Rectangular editing supports DECCRA, DECFRA, DECERA and DECSERA on
   the active page. VTE validates scalar parameters before dispatch. The grid
   applies the DECOM origin offset and clips each row to its logical width.
   Copy uses one temporary row and preserves overlapping source cells,
   including their styles, protection, combining marks and hyperlinks.
   Wide glyphs are handled as pairs. DECERA blanks cells with the current
   background. DECSERA retains their original rendition and skips protected
   glyphs. The cursor remains in place and destination row sizes are preserved.
   OSC 7 directory reports and OSC 133/633 command phases live in the terminal
   model. Written cells share a runtime context key through reflow, scrolling
   and grid edits. The model retains 2,048 contexts and 2,048 command exits.
   The application checks the actual SSH peer and saved destination before
   routing an explicit click to its SFTP companion. An absolute printed path
   can use the same location flow when there is no OSC 7 directory report.
   A one-shot location is bound to the destination and directory request,
   then resolved against the
   returned entries. Progress from OSC 9;4 feeds runtime tab summaries.
   Replacing the input connection clears shell metadata and partial input sequences.
   Terminal-local `OSC 4`, `OSC 10`, `OSC 11`, and `OSC 12` queries resolve
   against the palette in effect at dispatch. Replies echo the sequence's BEL
   or ST terminator. `CSI 14 t`
   reports the physical extent of the text grid and `CSI 16 t` reports the rounded
   physical cell height and width; both are deferred within a shared bound until
   layout metrics are known. The grid extent multiplies fractional physical cell
   dimensions by the row and column counts before rounding, and the same extent
   bounds SGR pixel mouse reports and feeds local/SSH PTY resize. Window-operation
   queries `CSI 13 t`, `CSI 15 t`, and `CSI 19 t` remain unanswered because this model does not own window position
   or full-screen geometry, and it never substitutes text-area dimensions for those
   values. Protocol callbacks share an ordered, 16-event queue. Overflow is logged
   and excess responses may be dropped. The local VTE 0.15.0 patch discards
   canceled OSC strings and strings beyond 96 KiB of payload or 16 parameters.
   It waits for the complete BEL or seven-bit ST terminator before dispatch.
   `OSC 0` and `OSC 2` update only the runtime
   Terminal Tab title; `CSI 22 t` and `CSI 23 t` save and restore the title
   stack, and an empty title is valid. Dynamic titles are never persisted to
   profiles or workspaces. `BEL` produces a short-lived visual hint. `OSC 8`
   hyperlinks are bounded to a 2 KiB URI and an optional 256-byte ID before
   entering the grid. The modifier-key highlight groups visible cells with
   the same ID and URI, up to 128 spans. An omitted ID is unique to each
   opening sequence. Activation requires a left click with the platform primary
   modifier. File links carry a
   runtime scope that expires on reconnect and workspace restore. `OSC 22`
   carries a single requested mouse pointer shape per screen in the normal
   terminal snapshot. A pointer-only update leaves the rendered rows intact.
   Slint applies it inside the grid and gives link hover and local selection
   their own pointer shapes. RIS and input-stream replacement clear both
   screens' requests. `OSC 52`
   clipboard access is an explicit opt-in under **Settings > Terminal**. When
   enabled, the terminal accepts the single `c` target or its empty-target alias
   with a 64 KiB decoded-text bound. Malformed payloads are ignored. A remote
   read of that same default clipboard creates a
   tab-local confirmation notice; Allow reads only the default clipboard and
   sends the bounded formatter response to the current worker, while Deny,
   timeout (20 seconds), disconnect, retry, or tab close invalidates it.
   The bounded event is consumed by the terminal monitor and dispatched to Slint's
   UI thread, so worker tasks never call platform clipboard APIs and clipboard
   contents are never logged or persisted. The remaining terminal protocol
   boundary is intentional: tertiary device attributes, DSR queries other than
   status/cursor (`5`/`6`), and window-position/full-screen queries (`CSI 13 t`,
   `CSI 15 t`, and `CSI 19 t`) remain unanswered when AxSSH does not own the
   corresponding device or geometry. OSC 52
   selection targets remain disabled even when default-clipboard access is
   enabled.
   OSC 9, 99 and 777 produce bounded text notifications. The application
   rechecks the connection and the default-off permission before delivering a
   notice through the desktop service. It limits delivery per tab and for
   the application as a whole. OSC 9;4 continues to update tab progress.
   OSC 66 carries single-row sizing from grid cells through the styled runs
   to Slint. OSC 1337 decodes bounded PNG/JPEG data on the terminal output
   path. Editing and scrolling move or erase the image tiles with the cells.
   Slint consumes bounded visible spans and their shared pixels.
   VTE frames in-band Kitty APC, Sixel DCS and tmux DCS strings. The terminal
   model owns per-screen image IDs, placement IDs and raster budgets. Direct
   placements use cell references that scroll with the grid. Virtual
   placements resolve visible Unicode placeholders. The output monitor
   decodes pixels, sends queries through the same worker and schedules
   presentation under the existing synchronized-output hold. Slint uses
   shared row spans and composites Kitty/Sixel above text. Only graphics
   APC packets are accepted from tmux wrappers, and neither protocol can
   access a local file or shared memory. A replaced stream or RIS invalidates
   pending transfers and graphics state.
   OSC 5113 receives a single regular file after a tab-local confirmation.
   The parser assembles payloads in memory. The application checks the
   connection and offer token before publishing a temporary file in the local
   Downloads directory with no replacement. OSC 5522 reuses the existing
   clipboard setting, tab-local read confirmation and generation checks for
   plain text and HTML. MIME discovery returns the available types.
   Input-stream replacement clears incomplete OSC transactions.
   The small-screen window floor is `520x360`; terminal layout, persisted
   default sizes, and the model use the same non-zero `10x3` grid floor. The
   Rust `terminal_dimensions` module is the source for the model, settings,
   and backend maximums; Slint keeps a compile-time mirror for layout because
   it cannot import Rust constants. PTY and worker entry points retain their
   separate non-zero `1x1` minimum while sharing the same `300x100` maximum.
   This permits a compact window without ever issuing an invalid PTY resize. Users
   can collapse the existing session sidebar to reserve additional terminal
   columns on narrow displays.
   `TerminalPane` coalesces changes to its measured grid, configured font
   metrics, terminal-tab identity, and connection state until the next
   UI turn, then requests one final PTY size. Its initialization also schedules
   that same coalesced update and waits two frames before sending it, so an
   already-connected pane reaches its settled initial grid without allowing a
   transient minimum size to resize the model first. This keeps
   a Settings font change and a later return to a connected terminal on the
   same current-grid path as a window resize. Its column count is
   `floor(grid-content-width / cell-width)`,
   clamped to the shared 10–300 limit. `grid-content-width` is the horizontally
   stretched `grid-clip` content item of the pane's `VerticalLayout`, after that
   layout's left and right padding; it is not the outer window, Tab, or normalized
   `PaneTree` width. This keeps every split and detached pane's measurement local
   to its actual drawable terminal area.
   After the same coalesced layout pass, `TerminalPane` emits a bounded
   `terminal-geometry` callback carrying pane/grid coordinates, measured cell
   size, and the resulting columns/rows. `WorkspaceShell` forwards it with the
   same main-window or detached offsets used by presentation geometry. The Rust
   bridge compares the Slint physical window size with the Winit inner size and
   logs only changed signatures under `ax_ssh::diagnostics`; right/bottom gaps
   and fractional cell remainders make a blank strip distinguishable from
   normal cell rounding. This diagnostic payload contains no terminal text,
   host/path, profile label, or credential.
   The measured dimensions then travel only through the UUID-directed
   `resize-terminal` callback to `AppState`, its worker, and the next bounded
   terminal snapshot; neither the worker nor the router derives UI cell geometry.
   The vertical row count rounds down to complete rows. The grid begins at the
   pane's top edge; fractional height and height beyond the maximum row count
   remain below the final row. Only a pane below the three-row floor clips older
   top rows. The same local origin is
   applied to grid cells, cursor/IME preedit, and pointer row mapping, and that
   complete row count is sent through the existing PTY resize request.
   `AppState::resize_terminal_with_metrics(tab_id, ...)` is the single
   application entry for a UI grid change: it carries the character grid and
   measured fractional physical cell dimensions, requests the specified visible
   pane's existing worker resize first, and then immediately resizes that Tab's local
   `TerminalModel`. Local and SSH workers receive both character and physical
   PTY dimensions; Telnet sends NAWS only after the peer accepts that option.
   Serial has no remote terminal-size contract, so its worker request is a no-op
   and the same entry changes only the local model. After any accepted UI
   resize, the application schedules a visible-pane refresh. When
   that UI task executes, it copies the current snapshot from `AppState` rather
   than applying a snapshot captured by an earlier worker event. Therefore an
   already queued Output update cannot restore an older grid while the user is
   still dragging the window. The worker's later `Resized` acknowledgement
   remains transport confirmation only.
   Geometry publication does not require a connected transport. A restored
   `10x3` history model reflows to the measured pane size during connection or
   authentication, including when no worker exists yet. If a worker exists,
   the same bounded resize path carries the latest dimensions; keyboard and
   IME input still require a completed connection. A scale-factor or font-metric
   change can update physical dimensions even when the character grid is unchanged.
   SSH and Telnet output crosses the worker boundary in bounded 16 KiB batches.
   A one-shot 16 ms flush is armed only after the output buffer becomes non-empty,
   so an idle connection has no recurring output timer. The first SSH output
   observed after terminal input flushes the current batch immediately, reducing
   interactive echo rendering delay without local prediction or duplicate echo;
   sustained unrelated output retains batching. A Local PTY owner normally blocks
   on its bounded command channel and checks child exit once per second as a
   fallback. PTY reader closure wakes it immediately and enables at most one second
   of 25 ms exit rechecks; input, resize, and shutdown use the same event-driven
   wake path.
   Local, Serial, SSH, and Telnet monitors parse every worker event and return
   terminal protocol responses immediately. Only their UI publication is
   coalesced by the focused adaptive, configured visible-unfocused FPS, or hidden
   policy described above. Errors, disconnect, shutdown, and worker cleanup never
   wait for a presentation deadline.
9. On macOS, the main window keeps the standard traffic-light controls, hides
   the native title text, and extends Slint content into a transparent native
   title bar. The Winit attributes hook applies these settings when the main
   adapter is created, before the native window can appear. Its one-use scope
   is cleared even if component construction fails; detached windows and popups
   retain their own title bars. All renderer selection and fallback paths use
   the same hook. Native view setup, detached title-bar actions, application
   icon/menu setup, and placement restoration run at the first actual native
   window event, before geometry capture, without a fixed startup timer.
   The workspace Tab strip occupies that title-bar row with a fixed
   80px leading clearance for the traffic lights, independent of sidebar width.
   A separate 36px trailing gap remains immediately before the terminal split
   controls.
   The sidebar and its collapse control start below the title-bar row.
   One bottom separator spans the full main-window title-bar row, including
   the traffic-light clearance; other platforms keep the separator to the
   right of the sidebar.
   On Windows and Linux, the main-window title-bar row begins at the sidebar's
   right edge, below the application menu titlebar. The Tab row owns only Tab
   selection and reorder gestures; its uncovered space never starts a window
   move.
   AppKit's automatic client-area title-bar dragging is disabled on the main
   Winit content view. Slint hit areas in the traffic-light clearance, behind
   the Tabs, and before the terminal split controls explicitly start Winit's
   native window drag on a left press. These use the live Theme row geometry
   in Slint logical coordinates; no AppKit point rectangle reclassifies a
   captured gesture as the pointer moves. Tabs and title-bar buttons keep their
   own click and reorder gestures. macOS detached windows retain their native title bar;
   Windows/Linux detached windows use the compact frameless Return/control row.
10. Platform-menu Settings and About intents open one singleton Settings
    workbench tab at General or About respectively. It remains in the visible
    workspace-tab model alongside running SSH and local-terminal tabs, so
    activating Settings never removes the route back to a live terminal. If
    the Settings shortcut is used while that tab already exists, the existing
    tab is activated instead of creating another Settings instance. Its
    draft previews in the current application immediately, while the Close
    action persists that candidate before removing only the singleton tab; it
    never affects a terminal worker. The coalesced preview crosses the
    application boundary only to update in-memory settings and visual state;
    the close transaction performs the resource loading and persistence.
    About presents the product-purpose description, the package version and
    build revision as read-only UI metadata, identifies the application license
    as `GPL-3.0-only`, and embeds Slint's standard `AboutSlint` attribution
    component. Its support actions cross the existing AppWindow callback only:
    Report a bug opens the AxSSH issue tracker, Open log folder opens the
    process-owned rolling-log directory, and Copy diagnostics places only
    version, revision, OS, architecture, and build profile on the clipboard.
    None of these actions uploads data or exposes configuration, host, path, or
    credential fields to Slint.
   The session sidebar does not duplicate Settings
   or About. It spans the workspace height below the platform window chrome.
   On macOS, the title-bar Tab strip keeps its fixed leading clearance as
   the sidebar expands or collapses; on Windows/Linux it begins at the
   sidebar's right edge below the application menu titlebar.
   Its `+` is pinned to the outer right edge and opens a Slint-local picker containing a
   masked, read-only snapshot of every saved connection profile. `ConnectableSessionRow`
   also carries the bounded canonical platform ID; the application shares profile
   icon resolution with the sidebar (manual choice, valid cache, runtime release,
   generic fallback). `ConnectionPicker` renders a 20px `SidebarPlatformGlyph` beside
   each name/endpoint pair using the sidebar's shared size token and existing theme
   option, without discovery or filesystem access. Selection routes only
   the profile UUID through the existing connection callback. File > New
   Server, its configurable `Cmd+N`/`Ctrl+N` shortcut, and the sidebar
   blank-area context menu remain distinct session-editor actions. File also
   owns clipboard import and selected-object export, with configurable
   `Cmd/Ctrl+Shift+I` and `Cmd/Ctrl+Shift+E` defaults respectively.
11. Every `AppWindow` declares one unconditional Slint `MenuBar`, including
    detached windows. The backend switches the macOS screen menu on window
    activation and delivers each native menu event to its owning window. Generated
    menu shortcuts also provide Slint's normal fallback before focused-widget
    dispatch; no parallel global keyboard listener is installed. Menu callbacks
    and the terminal's local key handler consume an action once. The menu is
    visible in the macOS screen menu and hidden on Windows/Linux, where
    `DesktopMenuTitlebar` renders File/Edit/View/Pane/Window/Help across the
    top of the frameless client window. Each top-level button opens a themed
    `FlatActionMenu` popup; both menu surfaces call the same `execute-menu-command`
    function, so dynamic enabled states and actions keep one application
    route. The six-pixel winit resize border, a menu-titlebar blank-area
    `TouchArea`, and minimize/maximize/close controls replace native frame
    interactions. A left press in that blank area routes through AppWindow to
    `drag_window()` for the current main or detached Winit window; menus,
    Return, and window controls keep their own actions.
    Window controls use fixed, centered vector paths rather than font glyphs;
    maximized state selects the overlapping-window restore icon. Shared Theme
    tokens reserve each control's full hit area. Tooltips, keyboard focus,
    Enter/Space, and the accessibility default action expose the same command.
    Detached Windows/Linux windows show a Return control instead of the main
    business menus; their close control still invokes Slint's normal
    close-requested route and merges the workspace. The AppWindow boundary adds
    the header height to terminal presentation coordinates and exported SFTP
    drop regions, and removes it from native drop hit testing. On macOS,
    `crates/axssh-app/src/app/macos_window.rs` reuses the backend-created standard application
    menu, binds its existing About item to the internal page when that item is
    present, and installs `Settings...` independently of About. Its key
    equivalent follows the live configurable Settings shortcut rather than a
    hard-coded label.
    The AppKit target is main-thread-only, captures
    only `Weak<AppWindow>`, and is retained by each menu item's represented
    object because AppKit target references are weak. Configured strings are
    converted in one application-boundary parser to `slint::Keys`; on Apple,
    persisted `Cmd` maps to Slint `Control`, while physical `Ctrl` maps to Slint
    `Meta`. Muda therefore renders and activates native accelerators instead of
    appending shortcut text to titles. Edit exposes terminal-only **Copy**,
    **Paste**, and **Select All** commands and removes the permanently disabled
    Undo placeholder. Copy/Paste reuse their configurable terminal shortcuts;
    Select All is fixed to `Cmd+A` on macOS and `Ctrl+Shift+A` on Windows/Linux,
    preserving plain terminal `Ctrl+A`, `Ctrl+C`, and `Ctrl+V` on those platforms.
    The commands are disabled outside a Terminal Tab, so ordinary non-secret
    text fields retain native Copy, Cut, Paste, and Select All shortcuts and
    themed context menus; secret fields expose paste but remain non-copyable. No generic
    text-focus bridge, Cut, or Undo command is
    introduced. **Previous Tab** and **Next Tab** use the
    same parser for fixed `Cmd+Shift+[` / `Cmd+Shift+]` accelerators on macOS
    and `Ctrl+Shift+[` / `Ctrl+Shift+]` on Windows/Linux. They are enabled only
    with more than one Tab and share the shortcut-recording/security gate. The
    macOS close-tab item and the cross-platform fixed **Switch SSH/SFTP Tab**
    item intentionally have no dynamic active-tab menu properties. Their
    application callbacks resolve the active runtime Tab only when invoked.
    Terminal Edit, previous/next Tab, move, and close enablement consume small
    Rust-published menu-state booleans for the active Terminal surface, multiple
    Tabs, and active Tab presence. Those booleans are only written when the
    underlying workspace snapshot state changes, so terminal output, notices,
    status refreshes, and replacement of the workspace Tab model do not rebuild
    an already-open native menu. Shortcut/security-state changes and real
    menu-relevant workspace changes still let the existing AppKit bridge
    idempotently rebind the current Settings/About items. Rebinding scans the current native menu
    tree for the application submenu and About title, accepts the platform's
    ellipsis spelling for Settings, and retries briefly when AppKit has not
    published the rebuilt menu yet. Transient lookup failures remain silent
    within the bounded retry budget; only exhaustion emits one warning with
    the total attempt count.
    Background windows do not rebind the active AppKit menu. Reactivating a
    window schedules Settings/About binding after the backend's menu switch.
    These application pages always open in the main window, including commands
    from a detached window; both source and main-window modal guards must allow
    the action. The main window is restored from minimization and focused after
    a detached-window application command. Detached windows disable main-only
    File/View/Help actions and New Local Shell; terminal Edit, companion switching,
    local previous/next Tab, Return and Close retain their window route. Fixed Tab
    accelerators are initialized with the shared per-window settings mapping.
    Main startup, detached restore and manual detach all register the same native
    input hook after showing the window, preserving modifier snapshots, focus
    cleanup, native file-drop routing and terminal Control-key handling.
    Windows/Linux retain dynamic close-tab state, keep Settings in Edit, and
    keep About in Help. File, View, Pane, Window, and Help reuse existing
    new-session, sidebar, local-shell, close-tab, clipboard-transfer, and
    shortcut intents. Import always invokes the automatic bounded transfer path.
    Export asks `SessionNavigation` for the currently selected persisted
    Group/server object and reports a fixed status when no valid selection exists.
    Menu activation logs a fixed action ID; Slint's `MenuItem.activated` callback
    does not expose whether activation came from a pointer or accelerator.
12. The session navigator owns the Slint-local sidebar expanded/collapsed state,
    each Group's disclosure state, and the current selected kind/ID/group name.
    Expanded and compact rows consume the same local selection identity, so
    selection remains visible across sidebar-mode changes while hover and focus
    remain separate transient states. Selection is not serialized, copied into
    `AppState`, logged with target values, or sent to any transport. Rust supplies a search-filtered, read-only
    `SessionGroupRow` snapshot with a nested bounded profile model; it does not
    retain an expanded-group set or receive a group-toggle callback.
    Both modes use one persistent `SessionNavigationGroup` per Group in a shared
    list. Click or Enter/Space changes that Group's single disclosure state;
    toggling the sidebar only replaces the Group's inner layout, so it preserves
    expanded and collapsed Groups. Groups start collapsed in either mode; a
    nonempty search opens matching Groups, and later sidebar toggles retain any
    manual disclosure changes until the next search change. Clicking a Group
    focuses its row before toggling, so Enter/Space continues to control it.
    When release
    information arrives, the outer model reuses rows with matching group identities
    to preserve their disclosure state. Persisted group names belong to
    `SessionStore`, so empty groups survive restart. The expanded view renders
    the sidebar toggle, Local Shell card, bounded connection search input, and
    collapsible groups with single-line server children. Search matches group
    names, server names, and connection details. Groups show a folder icon, name,
    count, and disclosure chevron. Both sidebar modes use `SidebarGroupGlyph`:
    the same 20px folder, 8px gap and 7px trailing chevron, pointing down when
    expanded and right when collapsed. The compact rail centers the complete
    folder/chevron pair within its card. The expanded view has no leading
    chevron slot; its derived 25px server inset aligns child names with the group name.
    Servers show a platform icon, name, and masked
    inline endpoint; full non-secret details remain available in tooltips.
    The collapsed sidebar always uses the 52px icon rail: groups show a folder
    icon and disclosure indicator; servers show Linux distribution, Windows, or macOS icons
    derived from release information, with a generic server icon for unknown or
    undetected systems. Names and connection details remain in tooltips and
    accessible labels. The application maps Local terminal sources to
    `std::env::consts::OS` for both the sidebar entry and main/detached tabs;
    unsupported host systems retain the terminal glyph. Runtime titles and
    selected shell names do not determine platform identity. On Linux, one startup
    blocking worker reads at most 8 KiB from `/etc/os-release` (with
    `/usr/lib/os-release` fallback), caches the canonical platform ID and refreshes
    Local Shell's sidebar entry and all routed tabs through UI dispatch. On
    macOS, the same startup worker reads the product version from
    `kern.osproductversion` into a bounded buffer. Local Linux mapping uses
    `ID` and does not inherit an `ID_LIKE` parent icon. Known distribution
    names/editions in remote release labels select their own artwork; known Linux
    without a recognized dedicated mark uses Tux.
    AxSSH uses local `VERSION_ID` or the cached/remote release label to choose
    artwork for openSUSE Leap, openSUSE Tumbleweed and Ubuntu Studio. The SSH
    release parser preserves a numeric `VERSION_ID` when `PRETTY_NAME` equals
    the unversioned product name. The app owns the artwork cutovers (Leap 15.6,
    Tumbleweed snapshot 20241024 and Ubuntu Studio 22.04) and uses current artwork
    when the version is unavailable.
    `assets/os-icons/catalog.json` owns canonical IDs, display names, aliases and
    icon paths for the three families, 116 Linux entries and 12 Windows version/
    generation choices, plus ten macOS release icons. macOS automatic mode
    maps the local or authenticated SSH product version to High Sierra, Mojave,
    Catalina, Big Sur, Monterey, Ventura, Sonoma, Sequoia, Tahoe or Golden Gate.
    Unknown versions and Darwin kernel-only labels use the generic macOS icon.
    Explicit Windows product names select XP, Vista, 7, 8,
    8.1, 10, 11 or Server; older Server 2003/2008 names select the classic flag.
    Within each artwork generation, products share a symbol and retain their
    release labels. Unknown versions and undetected local Windows use the generic
    mark; kernel `10.0` alone never selects a desktop version. Linux/WSL identity
    takes priority. Old automatic Windows, macOS and versioned Linux caches are refined from their stored
    release in sidebar, tabs, focused-session summaries and editor previews;
    manual choices still win and the stored detection is unchanged. The offline
    `scripts/generate_system_icons.py` generates private Rust recognition constants,
    a domain choice table used by config validation and the bounded searchable picker,
    `SystemPlatformIcon` shared by sidebar/tabs, and bilingual name indexes;
    `--check` validates resource existence, alias uniqueness and generated consistency.
    The runtime never reads this catalog. Original artwork and attribution remain
    unchanged. Tab model comparisons include release
    and platform fields so information arriving after Connected updates existing
    rows without replacing their model.
    System icons, including Local Shell's, retain their source colors by default.
    Schema version 34 adds
    the default-disabled `settings.appearance.system_icons_follow_theme` option,
    editable only in the configuration file. Config owns the boolean; the
    application maps it to a read-only Theme property controlling sidebar and
    titlebar Image `colorize`. Transparent colorization preserves source colors;
    enabling the option uses the current text/accent color. Settings preview/save
    carries this hidden value from current AppState. Folder, terminal, and generic
    server UI symbols continue to use theme colors.
    Schema version 35 adds optional `system_icon_override` and `detected_system`
    profile metadata plus `settings.appearance.local_shell_icon_override`.
    Manual choices precede valid detection caches, runtime release mapping, and
    generic glyphs. Unknown/invalid optional values fall back without preventing
    profile loading. Successful discovery stores at most 96 release characters
    and a canonical bundled ID; failed probes remain uncached. Cache identity includes
    host, port, username, and host-key fingerprint. A per-profile probe lease rejects
    stale attempts and coalesces SSH/SFTP discovery. Successful caches survive closing
    tabs and restart. The editor's explicit reset clears cached and in-flight metadata
    only on a successful save; the next automatic connection probes again. Destination
    edits invalidate detection while preserving manual choices. Profile deletion
    removes transient metadata; exports omit detected data and preserve manual IDs.
    Local Shell selection saves independently and immediately; Settings preview/save
    preserves it. `SystemIconPicker` keeps a fixed 32px control with a centered 20px
    glyph, display name and chevron. Its separate 360px `PopupWindow` contains search,
    Automatic, and a virtualized six-row list with current-choice marks. Opening it
    does not change the form or Settings row height. Settings aligns the popup's
    trailing edge; the editor anchors it beneath the compact control. Popup `is-open`
    owns expansion feedback; outside-click dismissal and Escape do not select, and
    explicit dismissal/selection restores control focus. The pure `system-icon-choice`
    callback resolves a canonical ID or alias to one bounded display DTO from the
    bundled domain catalog, independently of substring search results; it performs no I/O.
    The application `system-icon-choices` callback applies a shared presentation
    order: a fixed common-system shortlist, then case-insensitive display names
    and canonical IDs as a deterministic tie-breaker. Filtered results retain
    that order; Slint keeps Automatic above them. The generated domain catalog
    and persisted IDs are unchanged.
    Slint owns picker drafts and gestures; config exposes bounded choices
    without generated UI types, network handles, credentials, or artwork paths.
    The legacy group-label-length field remains readable and writable for storage
    compatibility but no longer controls rail width or icons; Settings removes
    its obsolete text-badge picker.
    A separate, focusable sidebar toggle row is the only action that expands or
    collapses the sidebar. In the expanded sidebar it appears above the Local
    Shell row, while the collapsed rail keeps the toggle at the top and Local
    Shell below it. The toggle and Local Shell action use separate rows and
    hit targets in both modes.
    Custom group rows are keyboard focusable and use Enter/Space for the same
    local disclosure action as a click; this never changes the sidebar state. Themed
    row context menus create servers in a group, copy or duplicate a group,
    rename or delete it, and connect, copy-address, copy-config, duplicate,
    edit, or delete a server. Ungrouped exposes only its add-server action.
    Right-clicking blank list space creates an empty group or an Ungrouped
    server. Clipboard import/export remain File-menu commands.
    `SessionActionMenu` maps
    these four menu shapes to flat
    `ActionMenuItem` lists. `FlatActionMenu` composes theme-owned
    `PopupWindow` surfaces, emits leaf action IDs and bounded submenu row indices,
    and exposes `show-at(Point)` so
    the same action list can also back a button-triggered dropdown. Group/server
    copy and File-menu export use a versioned JSON envelope bounded to 256 KiB and 128
    profiles. Exported identities, credential references, and host-key
    fingerprints are removed. Import always creates new UUIDs, resolves
    name/group collisions, validates bounded profile fields, and removes
    credential/trust fields again before the candidate `SessionStore` is saved.
    Group Duplicate follows the existing server Duplicate contract: it creates
    new profile IDs and removes remembered-password references while preserving
    trust for the unchanged endpoint. Deleting a group moves its profiles to
    Ungrouped; deleting
    a profile removes only its persisted definition and credential. The
    collapsed rail and expanded rows use the same 20px icon box for Group folders,
    servers, and Local Shell; indentation, disclosure arrows and spacing express
    hierarchy. Tab icons retain their 16px box. The Settings Tab uses the bundled
    outline gear shared with SFTP through `Theme.workspace-settings-icon`, tinted
    with the active or inactive Tab foreground. Its shape is independent of system
    fonts and emoji presentation. The application
    formatter masks usernames and IPv4 middle octets before data enters the
    Slint model. Static geometry is in `crates/axssh-app/ui/theme.slint`; the persisted
    single-character mask setting is owned by `WorkspaceSettings`.

## Multi-window workspace transfer

The inline action on each SSH Terminal/SFTP Tab and the Window menu can detach
that workspace into a second native Slint window. A detached window retains the
active connection title as system window metadata. On macOS, it displays that
title in a transparent native title bar over the active client surface:
Terminal background for a Terminal view and application background for SFTP.
The native title bar also shows the connection's 16px system icon after the
traffic-light controls. Windows/Linux show the same icon and connection name
in their frameless control row. `WindowView.active_session` carries one existing
Tab summary for the focused pane, including hidden split panes, rather than
using the root Tab's identity. The view maps this through the same manual/cache/
local/release priority as the Tab strip and publishes only an icon ID and release.
Slint reuses the sidebar platform glyph and `SystemPlatformIcon`; unknown systems
use a generic server glyph, with a bundled monochrome SVG for native rendering.
macOS consumes the bundled image source, encodes an aspect-preserving raster of
at most 64x64 pixels, and retains one
`NSImageView` and source cache under the native title-bar view. Full workspace
refreshes update identity; terminal-only output does not rasterize icons.
Theme preview/save also refreshes native template tint using the existing
`system_icons_follow_theme` value. Original colors remain the default. Native
window destruction releases the image view and cache; no server discovery,
credentials, represented file URL, or application icon is involved.
Its macOS icon-only return button consumes the same bundled overlapping-window
SVG as the Slint Tab action; move and return reverse the foreground window.
Theme supplies the 14px transfer icon, 16px split icons, 26px button width, 4px
spacing, and muted foreground color. Native button height fits the title bar
up to 26px so the icons stay centered. AppKit decodes bounded rasters once when
installing borderless buttons and assigns the matching logical image sizes;
it does not select SF Symbols or a system image fallback. Windows/Linux
provide the shared Return SVG in the frameless control row. The client content contains only the active
`TerminalPaneGroup` or `SftpPane`: it has no Tab strip, session sidebar, saved-
connection picker, Settings, session editor, or client menu. `AppState` remains
the sole owner of the Tab
runtime objects, terminal models, pending trust/authentication phases, and
transport workers. The `WorkspaceTransfer` payload contains only the source
window ID, terminal-pane UUIDs with their SSH/SFTP companions, and the active
Tab UUID; it never
contains a Slint component, russh handle, Tokio receiver, terminal buffer, or
secret.
Theme preview and save propagate the existing `AppSettings` value to each live
detached UI, then update its AppKit title-bar background from that UI's resolved
client surface color and action-icon tint. This appearance-only path keeps each window's local
Slint theme coherent without routing AppKit state through `AppState`.
Detached Terminal panes keep the same direct Copy/Paste/Select All keyboard
handling even though no client menu is added.
The main layout instantiates its `TerminalPaneGroup` only when the window is
not detached. Hiding that layout alone leaves terminal timers active, allowing
its narrower geometry (after subtracting the sidebar) to overwrite the visible
detached terminal's size for the same UUID. Each window therefore creates only
one terminal group for its active workspace, which owns size, focus, and
geometry callbacks. A numerical Slint regression checks the resize callbacks
through window resizing and sidebar changes without opening a native window.

`WindowRouter` maps each transferred Tab UUID to the current window's weak UI
handle. Refreshes publish a filtered Tab model and the snapshot for each route,
so late worker events can repaint the window that currently owns the workspace.
Within each route, it owns one volatile `PaneTree` per visible Terminal Tab.
The tree keeps a stable workspace Tab UUID plus at most eight terminal leaf
UUIDs, bounded split ratios, layout, and focus state. Only the stable workspace UUID is published in
the top-level Tab model; child pane sessions remain independent in `AppState`
but are filtered from the Tab strip. Closing that visible Terminal Tab closes
every terminal session in its tree, while an SFTP companion remains a separate
visible Tab. Detached return or close restores the same pane tree and focused
child to the main route without reconnecting or stopping workers.
Before the detached component is hidden and removed from the strong-handle map,
the application clears its Slint models (including terminal, SFTP, and transfer
rows), editor text, status/notice strings, and security prompt fields. The same
release path is used for every detached window during process shutdown.
Detached initialization leaves sidebar, connection-picker, Settings, session-editor,
and both font-option models empty because those surfaces are not present in the
detached component; only the active Terminal/SFTP models are populated by route
refreshes. Theme and selected font properties still propagate to detached windows,
but no duplicate Settings option list is retained there.
The inline and menu controls pass their selected Tab UUID directly to the Rust
route handler, which validates that it belongs to the invoking window and makes
it active before creating or returning the native window. Detaching and
returning only change this route map. Closing a detached window returns its
transfer to the main route and hides the native window; it does not disconnect
or re-authenticate SSH/SFTP. The paired Terminal/SFTP UUIDs move together,
while their two independent russh workers remain independent.

Every internal split publishes one divider overlay. Its idle hairline uses the
semantic divider color; hover, drag, and keyboard focus use the accent color
and a thicker stroke without changing the hit-area geometry. Mouse dragging,
matching arrow keys, Home/End, accessibility slider actions, and double-click
or Enter/Space reset are mapped to ratios between 0.1 and 0.9. Updating a ratio
reuses each pane's UUID-directed terminal resize path, so PTY/NAWS/local model
sizes follow the new geometry. Ratios remain while switching Tabs or moving the
tree through detach/return, but are intentionally reset after application
restart and never enter settings, workers, or transport state.
The divider keeps its local drag state through pointer release or cancellation,
then requests the currently focused terminal pane's input target: its IME proxy
when connected, or the non-text waiting scope while connecting.
Keyboard and accessibility divider actions retain their own focus.

The main workspace Tab toolbar places one fixed-size, keyboard-accessible pair
of vertical and horizontal split controls beside the saved-connection button.
They emit the active pane UUID with `split-right` or `split-down` through
the same `pane-command` callback as the keyboard route; Slint does not create a
worker, mutate the layout, or add another top-level Tab. On macOS, a detached
Terminal places the same image-only pair in its native title bar immediately
before the Return icon, while its client area remains a full-height pane
surface. Both paths use Theme's images from `crates/axssh-app/ui/icons/`; theme preview/save
updates native tint without re-encoding the icons. AppKit retains native button
keyboard, focus, and accessibility behavior. Each native action captures only a weak `AppWindow` and invokes the
same callback, so `WindowRouter` continues to validate the focused pane. Terminal panes also use `Alt+H/J/K/L` to focus the left/down/up/right
neighbor and `Alt+Shift+H/J/K/L` to create a fresh terminal session on that
side. A split of a local shell creates a new PTY; a split of SSH, Telnet, or
Serial repeats the normal profile connection flow. A split SSH child repeats
host-key and authentication handling and never inherits a one-time password or
private-key passphrase. SFTP is a standalone surface and cannot be a terminal
pane. The UI consumes these Alt combinations only after the router accepts the
command, so an unsupported direction or a full pane tree preserves ordinary
terminal Meta input.

## SSH security contract

`russh::client::Handler::check_server_key` is the trust boundary. The application
locks `russh 0.66.2` and explicitly enables the existing RSA, key encryption,
cipher, and key exchange support. The locked RSA 0.10.0 release fixes
`RUSTSEC-2023-0071`, so CI and Release audit the lockfile without exceptions.
The application
handles the `PublicKeyOrCertificate` callback by
accepting only the concrete `PublicKey` variant. Server certificates are
rejected because this profile/known_hosts contract does not implement
certificate-authority validation. Unknown and mismatched keys are rejected
before authentication. A rejected first-contact
handshake may expose its SHA-256 fingerprint to the confirmation UI, but only
an explicit user decision adds that exact fingerprint to the profile. A changed
key requires a second explicit decision. Passwords are transient callback
inputs and are not part of `SessionStore`. A password profile contains only an
optional `credential_storage` reference keyed by its stable UUID, plus a
non-secret marker for an auto-generated vault key held in the protected
system credential store; it never contains the password or
vault key. The session editor keeps its masked password and
vault-password fields blank on every open and clears them after submission. A
non-empty editor password stays transient by default and is carried only by the
corresponding Tab until host-key confirmation completes and the SSH worker takes
ownership. Checking **Save password (optional)** additionally writes it through
the selected backend, with rollback if profile persistence fails. If an
encrypted-vault save has no vault password, AxSSH generates a random
per-profile unlock key and stores it in the protected system credential store;
the SSH password remains in the encrypted vault and the key is
never returned to the UI. Existing user-managed vault records still require
their vault password to unlock. Settings > General initializes
the backend for a future
checked save-password action: macOS Keychain, Windows Credential
Manager, or Unix Secret Service for the system backend; or a per-profile
application-vault record. Auto-generated vault keys are random and profile-scoped
and use the `vault-unlock:<UUID>` system account. Legacy local `.unlock` files
are read only for bounded migration: the source is removed after the protected
save succeeds, and backend failures preserve it. Existing keyring entries stay
in their protected account. The OS may request credential-store authorization.
Saved-password reads and writes run off the UI thread with a 20-second soft
deadline: AxSSH keeps waiting for the actual native result because a running
blocking request, including its authorization prompt, cannot be cancelled by
Tokio. A read error or authorization cancellation preserves the credential
reference and opens a choice with no secret fields: retry access, manually enter
the server SSH password, or cancel. Only a missing entry or a password rejected
by the server directly requests a new server password. Successful reads start
SSH without another password prompt. Each read carries a unique lookup ID and
the expected profile; closed, disconnected, edited or replaced routes reject
late results, including after waiting for the persistence gate. Disconnect can
invalidate a pending read without a transport worker; any native prompt still
belongs to the OS. Password fields explicitly identify the SSH password, and
save controls explain that device-login authorization belongs in the system
dialog. Windows uses generic Credential Manager reads, which normally have no
authorization UI; macOS Keychain and a locked Linux Secret Service collection
may request authorization or unlock.
On macOS, the editor and credential dialogs explain that **Always Allow** in
the system Keychain dialog preserves access to that credential after restarting
the same build. The OS owns this decision; the app stores no authorization
flag, changes no ACL, and does not treat a successful one-time read as a
persistent grant. Local and release bundles share the final ad-hoc signing
helper with identifier `com.axssh.AxSSH`. Its default code-hash requirement is
retained: an unchanged packaged program keeps its identity across relaunches,
while changed code can require authorization again even at the same version.
The vault derives
a per-record key with Argon2id,
encrypts with XChaCha20-Poly1305 using the profile UUID as associated data, and
keeps the vault password transient. Private-key profiles persist only a path.
The SSH transport also reads the bounded platform OpenSSH `known_hosts` file.
Non-revoked exact matches are shared trust; profile conflicts, changed keys,
malformed records, and unreadable files never broaden trust. Exact `@revoked`
matches are rejected before authentication and cannot be bypassed by the normal
confirmation action. Unknown confirmation appends the observed key; changed
confirmation atomically replaces matching non-revoked host records while
preserving unrelated and revoked records. Revoked record removal is a separate
explicit action and cannot proceed as a profile-pin fallback.
The key bytes and optional passphrase are loaded in one blocking task, used for
one authentication attempt, and then dropped without entering configuration,
tracing fields, or UI models. The separate, non-secret `.ssh` candidate-path
scan starts only when the Session Editor enters Private key mode. Leaving that
mode or closing the editor clears its option model and advances a generation so
an in-flight scan cannot repopulate released UI state.

An SSH-agent profile persists only `AuthMethod::SshAgent`; it cannot contain a
password credential reference and never stores an agent socket path, identity
comment, public key, private key, or passphrase. After the real SSH handshake
has passed the same exact host-key check described above, `crates/axssh-transport/src/ssh.rs` connects
to the runtime agent for that connection only. Unix and macOS use the current
`SSH_AUTH_SOCK`; Windows uses that variable or the default OpenSSH agent named
pipe. The agent lists identities and signs authentication requests while the
russh worker retains sole ownership of the client. AxSSH attempts at most five
identities and applies one 30-second timeout to agent connection, identity
listing, algorithm negotiation, signing, and authentication. The client drops
on success, failure, cancellation, or timeout. Application-owned errors use
fixed categories and do not include socket paths, identity comments, or key
data; any unlock or confirmation UI remains owned by the system agent. This is
client authentication only and does not implement agent forwarding or agent key
management.

X11 forwarding is an SSH-profile mode: `off`, `untrusted` (`-X`), or `trusted`
(`-Y`). New profiles default to `trusted`; legacy absent values and legacy
`true` migrate to `trusted`, while legacy `false` migrates to `off`. It applies
only to terminal mode: SFTP-only, Telnet, and Serial workers never request X11.
Global `X11Settings` stores only the non-secret provider,
Custom-only application path, explicit Windows-provider executable override,
optional XLaunch configuration path, launch preference, and explicit no-auth
compatibility choice. `crates/axssh-transport/src/x_server.rs` resolves Auto to platform providers,
discovers macOS applications by bundle identifier through `NSWorkspace`,
searches the Windows process `PATH` before Program Files, and returns a bounded
read-only snapshot of known installed locations for Settings. Standard
installation paths remain existence-checked fallbacks. macOS Auto prefers
XQuartz, then MacXServer; Windows Auto prefers VcXsrv, then Xming; Linux exposes
the system `DISPLAY` and Custom choices. Every known provider ignores a saved
Custom path, and no provider is downloaded or installed. A Custom target is
launched without a command shell and must be a regular file with executable
permission on Unix.

An explicitly selected Xming or VcXsrv uses `windows_app_path` before discovery;
an empty override retains PATH/Program Files discovery. Auto ignores that
override and `xlaunch_config_path`, as well as the separate legacy Custom path.
An explicit configuration path wins. Otherwise a nonrecursive search prefers
the actual program folder; only without candidates there does it search system
Desktop/Documents folders. Enumeration is capped at 4096 entries per folder
and eight candidates, with no guessing on limits or errors. A unique candidate
is used automatically; multiple candidates require an explicit Settings choice.
Settings discovery enumerates filenames only, with a 150ms debounce, three-second
timeout, and X11-settings/Settings-lifetime checks before lookup and UI publication.
It does not parse XML or probe endpoints. Closing Settings/windows clears the model.
`crates/axssh-transport/src/x_server/windows.rs` imports the optional UTF-8 `.xlaunch` file during
blocking local-server preparation (64 KiB maximum, bounded XML and arguments).
It constructs server arguments directly for window mode, clipboard, Wgl,
DisableAC and ExtraParams; XLaunch.exe is not required. Fixed display numbers
select the corresponding loopback endpoint; `-1` selects an available display
before launch. Files must use `ClientMode=NoClient`; program/XDMCP startup and
additional parameters that override the endpoint are rejected. No-auth still
requires the explicit compatibility choice. XML contents and credentials are
not persisted or logged; only paths enter application settings.

Trusted mode sends an X11 forwarding request with one random 128-bit fake cookie,
but it does not read local `DISPLAY`, run `xauth`, probe a local endpoint, or
start an X server. Only after a remote X11 channel supplies a complete setup
with this connection's expected cookie does the relay resolve local display
candidates, run a timed, output-limited `xauth list
<DISPLAY>`, and, if needed and enabled, launch and poll the selected provider
behind the existing timeout. Untrusted mode prepares after host-key verification
and SSH authentication, but before its X11 forwarding request: it uses `xauth -f
<private-file> generate <DISPLAY> MIT-MAGIC-COOKIE-1 untrusted timeout 1260`,
reads only that temporary authority, then removes the private directory. AxSSH
stops accepting untrusted channels after 20 minutes, while the extra 60 seconds
avoids X server fail-open timing. Untrusted mode requires an X11
SECURITY-capable local server and never falls back to no-auth or the real cookie.
MacXServer is started only with explicit
no-auth compatibility and forced to `127.0.0.1:6000`; VcXsrv and Xming receive
`-multiwindow -clipboard -ac` only under the same explicit choice. The relay
still accepts only local endpoints and validates the SSH fake cookie before
stripping X authority for a compatible local server. Invalid setup, a foreign
cookie, or a setup timeout closes only that relay, without touching the local
server or reporting a local preparation failure. Local preparation and
server-request failures leave the SSH shell connected and publish a persistent
unavailable status. Remote `sshd` policy
is not modified: it must independently allow X11 forwarding and accept the
request before it assigns remote `DISPLAY`.

Each trusted terminal creates a random 128-bit fake cookie for the SSH request;
an untrusted terminal uses its short-lived restricted cookie. `ClientHandler`
rejects server-opened X11 channels by default and dispatches
them only after the request succeeds. The dispatch queue and active relay set
are both capped at eight; disabled/closed channels are administratively rejected
and resource exhaustion is reported explicitly. A relay first confirms the SSH
channel so setup bytes can arrive; that confirmation is not X11 authentication.
It reads at most 332 setup bytes within five seconds and validates byte order,
authorization protocol, and the connection's cookie before any per-channel
local preparation or endpoint connection. This also prevents invalid requests
from waking a socket-activated X server through endpoint probing. Untrusted
expiry is checked both before channel confirmation and after setup validation.
Only then does the relay prepare/connect the local endpoint, replace the fake
cookie with local authorization, send the setup under a separate five-second
write timeout, and use bounded-buffer bidirectional copying. Fake
and real cookies remain in zeroizing worker-owned memory, are never persisted or
logged, and all relay tasks are aborted and joined before the SSH worker closes.

The cookie proves possession of this forwarding connection's authorization,
not a remote UID or PID. Another process that can reach the server-side proxy
port may open a channel, but cannot trigger trusted local preparation without
the correct cookie. A process with that cookie can still trigger startup.
Server-side `X11UseLocalhost yes` restricts the proxy listener to loopback; it
does not by itself isolate users on the same server. Remote per-user isolation
remains an administrator-owned policy outside the client.

Authentication secrets use `crates/axssh-app/ui/components/secret-text-input.slint`, not the
general-purpose text input. It retains native password masking, IME, focus, and
password-input accessibility semantics, but does not publish an
`accessible-value`, offer a copy/edit context menu, allow copy/cut shortcuts,
or allow pointer selection to reach the platform selection clipboard. It exposes
a paste-only context action so password values can be entered without making them
copyable. Its accessibility contract permits setting a value, not reading one. At
the Slint-to-application boundary, the accepted `SharedString` is copied immediately into
`Zeroizing<String>`; the SSH worker, private-key loader, vault task, and
credential rollback keep AxSSH-owned secret buffers zeroized on drop. This
shortens AxSSH-owned lifetimes, but does not claim to erase temporary copies
inside Slint, the IME, russh, or a platform credential backend.

Authenticated connections follow this lifecycle:

- every terminal tab has a unique runtime UUID and one worker owns its russh
  handle for the full lifetime;
- the bounded command channel carries shell input, disconnect, cancel, and SFTP
  browser intents; a watched terminal size coalesces high-frequency resize updates;
- an opt-in X11 terminal owns one bounded server-channel receiver and at most
  eight relay tasks; SFTP-only mode has no X11 dispatcher;
- terminal output is capped per batch and backpressured through a bounded event
  channel before entering the bounded terminal model. The first output after an
  input is delivered immediately. For 80 ms after sending input, later batches
  use a 4 ms deadline. Idle batching uses 16 ms.
- a terminal channel that ends without an EOF or close message is normalized as
  `Disconnected`, so its worker releases the session rather than polling a
  permanently closed stream;
- worker events report connected, resize, output, disconnected, host-key
  rejection, credential failure, or a capped error message;
- each SSH Tab independently owns probe cancellation and its authentication
  phase; every UI callback and delayed probe, credential, or worker result
  revalidates the Tab, profile, attempt, and expected phase before changing it;
- before authentication finishes, queued shell and SFTP operations are ignored
  without ending the connection attempt; `Disconnect` remains immediately
  effective;
- cancel interrupts connection/authentication as well as an established session;
- a 20-second keepalive with three missed-reply limit and the 90-second
  transport inactivity boundary decide connection liveness; a quiet shell data
  channel is valid and never has its own output timeout;
- a worker-owned latency monitor measures a reply-requesting
  `keepalive@openssh.com` global request on this same authenticated transport;
  both SSH request success and failure count as replies, while receiver closure
  is an error. Its pending future survives worker-select cancellation and the
  5-second presentation timeout; no second request is queued until it completes.
  The monitor is dropped with its terminal/SFTP worker, starts only after
  `Connected`, and uses a coalesced foreground watch for 10/30-second cadence.
  A 90-second expiry produces a bounded stale event. It does not own disconnect,
  trust, authentication, profile mutation, or the existing liveness policy;
- shared application code in `connection_latency.rs` retains bounded, volatile samples, a 20%
  EWMA and two-sample colour transitions. Attempt-guarded monitor events reject
  old routes and reset on reconnect. A coalesced Tab-only refresh uses router
  summaries without terminal/SFTP snapshots; Slint receives only quality,
  milliseconds, and a bounded local update-time label. Local/Telnet/Serial have
  no SSH measurement; the visible split Tab represents its root session.
  The standard Slint `Tooltip` covers the Tab's icon, order, title, and status
  dot, showing the full title, available system release, SSH RTT and update
  time even when the title fits. Measuring, timeout, stale and unavailable
  states replace the numeric reading; disconnected Tabs omit connection data.
  Close/window actions keep their own pointer regions, and dragging disables
  summary tooltips, including the preview;
- the egui terminal and SFTP adapters publish the same summaries through a
  separate watch channel. RTT updates repaint the owning viewport without
  rebuilding a terminal or directory frame. The focused pane in the native
  foreground window uses the faster probe cadence. A split tab displays its
  root connection, including when the tab is moved to a detached window;
- the SFTP-only worker observes a closed SSH transport, while the browser
  observes SFTP subsystem channel closure, even without UI commands. A browser
  channel close on a live SSH transport is first recovered by reopening the
  `sftp` subsystem on that same authenticated connection and restoring the
  last successful directory without cancelling independent transfer channels.
  Reopens allow two consecutive attempts with 1/2-second backoff; the budget
  resets only after a directory page succeeds and that browser stays alive for
  30 seconds. A transport close, reopen failure, or exhausted budget then enters
  the existing bounded SSH reconnect path. Pending reopen tasks are cancelled
  and joined on shutdown. Rejected browse commands during recovery remain
  request-local errors. Transport or
  protocol failure in a directory request ends that browser, while a path or
  permission status remains a request-local error;
- tab close requests cancellation/disconnect before invalidating the tab/attempt
  route, and transfers its cleanup to the application shutdown registry;
- window shutdown requests disconnect for every remaining worker and joins them
  together with already-closing workers under a 25-second application deadline (aborting any
  stragglers), explicitly releases all detached and main-window Slint models
  and window handles, and only then shuts down Tokio.

## SSH tools and OpenSSH import

The terminal worker owns one command task and a bounded set of forwarding rules. Each forwarding task owns one listener and up to sixteen active relays. Local and dynamic TCP listeners bind IPv4 loopback. A remote listener is published only after the server acknowledges the global request. The handler accepts a forwarded channel only when the listener key matches that rule. For TCP it also requires a loopback origin reported by the server. Each route is removed and its relays are closed before waiting for remote cancellation. An uncertain remote result triggers transport shutdown. [RFC 4254](https://www.rfc-editor.org/rfc/rfc4254)

SOCKS5 negotiates TCP CONNECT on a bounded handshake and uses `direct-tcpip` for the requested destination. Unix socket endpoints use the OpenSSH StreamLocal extension. Local Unix listeners require an owner-only parent directory and compare the bound socket's identity before cleanup. [RFC 1928](https://www.rfc-editor.org/rfc/rfc1928) · [OpenSSH StreamLocal](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL)

Exec uses a session channel with a confirmed request, no PTY and separate stdout/stderr capture. TCP relays use `direct-tcpip` channels. Explicit stop, shell closure or transport loss releases the associated tasks. The app routes requests to the window's pane and connection generation. Command output stays in the requesting dialog and stays out of diagnostic logs. [RFC 4254](https://www.rfc-editor.org/rfc/rfc4254)

In egui, the authenticated SSH terminal pane owns its command dialog. The menu resolves the focused pane when opening the dialog, and subsequent run and cancel requests use that pane's session task. The task passes owned outcomes back to the dialog and wakes the owning viewport. Closing the dialog discards its input and result. Closing or disconnecting the pane tears down its pending command. Host-key verification and authentication run in the existing SSH worker before the command becomes available.

The egui forwarding dialog sends bounded requests to the SSH terminal pane that opened it. Forwarding Manager is a single main-window tab that edits saved profiles through the background session-store transaction and routes live actions to the selected authenticated pane. The manager tab is omitted from workspace snapshots. Slint and egui share endpoint parsing and saved-rule validation. In egui, saving updates the profile for future connections and live actions are explicit. Each new authenticated SSH terminal applies its enabled rules, including terminals reopened from a workspace. The transport worker owns listener startup, cancellation, and cleanup. It keeps stopping listeners associated with their connection until cleanup finishes and uses the allocated endpoint to cancel a remote listener.

Successful forwarding starts are recorded by the application in the owning `SshConfig` as a bounded, profile-scoped list of at most sixteen mode/listen/target presets. Each preset stores its own enabled state. The list is deduplicated with the newest use first, does not contain credentials or live worker state, and enabled presets are replayed after a new SSH connection is established. The forwarding dialog receives only owned labels and a small selected-row DTO, so choosing a preset fills editable fields and its checkbox changes only that preset. Profile export sanitization clears the list because local Unix socket paths and other endpoint history are machine-specific.

The independent Forwarding Manager workspace page receives a bounded table and server picker built from saved SSH profiles. Create, edit, delete and enable actions use the existing session store transaction. Edits and deletes compare the submitted rule against the saved value under the transaction gate, so reordering or concurrent changes cannot target another row. Saving validates endpoints against the transport rules, rejects duplicates and preserves saved rules at the profile limit. After saving a new enabled rule, the manager requests a listener from one authenticated terminal worker for that profile. The row action can also request a listener for a saved rule. The SSH connected event reads the current saved profile. The worker reuses an identical listener when a manager request and connection startup reach the same terminal. Startup errors leave the saved rule available for retry. The manager uses a bounded, read-only request to inspect the listener, including the resolved port for an automatic TCP listener. Slint receives status and display values. Worker handles and forwarding lifetimes stay in Rust.

Both forwarding dialogs use the same endpoint fields. For local forwarding, the form uses a pure Rust callback to derive a remote loopback destination from a fixed TCP listen port. It shows the default in the destination field and submits the concrete address when the field is blank. The existing validation and persistence paths receive explicit endpoints.

`ServerComboBox` takes a single `ServerOption` model with server IDs, names, and platform IDs. It shares the themed popup's selection, keyboard navigation, and scrolling. `ServerListItem` renders the icon and name in the field, the dropdown options, and the titlebar connection picker. The titlebar also displays the endpoint. Icon resolution follows the sidebar, with a generic server icon when the platform is unknown.

The configurable **Forwarding Manager** shortcut uses the same action as the Pane menu and activates the single main-window forwarding tab. `ShortcutSettings` supplies the platform default and preserves existing bindings when an older configuration already uses that chord. The Slint menu and the macOS AppKit bridge use the same saved binding and the existing shortcut recording and modal gates. The action only changes the active workspace tab.

The per-profile agent forwarding flag defaults to off and is cleared in transferred profile configurations. Only trusted and authenticated terminal connections can request forwarding. The handler queues inbound channels after server acknowledgement. The relay obtains a fresh local agent connection, binds it to the authenticated SSH session and forwards identity queries, signature requests and subsequent session bindings. Incoming channels and frames have independent bounds. [OpenSSH agent protocol extensions](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.agent)

The configuration layer parses a bounded subset of client configuration on a blocking task. The application holds a preview and commits only the reviewed profiles through the existing serialized persistence path. Profiles receive fresh identities and use the existing host-key flow. [OpenSSH client configuration manual](https://man.openbsd.org/ssh_config)

The egui import dialog lives in `crates/axssh-app/src/egui_preview/saved_sessions/openssh.rs`. The saved-session worker reads the selected path for preview. On confirmation, it adds the reviewed profiles to the current session store with unique names and returns the updated sidebar data. The dialog claims dropped files while open to keep them in the import workflow.

## SFTP browsing and write contract

An SFTP Tab owns one SSH transport whose worker opens only a separate `sftp`
subsystem channel after authentication. It does not allocate a PTY or terminal
shell. The SSH worker remains the sole owner of that russh connection;
application state and Slint see only owned directory DTOs and small browse
intents. A paired Terminal Tab and SFTP Tab never share a russh handle or worker.

The server context-menu **Open SFTP** action creates a standalone SFTP Tab. The
configurable **Switch SSH/SFTP Tab** command instead uses an `AppState`-owned,
non-persistent pair of runtime Tab UUIDs. From an unpaired SSH Terminal it creates
an independently authenticated SFTP Tab immediately after the Terminal; from an
unpaired standalone SFTP Tab it creates an independently authenticated Terminal
immediately before the SFTP Tab. Both paths reuse the normal deny-by-default
host-key and credential flow. Once the pair exists, the command only activates
the companion Tab and does not reconnect or authenticate again. Closing either
Tab unlinks the pair and shuts down only that Tab's browser, subsystem, worker,
and transport; the surviving Tab remains open and may create a new companion
later.

Remote navigation and selection controls are interactive only after that SFTP
Tab reports connected. The SFTP-only worker reports connected only after the
subsystem handshake and initial directory page succeed, not merely when its SSH
channel opens. A separate post-authentication event preserves the existing
credential-save flow without marking the SFTP browser ready. `AppState`
publishes no available remote snapshot before then,
and the application bridge independently rejects operations from a disconnected
or non-SFTP Tab.

Every SFTP UI intent is resolved against the `WindowRouter` route for the
originating window at callback time. The route's active Tab UUID is then passed
through the bridge and used for the state mutation or worker request; the
process-wide `AppState` active Tab is not an operation context. Workspace
titlebar actions likewise carry each row's Tab UUID, so an asynchronous refresh
or a focus change in another window cannot retarget an SFTP operation.

When a new SFTP Tab is created, its SSH profile supplies the initial remote
directory to the worker-owned browser and the initial local directory to the
application-owned local snapshot. Missing legacy remote values use `~`; an
empty local value resolves to the platform home directory. On an in-process
reconnect, the SFTP Tab retains the last successfully displayed remote directory
as its next initial path; before the first page succeeds, it retains any
Tab-specific target path. Neither path is written to the profile by reconnect.
Local navigation remains Tab-local, and pending transfers are cancelled rather
than restored as live worker tasks; recoverable transfer intents are replayed
after reconnection as described in the transfer contract below.

The first phase provides a dual-pane directory browser. Slint owns two bounded
splitters: one changes the remote/local widths and one changes the files/transfer
heights. `WorkspaceShell` retains their ratios and the collapsed transfer state
only for the current process lifetime, while `SftpPane` clamps both sides to
responsive minimum sizes. The splitters expose pointer resize cursors, keyboard
focus and arrow adjustment, and slider accessibility actions. Double-clicking
the directory splitter restores equal widths; double-clicking the transfer
splitter collapses or expands the queue. No splitter state enters Rust, the
configuration schema, or the SFTP transport, and the Name/Size/Modified columns
remain responsive columns; clicking a header sorts the current snapshot, with
Modified descending (newest first) as the default. Application state reapplies
the selected sort when a complete directory snapshot arrives.
Accepted names remain complete in the bounded row DTO; the UI elides a name to
the available column width and shows the full name in a character-wrapped hover
tooltip when it overflows.
The three transfer status tabs size to their translated labels and current
counts. When the toolbar is too narrow, the labels can elide and show the full
text on hover.
Each directory header also emits only its current, already-bounded path through
the existing clipboard callback; the copy button does not read a directory or
access an SFTP worker.

The remote side remains the bounded SFTP browser, while
`crates/axssh-app/src/app/local_files.rs` reads local directory metadata only on a Tokio blocking
boundary. Local results carry a Tab-local request identity so late reads cannot
replace a newer path. The blocking read builds a complete snapshot of readable entries without
client-imposed name, path, or aggregate-text limits; unavailable entries are
counted separately. Application state presents the complete local snapshot after
the blocking read. The remote and local
browsers each keep bounded per-Tab back/forward path history in
application state. Parent navigation resolves against the currently displayed
directory, is unavailable at the root, and enters that history only after the
directory page succeeds. A failed request cannot consume a navigation step;
navigation controls are disabled while a request is in flight. Remote and local
rows expose real per-Tab selection state, with header controls for select-all
and clear-all; selection is retained
only for entries still present in the current directory snapshot and does not
start a transfer. Commands and events use bounded channels, directory requests are
serialized and timed out, inbound SFTP frames are rejected above 256 KiB before
`russh-sftp` parsing, and a raw directory cursor reads at most 250 entries per
protocol batch. The worker combines those batches into one directory snapshot
before publishing it. There is no directory-wide text budget or client-imposed
path/name character-count cap; unsafe components are still rejected before
they enter the application snapshot. The directory view presents the complete
snapshot in one update and does not expose a More control.
`russh-sftp` 4.0 keeps file and directory handles as opaque bytes inside the
transport crate. It has an internal unbounded packet sender, so AxSSH limits the
browser exposure to one session with one request in flight.

Each row receives a 24x24 owned RGBA icon from `crates/axssh-app/src/file_icons.rs`. The UI
only reads an in-memory result or a built-in folder, symlink, or generic-file
fallback. Platform lookups and image decoding run on a blocking worker, prewarm
at most 64 unique keys per batch, and retain at most 128 process-local entries.
macOS resolves UTType icons through NSWorkspace, Windows uses synthetic file
attributes with the Shell API, and Linux maps extensions to MIME and freedesktop
icon themes. Both frontends match remote entries by type hint. The provider
is initialized when the file lists first need icons.

The egui SFTP tab shares a bounded texture cache across both panes. It prewarms
visible types on a blocking worker and repaints the tab’s current viewport when
ready. Closing the tab releases its textures and abandons pending batches.
The Slint bridge clears resolved extension icons and invalidates pending
prewarm generations when its last SFTP tab closes.

The Slint bridge reuses up to 128 thread-local image values while their cached
pixel allocation is unchanged. File/transfer models retain their identity for
unchanged rows and selection/progress updates. Only changed rows
notify Slint; unchanged file sources, selection, and icon revisions skip row
formatting and image conversion entirely. Navigation or reordering replaces a
model. A prewarm batch that
resolves no new icon does not request another workspace refresh.

`crates/axssh-transport/src/ssh/worker/sftp/operations.rs` owns one ordered background write worker
and a 16-operation queue per connection. Remote editing, directory creation, rename, delete, and
metadata polling therefore do not suspend the SFTP main command/event loop.
Shutdown cancels and joins this worker before reclaiming the connection.
Upload subsystem opening belongs to the cancellable upload task and holds its
normal per-Tab/global transfer permit while it is pending.

Double-clicking a local regular-file row is a read-only open intent. The bridge
first requires that exact path in the active SFTP Tab's current local snapshot,
then a blocking worker rechecks the directory and entry with non-following
metadata, rejects directories and symbolic links, and opens a read-only handle.
The handle's platform file identity and length, modification-time, and creation-time
fingerprint must match the fingerprint captured during listing. This fingerprint can
detect only changes observable on the current platform; it is not a content-integrity
guarantee. AxSSH copies from that validated handle into the bounded private open cache and atomically
publishes the snapshot before calling the platform default application through
`open::that_detached`; it never reopens the validated source path. A stale Tab,
directory request, path, or identity/fingerprint mismatch is rejected before dispatch,
and a later path replacement cannot redirect the opener to a different file identity.
Settings > SFTP stores the application-wide local-open snapshot limit (default
512 MiB, 1 MiB to 20 GiB for a finite limit). The exact value 0 removes both
the single-file limit and the private cache byte quota; it can consume substantial
local disk space. The owned limit is captured with the open intent and applied on
a blocking worker. For finite values, the private cache byte quota is the larger
of 1 GiB and that limit. Completed snapshots may be evicted to make room, while
active partial files, the 128-file count, bounded scans, and stale cleanup
retain their existing protection. The 30-minute wait timeout now signals the
blocking copy to stop at its next bounded read and discard its partial file.
This setting does not affect streamed SFTP
transfers or a remote file dragged to Finder: that file is downloaded directly
to its explicit destination through the normal local writer.

File-row menus use the pane's local/remote identity independently of directory
navigation. Remote rows offer Download, Rename, Delete, and New folder. Local rows offer
Open (or Open folder), Show in Folder, and Upload.

Each remote file row owns a Slint-only context menu backed by the shared
`FlatActionMenu`. Activating Download or Delete on an unselected row first
replaces the remote selection with that row; activating it on a selected row
preserves the current multi-selection. Rename is enabled for a single selected
entry or an unselected row that will become the sole selection. `OverlayHost`
owns its modal draft and original Tab/path; Enter confirms and Escape cancels,
and SSH security prompts retain priority. The application revalidates the
originating window's active Tab, stable directory, visible path, and sole
selection before passing the rename to the worker. The remote list background
also offers New folder and Refresh. The folder dialog captures the source
window's Tab, connection attempt, and original directory. Rust revalidates
them and the single path component before submitting an SFTP mkdir through
the ordered write worker. The normal write completion refreshes the affected
directory. Network and filesystem operations stay in Rust.
Selecting remote files or directories for
Download sends a small download-root intent to the worker. Directory intents
lease an SFTP session for worker-owned recursive discovery; eligible single files
enter transfer validation directly. Discovery rejects
links and unsafe/non-regular entries, and produces owned file requests rooted
in the current Local files directory. A directory retains its relative tree.
Discovery walks directories iteratively and streams file requests through bounded
queues with backpressure; it waits for capacity instead of dropping later files.
It has no arbitrary count, depth, directory, aggregate-size, or per-file-size cap.
The local and remote browsers page entries for rendering but do not stop
enumeration at a fixed total text budget. Transfer paths and names have no
client-imposed character-count cap; server and operating-system constraints
remain authoritative and are reported for the affected entry.
Invalid, unsupported, filtered, or unreadable entries are reported while eligible
files continue. Each SFTP Tab permits a
configurable transfer concurrency preference (1-16, default 2), and each
active transfer exclusively leases an SFTP subsystem session. Concurrency controls throughput
and queueing; it does not discard accepted files. Worker admission is bounded:
if its recursive-root queue is full, it reports an explicit non-recoverable
failure instead of silently replacing an earlier root.

The SSH owner shares six background SFTP admission permits across discovery,
file transfers, and ordered writes; each permit lives with its stream, including
library I/O shutdown. Only one discovery runs at a time, and the effective file
concurrency is capped at four even when the preference is higher. This reserves
capacity for the discovery producer and ordered writer and prevents full child
queues from blocking all consumers. The browser has a separate reserved channel;
the best-effort release probe can use one more. Server limits can be lower and
are not negotiated by SFTP. Channel opening refusals (`AdministrativelyProhibited`
or `ResourceShortage`) are retried twice on the same transport after 250/500 ms,
including the brief interval while previous channels close.

Before exposing an SFTP stream, the SSH owner waits for the server's subsystem
success/failure reply within the existing 15-second startup deadline. Explicit
refusal is reported immediately; timeout or cancellation closes the pending
channel. Startup logs distinguish SSH channel opening, subsystem confirmation,
and SFTP protocol initialization, with channel/transfer IDs, elapsed time and
attempt counts; they do not include credentials or server stderr.

Each authenticated transport owns a cache of at most two idle, initialized SFTP
sessions, including their negotiated VERSION/extensions. Downloads and discovery
lease these sessions exclusively and return them only after a successful operation
and successful remote-handle cleanup. Errors, cancellation, EOF and failed cleanup
discard the session. Idle sessions yield their channel permits under local admission
pressure or server channel refusal; a returning session is closed if admission is
full, so a waiting opener cannot be stranded. Disconnect clears the cache and prevents
checked-out sessions from returning. New transports negotiate fresh capabilities;
live protocol state is never persisted or reused across reconnects, accounts or trust
decisions. Uploads and ordered writes retain their fresh-session path.

An eligible single-file selection skips recursive discovery and enters the download
queue directly. Its size is obtained from fresh LSTAT, while discovered files and
explicit-path requests retain their expected-size check. Type, symlink, opened-handle,
EOF and final metadata validation remain mandatory. Filters, exclusions and directory
intents keep the discovery path. INFO logs identify request receipt, session readiness
(including cache reuse), validated transfer start and first data; IDs and timestamps
allow startup latency to be measured without logging paths or payloads. Reuse removes
repeated initialization, but a newly opened channel still requires a real handshake.

Recursive download discovery retries transient opening/handshake failures at most
twice after 1/2 seconds, opening a fresh subsystem on the same SSH connection.
Explicit subsystem refusal is not retried. This budget applies only before
metadata inspection and enumeration begin; an initialized scan is never replayed
locally, so emitted file requests and created directories cannot be duplicated.
Cancellation interrupts initialization and backoff.

A file stream's transient I/O failure is retried at most twice after 1/2 seconds,
with fresh metadata checks and private temporary data. Failure aborts the current
local writer without cancelling the user's whole transfer intent. User cancellation
still stops opening, backoff and active I/O. Upload retries use a fresh temporary
execution ID; an unconfirmed publication is reported for review instead of replayed,
as a lost rename reply cannot prove whether the remote target was published.
Exhausted local failures are explicit terminal file/root failures and siblings
continue. Only a closed transport marks a transfer failure as waiting for reconnect;
the application waits for the worker's session terminal event and never retires a
live SSH attempt merely because a transfer failed. The existing bounded browser
recovery can still report a session failure after its own budget is exhausted.

The process-wide upload limiter is also configurable from Settings > SFTP
(1-32 simultaneous uploads, default 8). Lowering the setting does not cancel
uploads that already hold a permit; it limits subsequent uploads. The transfer
root carries the configured basename-only filename-filter patterns. The
application bridge and recursive worker apply the same case-sensitive `*` matcher.
New settings and reset filters enable a narrow system-file preset: macOS
`.DS_Store`, `._*`, `.Spotlight-V100`, `.Trashes`, `.fseventsd`, `.TemporaryItems`,
`.DocumentRevisions-V100`, `.VolumeIcon.icns`, `.apdisk`, and `__MACOSX`; Windows
`Thumbs.db`, `ehthumbs.db`, `ehthumbs_vista.db`, `desktop.ini`, `Desktop.ini`,
`$RECYCLE.BIN`, and `System Volume Information`; Linux `.directory`, `.Trash`,
and `.Trash-*`. The preset excludes no general dotfile pattern: `.ssh`, `.git`,
`.env`, and other user hidden content remain eligible. Filtered entries are
reported in discovery summaries. Explicit saved disable/custom-only choices and
the existing pre-schema-37 migration remain intact; existing users can opt in
with Restore platform defaults. The browser's Hidden toggle remains display-only.
`AppSettings` persists the enable flag, preset choice, and normalized custom patterns.
Discovery counts intentionally filtered entries separately from unreadable or
unsupported entries. The worker passes that count in `DiscoveryFinished` so a
directory with successfully downloaded eligible files finishes as Completed,
with skipped counts; a root whose entire contents are filtered finishes as
Skipped. Actual scan/child errors still fail the root. Native macOS directory
promises accept intentional child exclusions and recheck root filters when queued.
`AppSettings::sftp_transfers` stores global defaults for per-Tab concurrency and
per-connection bandwidth. `SshConfig::sftp_transfer_policy` optionally overrides
those values for a server; the process-wide upload cap remains global. The effective policy is copied into a new SFTP worker, so
editing settings does not mutate an in-flight connection. A shared async rate
limiter meters 64 KiB upload/write and download/read chunks across all transfers
within that connection; zero means unlimited. No secret or russh handle enters Slint.

Each request revalidates remote path and handle metadata, reads at most 64 KiB
per request, uses a two-chunk writer queue, applies 15-second operation
timeouts and a 30-day transfer deadline, and reports owned queue, state, progress,
and terminal events. Recursive discovery has per-operation timeouts and reports
partial results while continuing past unreadable entries. Each transfer polls at most 16 ordered chunk
requests, including completed replies waiting for an earlier reply; chunk
storage in this window is at most 1 MiB. Short reads repair only their own
offset range. Dropping the window cancels its borrowed request futures, with
no detached request tasks. EOF/path/handle revalidation must succeed before
the local writer can publish, including when all bytes have arrived. Progress
is emitted at most once per 100 ms plus the final count; lifecycle events
remain immediate. The directory root remains active until discovery and every child transfer have reached terminal states; cancellation propagates to discovery, queued opens, and active children before the root is finalized. The application state owns per-file rows split into active,
failed (including cancelled), and successful snapshots; Slint only
renders those DTOs and sends checkbox/batch pause, resume, or cancel intent.
The selected-row buttons share the right side of the transfer page bar with an
**All tasks** menu containing **Pause all**, **Resume all**, and **Cancel all**.
All means the current SFTP Tab, including rows not selected and application
batches still being discovered; other Tabs and windows keep their own workers.
A worker-owned, bounded control registry gives each task the same control from
admission through channel initialization and upload/download. Directory children
inherit their root's control; every root inherits the page control. Pausing the
page also pauses later arrivals. A row cannot override an inherited pause;
resume its directory or use Resume all. Resume all clears individual pauses too.
Control acknowledgements preserve byte counters and the pre-pause phase, so a
queued task resumes as queued and late progress cannot erase a pause.
Pause takes effect at operation/chunk boundaries: already-sent requests remain
bounded and may acknowledge, while subsequent operations and publication wait.
It does not interrupt and replay a partially executed remote rename. Cancelling
a paused task wakes it for cleanup. Selected and page-wide controls enter the
bounded command queue as one atomic batch; rejected commands leave UI state
unchanged. Cancel all invalidates the current application submission generation,
stops and joins local upload discovery, and keeps bounded pre-start cancellation
records for late accepted requests. New user batches receive a fresh page control.
Page and individual pause intent is reapplied before automatic reconnect replay;
explicit disconnect clears it and invalidates producers.
Pause/resume is a worker-lifetime contract: the writer retains its partial file
and the stream resumes at its current offset while that worker lives. Upload and
download tasks wait for queue capacity or data asynchronously and submit bounded
read or write batches to the blocking pool. This leaves file-stream backpressure
outside the pool used for checkpoint and workspace writes. SFTP file
transfers also use a private per-tab checkpoint directory. Each bounded,
atomically replaced checkpoint contains the transfer identity, source metadata,
owned partial-file identity, confirmed offset, and SHA-256 digest of the confirmed
prefix. A resumed download verifies the source, local partial file, and remote
prefix before reading at the confirmed offset. A resumed upload verifies the
source and owned remote temporary file, truncates any unconfirmed tail, and
continues from the last confirmed write. A lost publication response remains for
manual inspection and is never replayed automatically.
When an SSH transport closes, the application retains each accepted, unfinished
transfer intent as owned paths, sizes, filters, and batch metadata. Active,
queued, directory-discovery, and conflict-waiting rows move to a waiting
state; worker admission remains bounded while the application replays retained
intents in order after a new SFTP attempt reports `Connected`. Application
startup reads the same private checkpoint directory and offers unfinished files
as **Ready to resume** rows after the normal host-key and authentication flow.
Directory roots are rediscovered and child IDs are stable for the root and remote
path, so stale child rows cannot be duplicated. The old worker's events remain
fenced by the attempt ID. A `.part` or remote temporary file is reused only after
identity, source metadata, and prefix digest checks succeed. User disconnect and
Tab close clear the intents and mark their checkpoints cancelled.

Each transfer row retains its optional local path and remote target only
inside application state. Terminal records can reveal a non-symlink local path
from a blocking platform opener; Slint receives only a boolean capability and
the opaque transfer ID. A successful upload, remote write, or download starts a
fresh listing request only when its affected directory or an ancestor is still
visible in the corresponding remote or local pane. Changes completed while a
listing is loading coalesce into one follow-up request for that same directory;
navigating elsewhere discards it. The refresh uses ordinary directory navigation
without adding history. Cancelled, failed, skipped, and stale completions do
not request a refresh.
Upload target readiness is derived from the last opened remote path and its
pending navigation, independently of directory listing progress. Refreshing or
paging that same path keeps it usable; a pending move to another path blocks
new uploads. The local listing retains its rows and selection until a new path
succeeds, and the SFTP pane initializes it only before its first successful load.
Later activations reuse that state; a local Refresh action requests a new listing.
SFTP session reset also retains the local directory and selection while invalidating
any pending local listing result; remote browser and transfer state still reset.
One application-owned native filesystem watcher per loaded SFTP Tab observes only
the current local directory. A bounded one-slot signal and short debounce merge
event bursts before requesting the existing background listing. The watcher
changes its registration after successful local navigation and exits shortly
after the Tab closes; it holds only a weak Slint UI reference and no SSH handle
or credentials.
Manual Refresh remains available when a filesystem does not deliver events.

The local writer validates every path component, rejects symlink traversal and
non-regular targets, and creates a task-specific `0600` `.part` file on Unix.
Normal downloads report existing regular files to a worker-owned conflict queue
and the shared upload/download `ModalFrame` prompt. Each file offers Skip,
Overwrite, and Keep both. The optional batch choice covers pending and subsequent
files from that one selection/drop, including recursively discovered children;
another batch asks again. Runtime reconnect intents retain batch membership,
but closing or reconnecting discards the worker's decisions and target fingerprints.
Existing real directory trees are merged for normal downloads so each file can
receive its own decision; links and file/directory type collisions remain rejected.
Conflict waits count against bounded queue admission and release their network
tasks. File, directory, and page cancellation also clear pending decisions. User-skipped files
finish as Skipped and remain excluded from reconnect replay. Directory summaries
count those choices separately from discovery errors: all skipped files yield
a Skipped directory, while mixed completed/skipped files complete successfully.

The writer flushes and fsyncs complete data before publishing. Without an overwrite
decision it creates the final name without replacing a concurrent local file.
Keep both chooses a numbered name before the extension and retries when another
download takes that name. Overwrite checks the observed file identity, size and
timestamps after the prompt and again immediately before atomic replacement.
An observed target change fails while retaining the current local file. Incomplete or
cancelled transfers remove their partial file and leave the original intact.
After a successful replacement, late cancellation, event-delivery failure, or a
directory-sync error never deletes the published replacement. Other new-file
downloads retain their existing cleanup behavior when cancellation follows publication.
Completed local downloads are retained. Tab shutdown cancels and joins pending
discovery, subsystem openings, and active transfers. The remote row context
menu owns bounded Download, single-entry Rename, and Delete intents; the remote
toolbar retains system-associated external edit operations. All selected local files and folders,
internal drag roots, and native dropped roots enter streaming discovery. Blocking
local discovery preserves relative paths and sends eligible files through a
bounded channel with backpressure; there are no arbitrary file-count,
directory-count, depth, or batch-size caps. Links, invalid entries, unreadable
entries, and explicitly filtered names are reported while scanning continues.
Normal SFTP upload and download have no client-imposed per-file size cap. The
worker creates missing remote directories through its SFTP session, rejecting
links or unexpected target types. The per-Tab concurrency setting (1-16, default
2) applies to uploads and downloads within the channel budget described above;
remaining accepted files wait in the bounded worker queue. The application passes only a validated path and size;
the worker opens the source once on a blocking task, revalidates its path and
open-file identity per chunk, and streams through a two-chunk local queue into
the 16-request window. Every write acknowledgement is checked before publish.
The configured process-wide upload limit (1-32, default 8) bounds resident
upload data to about 1.2 MiB per active upload at this boundary, independent of
file size. Dropping the consumer releases a blocked reader, which is joined
with a deadline. A regular remote upload target triggers
a Rust-owned conflict queue and a shared `ModalFrame` prompt.
The user can skip, overwrite, or keep both; the optional batch choice applies
only to the files from one upload/drop intent in that SFTP worker. New uploads
default to asking again. The worker rechecks the remote fingerprint before
publishing an overwrite with the server's `posix-rename@openssh.com` extension;
if the extension is unavailable or the target changed, the upload fails without
replacing the original. Keep both chooses a numbered free name, skipping names
occupied by files, directories, or symbolic links without following or replacing
those entries. An existing requested upload target must still be a regular file. Pending upload
intents and prompts remain bounded, and closing the Tab drops their decisions.
External edit auto upload defaults on, is debounced, and remains guarded by the observed fingerprint. Drag/drop accepts only a bounded path intent and reuses the normal
bridge validation and transfer queue. Internal drag payloads carry an explicit
local/remote source prefix: selected local rows carry the current selection and
unselected rows carry only themselves. Local paths dropped on Remote files queue uploads,
and remote files or folders dropped on Local files queue downloads. External
system file-manager uploads use the same target contract. macOS reads the
current AppKit cursor position for every received `DroppedFile`; Windows
queries the Win32 screen cursor and converts it to client coordinates; Linux
X11 queries the live Xlib window pointer. Wayland and other platforms use the
latest Winit `CursorMoved` position from the current external-file hover. The
bridge asks the declarative SFTP geometry whether that position is inside the
visible Remote files target. That geometry only selects the target: immediately
before queueing, the application bridge revalidates the active SFTP tab's
current connection and stable remote directory. This avoids a stale Slint
presentation snapshot silently rejecting a valid native drop, while still
rejecting a missing native/hover coordinate, any other target, or a state that
is not ready rather than guessing from the active directory.
Slint `DropArea` continues to handle the in-process paths. Consecutive native
dropped-file events share one short-lived upload batch for conflict decisions.

On macOS, beginning a drag on a visible remote regular file or directory instead creates an
AppKit `NSFilePromiseProvider` with copy-only semantics (`public.data` for files and
`public.directory` for directories). Its main-thread
delegate receives the selected final URL only after a drop target accepts it,
then hands that owned path to the ordinary bounded SFTP transfer request. The
delegate never reads remote content or writes files; the SFTP worker still owns
the network stream and secure local writer. During that drag, the temporary
AppKit destination is a child view clipped to the enabled Local files geometry
captured at drag start, and accepts only the exact originating native source.
A return anywhere else in the AxSSH window is rejected; a drop in the Local
files region uses the captured Local files directory, so focus or navigation
changes cannot retarget it. If that region is unavailable, Finder destinations
still work but a return to AxSSH is rejected. It completes as a normal
`Downloaded` transfer and does not auto-open the resulting file. Symbolic links,
filtered entries, and every non-macOS platform retain the internal drag path.
A directory promise completes only after recursive SFTP discovery and every
child transfer finish. Discovery first confirms the remote target is still a
directory; if it changed to a regular file, the promise fails. After the remote
directory opens, the worker creates the promised root and every discovered
subdirectory through the same canonical, symlink-rejecting, no-overwrite local
path helper used by file downloads, so empty directories and nested empty
directories are preserved. A first attempt rejects an already existing final
directory; reconnect replay may reuse only an existing real directory tree and
still never replaces files or links. The temporary native destination detaches as soon as the
request is queued, so it cannot intercept normal AxSSH input while the transfer
runs; the provider and delegate stay retained only until that terminal transfer
event completes the promise.

The native input hook captures and validates the actual left mouse-down event
before Slint dispatch. Drag initiation consumes that event once and checks the
native window and live button state; release, focus loss and window closure
clear it before a coalesced Slint move can reuse the gesture. It does not read
AppKit's later `currentEvent` from the `moved` callback. Mouse snapshots and
pending native promises are each limited to 64 entries.

Each promise belongs to a Tab UUID and SSH attempt UUID. Download submission
revalidates that attempt, and the session monitor cancels its promises on a
terminal event, receiver closure or task drop. A newer connection is unaffected.
Every Finder completion has one owner and is called once on success, failure
or cancellation, including invalid destinations and late requests. A duplicate
request fails its own callback without replacing the original callback. Drag
startup and queue errors appear in the originating SFTP pane's status; late
errors from an old attempt cannot overwrite a newer connection's status. The
explicit native destination retains its no-overwrite behavior and does not open
the normal download conflict prompt.


### External file editing

`crates/axssh-app/src/app/remote_edit.rs` owns up to eight edit contexts per SFTP tab, private local
copies, system-associated opening and parent-directory watches. Download and
upload use the bounded ordered SFTP write worker; `ReadEditFile`/`WriteEditFile`
and `crates/axssh-transport/src/sftp/edit.rs` preserve arbitrary bytes within
`settings.sftp_transfers.remote_edit_max_file_mib` (schema v36, default 4 MiB,
normalized to 1–64 MiB; older configurations default to 4). Settings preview/save
maps the value in main and detached windows. Each edit operation carries its
owned byte limit, validated again by SFTP before file access. Local creation,
opening, bounded reads and upload queueing recheck the current setting; watchers
force another read when the setting changes even if metadata is unchanged.
Queued network operations keep their submitted limit. Oversized local copies
remain recoverable, and shrinking an already-open larger remote file is allowed
when the new payload fits. Downloads validate path/handle size and mtime before and after reading,
require the expected EOF, and use the same 16-request window as transfers.
Uploads write an exclusive private remote temporary file, preserve ordinary
permission bits, recheck the original size/mtime and permissions, and publish
with `posix-rename@openssh.com`. Unsupported atomic replacement, conflict or
failed writes preserve the original; cleanup cannot be guaranteed after transport
loss. Replacing the remote inode does not preserve hard-link identity or ACLs.

Only owned paths, status and action flags enter Slint; the internal text editor,
text draft, Save As and text-change callbacks are removed. Local copy creation,
reading and the opener run on blocking workers. Windows uses the checked system
launcher, while other platforms use detached system opening; the editor process
is never used as a file-lifetime signal. Watches have a one-slot coalescing signal,
500 ms debounce and five-second metadata fallback; unchanged fallback probes
skip content reads. Parent-directory watching handles atomic replacement saves.
One upload per file is allowed in flight, and matching operation IDs advance the
remote baseline before a subsequent save is uploaded. Content digests only dedupe
local saves, not verify trust. Auto upload defaults on and can be disabled.

Stop/disconnect/reconnect/tab close invalidates watches by tab, attempt and edit
ID, preserves local copies, and never replays the old edit. Reopening the same
remote path reuses its copy. The cache refuses new copies at 128 retained entries
rather than deleting possibly unuploaded content; only copies never handed to an
opener are removed after cancelled preparation. Another local Save As filename
is outside the watched mapping. Remote size/mtime checks remain optimistic; a
same-size, same-timestamp rewrite is not detected. Cross-process recovery and
merge-based conflict resolution remain separate work.
## Telnet and serial transport contract

Telnet is intentionally marked as plaintext and never shares SSH credential or
trust fields. `libmudtelnet-rs` owns RFC 854 events, option state, negotiation
responses, IAC escaping, and subnegotiation encoding. A local 64 KiB framing
adapter assembles complete commands, negotiations, and subnegotiations before
calling the parser; it also restores doubled `IAC IAC` bytes as terminal data.
This isolates the parser's confirmed cross-call fragmentation boundary without
reimplementing option semantics. Negotiation commands never enter
`TerminalModel`; supported Echo, Suppress-Go-Ahead, Binary, NAWS, and terminal
type (TTYPE) options receive explicit responses. AxSSH advertises
`xterm-256color` and answers `IAC SB TTYPE SEND IAC SE` with
`IAC SB TTYPE IS xterm-256color IAC SE`; unknown options are rejected, and
NAWS is sent only after peer acceptance. Telnet input is an escaped byte
stream, not a remote PTY line discipline: AxSSH sends the terminal model's
already-encoded bytes, does not rewrite bare `LF` to `CRLF`, and does not strip
or append a Telnet `NUL` after `CR`. TCP connect, protocol frames, input/output
batches, errors, queues, and shutdown waits are bounded. After connect, the
Telnet socket enables `TCP_NODELAY` so interactive key writes do not incur
client-side Nagle delay. This does not provide local echo and cannot remove
remote processing or network RTT. Telnet ENVIRON,
LINEMODE, compression/MCCP, CHARSET, GMCP/MSDP, and other optional extensions
remain explicitly disabled.

Serial is a raw byte-stream transport rather than a remote terminal protocol:
it has no `TERM` negotiation, PTY, NAWS, window-change, or terminal-size
reporting contract. The local `TerminalModel` still resizes for presentation,
but no remote capability is fabricated. Serial discovery calls the operating system enumeration API on a blocking Tokio
boundary and returns descriptors only. It does not open candidate devices,
toggle modem lines, write probe bytes, or infer baud/parity settings. The
Session Editor requests a scan when Serial is selected or the user explicitly
refreshes the list; application startup performs no serial enumeration. A
connect action performs a fresh scan, resolves a unique saved USB identity when
available, and only then starts one worker-owned serial handle. Missing and
ambiguous matches fail closed. Manual port names remain supported. Serial
parameters and optional non-secret USB identity metadata may be persisted;
device handles and traffic never are. Leaving Serial mode or closing the editor
clears both descriptors and the Slint option model; generation checks discard
late discovery results.

## Runtime and resource lifecycle

`crates/axssh-app/src/app/runtime.rs` builds one Tokio runtime for the application lifetime, but its
worker pools are explicit and bounded: two to four asynchronous workers based
on host parallelism, at most eight blocking workers, and a two-second idle
keep-alive for blocking threads. This avoids the default runtime creating one
async worker per logical CPU and prevents short-lived filesystem, font, icon,
or platform tasks from leaving an unbounded blocking pool behind. Session
workers, SFTP transfers, and local PTY threads remain owned by their Tab or
worker and are cancelled, joined, or timed out before application shutdown.

SFTP icon prewarming is demand-driven and capped at 64 unique keys per batch;
the process-local provider retains at most 128 entries. Closing the final SFTP
Tab clears extension icons, invalidates queued generations, and the prewarm
target keeps only a weak `AppState` reference so a stale task cannot extend the
state lifetime. Rust drops the cache's resolved RGBA buffers, but the provider,
Slint image resources, Fontique collection, CoreAnimation surfaces, and the
macOS allocator may retain process-level caches. Registered Fontique families
have no reliable runtime unload API, so an immediate RSS decrease is not a
contract. Compare repeated `footprint`/`vmmap -summary` samples after opening
and closing the same Settings, Terminal, and SFTP surfaces when investigating
leaks; a single sample or peak value is not proof of a leak.

Application-owned window resources are renderer-independent. On detached return,
detached close, and process shutdown, `release_window_resources` replaces all
bounded Slint models with empty models, clears editor/SFTP/security strings and
counts, then removes the strong `AppWindow` handle. Before Slint starts any
thread, AxSSH enables the winit backend's `SLINT_DESTROY_WINDOW_ON_HIDE` lifecycle
option. The ensuing hide suspends the renderer and destroys the native Winit
window, releasing detached Metal/CAMetalLayer drawables instead of merely making
them invisible. A native close first removes the workspace route and releases
application models; it returns `HideWindow` so Slint performs that destruction
exactly once. SSH/SFTP workers remain owned by their tabs and are neither
disconnected nor re-authenticated by a detached-window return or close. Shared
Skia, Fontique, CoreAnimation, Metal, and macOS allocator caches can still retain
process-level memory, so an immediate RSS decrease is not a contract.

## Logging lifecycle

`crates/axssh-desktop/src/main.rs` creates one `LoggingGuard` before constructing
the UI and holds it until the Slint and Tokio lifecycles finish.
`crates/axssh-desktop/src/logging.rs` writes through a bounded non-lossy queue
to daily UTC files, retains at most 15 files, and mirrors `INFO` and higher
events to stderr with the original line endings.
Dropping the guard writes the shutdown event, drains the queue, flushes the
active file, and joins the writer thread.
Operational fields may include session ID, host, port, and host fingerprint;
credentials and terminal contents are forbidden. About receives the guard's
already-created log directory as an owned path and can open it through the
application bridge without changing the logging owner.
In the same directory, `LoggingGuard` creates a private `ax_ssh-crash.log` and
installs a process panic hook. The hook writes panic payload, source location,
thread/process/platform metadata, selected renderer environment, and a forced
Rust backtrace synchronously before delegating to Rust's normal panic hook. This
file is separate from the buffered rolling writer so an abort from an
Objective-C callback can still retain the first panic report; it must not be
used for credentials or terminal contents.

## Persistent settings and font resources

Runtime workspace state is stored separately from `sessions.json` in a private,
atomically replaced `workspace.json`. Its versioned snapshot contains bounded
Tab order and identity, window/pane layout, active/focused Tabs, text-only
terminal contents, and SFTP remote/local paths. It never stores Tokio/russh/PTY
workers, live handles, passwords, vault unlock material, private-key
passphrases, or temporary host-key decisions. On startup, saved profile Tabs
create new workers through the normal host-key and authentication flow; unknown
host keys still require explicit confirmation. Terminal restore is bounded text
replay and does not recreate remote processes or alternate-screen state. Missing
profiles are skipped while the remaining workspace is restored.

Each main or detached window can also store its normal logical client size,
physical outer position (when available), and maximized flag. Older version-1
files without this optional placement still load. Fullscreen, minimized and
zero-size observations never replace normal bounds; fullscreen and minimized
states are not restored. The UI bridge selects a current monitor from the saved
position, falls back to the primary/current monitor when needed, and fits size
and position within its bounds with room for platform window chrome and desktop
bars. Logical sizes account for the target display scale; the application's
520x360 minimum still applies. Wayland absolute placement remains compositor
owned. macOS main and detached windows restore at their first native window
event, after native title-bar setup and before geometry capture. The main
window's FullSizeContentView convention is already set in its creation
attributes, so capture and restore use the same client-size convention.
No monitor identity or native handle enters the snapshot.

A 500 ms UI timer compares layout metadata without copying terminal text.
Changes are checkpointed after one quiet second, with a five-second maximum
pending delay during continuous movement; terminal text is sampled every 30
seconds. A single Tokio writer consumes the latest pending snapshot and runs
atomic file replacement on the blocking pool. Identical snapshots are skipped,
errors are logged and retried on a later checkpoint. Shutdown captures the final
snapshot, signals worker shutdown, and drains the autosave writer and workers
concurrently before stopping the runtime. The serialized writer keeps older
in-flight writes from overwriting the exit state. Forced termination
can lose changes newer than the last completed checkpoint. Manual workspace
files are only overwritten by explicit Save; autosave targets the private file.
SFTP-only detached windows restore without a terminal pane tree. Split ratios
are retained, including trees belonging to inactive main-window Tabs; a
window-level focused pane is applied only to the tree containing that pane.

The private `sessions.json` also stores at most eight validated, non-secret
recent workspace paths. A successful user-selected open moves its path to the
front of this bounded MRU list; **File > Open Recent** and **Clear Recent** only
operate on these paths. Startup first loads the private `workspace.json` recovery
checkpoint so that an older manually opened file cannot overwrite the latest layout.
If that checkpoint is missing or invalid, startup tries recent files from newest
to oldest and removes unavailable entries. Workspace contents, credentials,
live handles, and terminal output are never stored in the history metadata.

The File menu exposes the same contract through user-selected workspace paths.
Slint owns only the modal path input and emits intent; `crates/axssh-app/src/app/workspace/files.rs`
validates the path, performs bounded file I/O on Tokio's blocking pool, and
applies a loaded snapshot on the UI thread. A load is validated before current
workers and pending host-key probes are stopped. Detached window objects and
routes are then discarded, Tabs and pane trees are replaced, and fresh workers
are started through the existing connection boundary. Concurrent open requests
are rejected, and neither the dialog nor the snapshot can carry credentials or
live transport state.

`assets/fonts/` contains bundled Maple Mono NF CN, Iosevka Term, JetBrains
Mono, Monaspace Neon, and AxSSH Nerd Font Fallback files with their licenses.
They are not Slint imports. The four JetBrains Mono faces are compiled into the
executable as the always-available application and Terminal default; a Tokio
blocking task resolves any selected external bundled family to validated AxSSH
resource paths. The Slint UI thread registers embedded bytes with its shared
collection and registers external families through Fontique's path source, so
the complete TTF is not retained in an application-owned `Vec<u8>`. The
first Terminal or local shell Tab uses one application-owned loading path to
ensure that its selected bundled primary family, when applicable, Maple Mono
NF CN, Iosevka Term, and AxSSH Nerd Font Fallback are registered for restored
terminals as well as newly opened ones. Startup and
workspace-file restoration share `ConnectionContext::resume_restored_terminals`;
existing profile-terminal resumes and local-terminal retries request the same
font loader before starting workers. A workspace containing only SFTP tabs does
not request terminal fonts. Bundled registration first advances the font generation
and refreshes the workspace, invalidating existing text metrics and paint bounds.
Only after the UI acknowledges this registration does the loading task scan
system fonts on a separate blocking call. Slow system discovery cannot delay
bundled coverage; its completion advances the generation and refreshes again.
`FontRegistry::register_loaded_font` is the sole bundled registration boundary:
it keeps Maple first in the shared
Fontique `Hani` fallback list and Iosevka first for Common-script fallback.
Both lists contain these two families followed by AxSSH Nerd Font Fallback.
The first Terminal loading task also retains
up to 256 system monospace family names from its blocking scan, even when all
bundled faces are already registered. The UI merges these installed families
after the bundled choices and before the original platform fallback families.
It reads the platform defaults before replacing either list and deduplicates
family IDs, retaining installed coverage across later bundled registrations.
Missing glyphs generally use the shaper's font coverage queries. Shortcut glyphs
use the selected/system/bundled coverage order described below without rewriting
characters or hardcoding platform family names. Installed fonts determine the
remaining coverage. The terminal presentation layer reads Unicode's
`Emoji_Presentation` property and honors explicit presentation selectors.
It requests Iosevka for text-default symbols such as `ℹ`, enclosed letters
such as `ⓘ`, and the Legacy Computing block graphics and segmented digits
in U+1FB00–U+1FB8B and U+1FBF0–U+1FBF9. Without an explicit family, the
shaper can try its Emoji generic family before Common-script fallback. Later
bundled selections use the same registry when a live Settings preview first
selects them. All external reads
remain on Tokio blocking tasks. The UI applies the candidate immediately, then
reapplies the current in-memory settings after registration so a delayed font
read cannot restore stale choices. Appearance
owns the application font, display mode, and palette; Terminal owns its font, size, line height,
text brightness, bold-color behavior, optional semantic highlighting and its status color overrides, and terminal interactions. Both font lists
place bundled families first, then a bounded, case-insensitively deduplicated
alphabetical list of system monospace families discovered by `fontdb` on a
Tokio blocking task. `Theme.application-font-family` drives the window default
and explicit non-terminal monospace labels, while `TerminalViewState.font_family`
is the requested primary family for terminal cell measurement and rendering.
Slint compares the actual advances of repeated `M`, `i`, `W`, `0`, and space
samples, retaining a final non-space sentinel. A non-monospace result uses the
embedded JetBrains Mono for the grid, cursor, and IME without changing the saved
selection. No font is
loaded from `third_package/axshell` during build or runtime;
release packages must retain `assets/fonts/` by the executable or platform
resource path. Maple Mono NF CN, Iosevka Term, AxSSH Nerd Font Fallback, and
their notices are required for the bundled Han and symbol coverage. Monaspace
Neon is an optional primary family. The Nerd Font subset is used automatically
as a terminal fallback and is excluded from the Settings font pickers.
Slint measures the effective primary font with 1,000 Latin cells. Its
`Text.preferred-width` is rounded up to a whole logical pixel, so averaging a
long probe bounds that rounding error below 0.001 logical pixel per cell;
short probes can visibly diverge from a long box-drawing glyph run. The terminal
grid uses that Latin monospace advance as its logical cell width; registered
Han fallback draws from the left edge of its allocated two-cell span instead
of enlarging every column. `crates/axssh-app/src/terminal_render/typography.rs` keeps source
Unicode and protocol columns intact while drawing selected single-cell symbols
as cell geometry. The six basic arrows share a shaft length, and the long
arrows `⟵ ⟶ ⟷ ⟸ ⟹ ⟺` extend further within one cell. The gapped circles `⟳ ⟲`,
turning arrows `⤴ ⤵`, and decorative arrows `➜ ➝ ➞ ➟ ➠ ➧ ➨` also use cell paths
for consistent coverage. Keyboard symbols use closed loops for `⌘`, separate
shapes for `↵ ⏎ ⌤` and `␣ ⎵`, and a filled keyboard outline for plain `⌨`.
Modifiers, erase keys, `⎋`, tree connectors such as `↳` and `⎿`, and Braille
patterns U+2800–U+28FF also use cell geometry. Braille dot positions follow the
encoded eight-bit pattern, with the blank U+2800 frame remaining ink-free.
VS15 requests text presentation;
VS16, keycap sequences, default emoji, joined pictographs, and OSC 66 sized text
retain font rendering and their existing fallback policies. The block cursor
reuses the source glyph's geometry or font role.

The Rust terminal grid owns grapheme continuation across output chunks. Unicode
17 segmentation and Unicode 18 string widths let ZWJ, skin-tone, and flag
sequences share a leading cell and its two-cell span. A one-cell glyph can grow
into the next cell within the current logical row, including in insert mode.
At the right edge the grid moves the complete grapheme when automatic wrap
can advance to a row with two available cells. Full-width soft wraps leave a
wide-character spacer in the old cell for reflow and logical copying. The grid
preserves the glyph's style, protection and hyperlink at the destination.
Width contraction or blocked growth retains the existing span.
Escape and C0/C1 controls end continuation, as do resize and buffer changes.
Each leading cell retains at most 63 extra scalars. The renderer and logical
selection consume the same grid span. Copying either half of a wide glyph
includes its retained source scalars once.
Devanagari, Bengali, and Gujarati virama conjuncts retain their Unicode 17
grapheme boundary across byte chunks, occupy the span from the Unicode 18
string-width table, and copy once when either cell is selected. ANSI style
boundaries preserve the grid cells while the shaping layer rejoins their text.

The terminal snapshot resolves bidirectional positions with Unicode 18
properties from ICU4X and the UAX #9 algorithm. Soft-wrapped rows share a
paragraph, including adjacent scrollback, and each physical row is reordered
within its occupied cell span. Paragraphs beyond 64 rows or 64 KiB use
logical display order. A base character and its attached scalars move together.
Directional marks at the left margin wait for the next printable cell across
output chunks. A terminal control boundary clears a pending prefix.

The owned row snapshots carry visual-to-logical and logical-to-visual columns
and directional parity for reordered rows. The application uses these
columns for the displayed cursor and Slint uses them for mouse hit testing,
selection, link feedback, and reporting cell and pixel coordinates. Editing,
cursor queries, and copied text use the grid's logical order. Adjacent strong
RTL runs and left-to-right Bengali, Devanagari, Gujarati, and Gurmukhi runs can
share a shaping item when their script, font attributes, and blink mode match. The
application checks that their logical order and text direction agree with the
resolved visual cells. The shared item preserves ANSI foreground colors as
styled spans and replaces the corresponding segmented text items. Terminal
punctuation is escaped before it enters the Markdown-based rich-text parser.
Mirrored punctuation uses ICU4X data. For a block cursor inside one of these
items, the application selects the existing shaped run by visual column.
Slint repaints the full run at its row origin with the cursor text color and
clips the result to the cursor cells, preserving the run's font attributes
and the row's DEC size transform. DEC-sized rows anchor text and selection
at the grid's left edge, which also anchors the cursor and pointer.

REP repeats the preceding printable Unicode scalar. Zero-width suffixes do not
replace the candidate, while C0 controls, escape/control sequences, and REP
itself clear it. Repeating a multi-scalar grapheme therefore repeats only its
last printable scalar.

The Hermes nested-output regression checks `⎿` and `↳` as single-cell paths in
the main and detached terminal, in both text modes. It keeps the original
characters, ANSI color, protocol columns and selection text.

ASCII remains batched. Same-style one-cell symbols can also share a shaping
run only when the bundled regular, bold, italic, and bold-italic Iosevka faces
all have the Latin cell advance for those code points. Real Parley regression
tests check coverage and advances; Slint compensates the measured difference
between symbol and primary advances with letter spacing. Style, font role,
hyperlink, wide-cell, and combining boundaries remain separate.
Every ordinary Text run measures its actual unwrapped shaping width. Its paint
box uses the larger of that width and its protocol cell span, capped at the
remaining pane width. A wide fallback glyph can therefore paint beyond a narrow
logical cell without being cut in half. Run origins, following columns, cursor,
selection, and copying continue to use the terminal model's cell coordinates.
The application build derives horizontal ink bounds for overhanging
private-use glyphs from regular and bold Maple Mono NF CN and for all 231
glyphs of AxSSH Nerd Font Fallback. The subset comes from Nerd Fonts v3.5.1
Symbols Nerd Font Mono Regular and fills the gap in the catalog's coverage.
The view passes the bounds and fallback selection to Slint. Both terminal
text modes center the ink and scale it uniformly to fit the measured cell.
The block cursor reuses the same bounds and font weight, with the subset
always drawn in regular weight. Powerline separators and OSC 66 sized text
keep their existing rendering paths.

The one-cell text forms of `⌘` and `⌃` share the 128-unit coordinate width of
arrows and Braille. Their stroke size follows the configured terminal cell,
and their advances remain one column. Text that explicitly requests OSC 66
sizing retains the font-rendered path. The shortcut font bridge supplies that
fallback and still resolves actual glyph coverage per normal, bold, italic,
and bold-italic style. It checks the selected family first, then captured
native Monospace and original Common/Han candidates, bounded background
discovery, and registered bundled fallbacks. The bridge caches eight family
names by selected family and font generation. Geometry and font rendering both
preserve protocol columns, input, and copied Unicode.
`crates/axssh-app/src/terminal_render/geometry.rs` independently generates bounded paths in
128-unit-wide cell coordinates for light, heavy, mixed-weight, double, single/double,
rounded, and dashed box drawing,
block elements, Powerline U+E0B0–U+E0B7, and single-cell circles including
`• ◦ ● ○ ◉ ◎ ◌ ◍ ◯ ⦿ ⏺`, U+25D0–U+25D5 and U+25F4–U+25F7.
The symbol paths also cover single-cell directional/return arrows,
tree connectors such as `↳` and `⎿`, all Braille patterns, and keyboard symbols.
Braille patterns draw 36-unit dots in a 128 × 192 view box. The dot centers
are 44 units apart horizontally and 48 units apart vertically.
The eight encoded bits determine which dots appear, and the blank pattern has
no visible ink. Concentric rings and partially filled circles use opposite
contour directions for their openings. Solid paths fit the full cell drawing
area and stroked paths reserve room for their stroke.
The paths preserve the source glyph's ANSI color and are reused by the block
cursor. Emoji presentation, combining sequences,
and OSC 66 sized text use the font path.
`TerminalGeometryGlyph` uses pixel-aligned run bounds and the resolved foreground
and shade opacity. Box strokes use the grid's measured advance for their
horizontal positions. This keeps vertical strokes in the same column aligned
across rows with different run lengths or ANSI styles.
Double strokes follow two parallel tracks. Mixed junctions join single strokes
to those tracks. Rounded corners meet the straight strokes on the cell edges,
and dashed strokes use evenly spaced marks across the grid.
Paths and text share the existing stable run models and optional static row
cache; selection, cursor, target highlighting, and preedit stay outside it.
`TerminalPaneGroup` binds its view through a tracked pane-row lookup so a
Settings update advances scalar typography together with those nested models.
The grid starts every run at its visual cell column. This shared cell
width and the configured
line-height percentage drive rendering, selection, cursor, and floor-based PTY
dimensions. Cursor snapshots normalize a cursor that lands on a wide-character
spacer back to the leading cell and carry a one- or two-cell cursor span, so a
Chinese glyph is not clipped by a one-cell overlay. Selection backgrounds are
published as fixed one-cell rectangles at the visual positions of selected
logical columns. `TerminalPane` computes one
content-space cursor-cell y position; the grid, pre-edit overlay, and native
IME proxy all consume it, while the pane clip is the only vertical overflow
boundary. Every pane bottom-aligns its complete terminal rows: partial height
stays above the first complete row, while space above the maximum row count
also remains above the grid. Only a pane below the three-row floor clips older
top rows. IME and pointer coordinates use that same origin. The pane group clips
every terminal surface to its assigned split
rectangle, and each pane also clips its grid, cursor, preedit overlay, and
transparent IME proxy so an undersized nested split cannot paint into a
neighbor or outside the workspace. The terminal batches the resulting resize
only after those metrics and its layout have settled.

The first Settings opening separately discovers local shells, system monospace
families for its option models, and known X-server installations on blocking
workers. Terminal fallback discovery does not open Settings or create its option
models. Reactivating the existing
singleton tab does not repeat those scans. Closing Settings drops discovered
system font and X-server option models while retaining bundled font choices and
the bounded in-memory shell list. Registered Fontique/Slint families have no
reliable unload API and remain process-wide; platform font/application/icon
databases and the allocator may also retain their own caches after AxSSH drops
its references, so process RSS is not expected to fall immediately.

`UiLanguage` is a config-owned policy storing `system` or a canonical bundled
locale (such as `en`, `fr`, `zh-CN`, or `zh-TW`). Schema v36 is unchanged; legacy `english`,
`simplified-chinese`, and `japanese` aliases still load, while unknown values
normalize to System. The config build script uses
`crates/axssh-config/build/languages.rs` to discover PO directories, validate
their `language.json` metadata, and generate a
static registry into `OUT_DIR`. English source has metadata without a PO.
The config layer owns locale matching, and the application bridge maps registry
names and transient indices to the Slint model; neither enumerates languages.

System selection tries exact locale/alias, script (explicit or inferred from
region), region, language, then English. Script incompatibility prevents a
Traditional Chinese system locale from selecting Simplified Chinese. `zh-TW`,
`zh-HK`, `zh-MO`, and `zh-Hant` select the bundled `zh-TW` catalog; `zh` defaults
to `zh-CN`. French, Spanish, German, and Korean use a language catalog across
regions; Portuguese defaults to `pt-BR`. A missing compatible script or language
still falls back to English. Russian and Ukrainian use separate `ru` and `uk`
catalogs. `en-GB` selects British display spelling; other English regions keep
the default `en` source catalog. Country and language identifiers are distinct:
`uk` denotes Ukrainian, while the United Kingdom uses `en-GB`.
Adding a catalog and metadata needs no language-specific Rust or
Slint branches. Language names stay in their native form; Follow system remains
a reactive Slint translation.

`crates/axssh-app/build.rs` embeds the PO catalogs through Slint's bundled-translations compiler;
no runtime PO parser, directory scan, external language pack, or translation
worker is added. The catalogs also own `settings-search` context entries for
`translations/settings-search.json`. `scripts/build_translations.py` generates
checked-in static search arrays indexed by the source row, so localized search
keeps stable English route IDs and avoids a per-row translation-table scan.
`build_zh_catalog.py` is retained as a compatibility command. The common validator
checks every bundled locale for missing/stale/empty/fuzzy entries, duplicate
keys, locale/plural metadata, and argument identities/counts; CI and release
preflight verify both catalogs and generated arrays. See the
[translation workflow](../translations/README.md).

Slint sends only a transient selector index for the current registry. The application bridge persists that
language in a dedicated blocking transaction before selecting the process-wide
bundled locale on the UI thread and updating all live main and detached
components. Ordinary Settings preview/save preserves the last committed language
so concurrent preview work cannot overwrite it. Remote terminal content, user
values, logs, and runtime technical error details are not translated or used as
translation keys.

The egui workspace embeds Fluent catalogs from `translations/<locale>/egui.ftl`
and resolves locales and aliases through the configuration registry.
`egui_preview/i18n.rs` shares the active bundle through the egui context and
falls back to English per message. After the background save commits, the
workspace replaces the bundle and relabels its macOS native menus on the UI
thread. Settings search matches active and English messages. Message IDs,
menu command identities, and shortcuts stay stable across locale changes.

Release automation owns distribution metadata, not application runtime state.
The release author creates an annotated date tag on the default branch. Its
first public tag uses `YYYY-MM-DD`; a positive same-day revision suffix
produces `YYYY-MM-DD-N`. The base date maps to Cargo/Debian
`YYYY.M.D` and macOS build `YYYYMMDD`; a revision maps to Cargo `YYYY.M.D+N`,
Debian `YYYY.M.D-N`, and macOS build `YYYYMMDD.N`, while macOS short version
stays `YYYY.M.D`. `scripts/release_version.py sync` updates the desktop manifest,
workspace lockfile, and macOS bundle metadata before the release commit.
Pushing a tag matching `20*-*-*` starts the Release workflow. That workflow
verifies the ref is an annotated tag and checks all version representations
before building; `scripts/release_version.py` remains the strict date and
metadata validator. There is no Create or Retry workflow, tag CI dispatch, or
polling chain. The release workflow builds Windows x86_64/ARM64, Linux
x86_64/aarch64, and arm64/x86_64 macOS binaries; it assembles a universal macOS
bundle and retains `assets/fonts/`, icons, and the independent license notices
in each applicable package. The Linux release jobs package each native binary
as TAR.GZ, DEB, and RPM. The package formats use the date metadata resolved
from the verified tag. CI independently checks, lints, and links the
Windows x86_64/ARM64, Linux x86_64/aarch64, and macOS arm64/x86_64 targets. Each
matrix job runs target-specific `cargo check`, strict all-target Clippy, and
`cargo build`; tests run only when the target is native to its GitHub runner,
so the Intel macOS job compiles but does not execute on an Apple Silicon
runner. Windows ARM64 uses the native `windows-11-arm` runner for both CI and
release packaging (`windows-aarch64` ZIP). A shared setup action initializes the
native Visual Studio developer environment and selects `clang-cl`, LLVM/libclang,
and Visual Studio VC paths before cache restoration;
these environment selections are included in the cache fingerprint.
CI writes the shared target-specific Cargo cache only after a
successful default-branch run; failed, pull-request, and tag jobs cannot save
it, while release jobs restore but never write the cache. The workflow does not read or package
`third_package/axshell`. Before publication, the workflow gives
`scripts/generate_release_highlights.py` only the checked-out tag history and
repository URL; the script returns Markdown, not application state or release
assets. Its curated, de-duplicated commit categories are passed as the Release
body prefix while GitHub-generated notes retain the full commit list.

`SessionStore` writes versioned profiles, non-secret group names, and a
`settings` object to the existing private `sessions.json`. It contains
separate normalized application and Terminal fonts, terminal size, line height,
text brightness, bold-color, optional semantic highlighting and its status color overrides, and mouse copy/paste preferences, scrollback, default PTY
    dimensions, local-shell choice and bounded discovered-shell cache, the macOS
    Option-as-Meta preference, sidebar/tab widths, session mask character,
    collapsed group-label character count, shortcuts, `ThemeSettings`, the
    non-secret X11 provider/path/launch/compatibility settings, SSH authentication
    method (including agent selection but no agent endpoint or identity), and the default
    remembered-password backend and interface-language policy. Application callers submit raw values through
    `AppSettingsInput`, grouped into appearance, terminal, workspace, and shortcut
    ownership domains. These inputs contain no Slint values and normalize into the
    same persisted `AppSettings`; they do not leak Slint values into the JSON
    schema. Schema version 25 adds the default-enabled
    `terminal_compact_rendering` and default-disabled `terminal_row_render_cache`
    fields. The former removes redundant per-run Slint items and default-background
    rectangles; the latter enables renderer-owned static row layers and can increase
    graphics memory. Schema version 26 adds independent focused and visible-unfocused terminal refresh caps as
    `focused_terminal_refresh_fps` and `unfocused_terminal_refresh_fps`, stored as 1-120 FPS with defaults of 60 and 4;
    missing or invalid values are clamped to that range. They cap the current
    presentation cadence on every renderer; software omits only the non-software
    sustained-output reduction and retains bounded latest-frame coalescing. The appearance field
    `terminal_cursor_blink` is default-enabled and remains backward-compatible
    when absent; disabling it keeps the focused cursor visible while leaving
    terminal/IME cursor state unchanged. The retired
    `terminal_partition_strategy` JSON field is ignored as an unknown field when
    older settings are loaded; it is no longer part of the settings schema or
    runtime state. Missing fields keep those defaults. Schema version 29 adds
    the optional per-SSH-profile `credential_vault_key_saved` marker for
    an app-generated encrypted-vault key; the old
    `credential_vault_key_in_keyring` name remains accepted when loading older
    profiles, and older profiles default it to false. New application settings
    default to `encrypted-vault`; selecting `system-keyring` remains an explicit
    opt-in. Schema version 30 adds a bounded `recent_workspaces` path list to
    the private session store; older files default it to empty, and the list
    contains no workspace contents or secrets. Schema version 31 replaces the
    SSH profile's X11 boolean with `off`, `untrusted`, or `trusted`; legacy
    `false` and `true` migrate to `off` and `trusted` respectively, and no X11
    cookie enters the profile.
    Schema version 27 adds
    `software_presentation` with stable `layer-images` and
    `damage-backing-store` values; missing or invalid values select the default
    damage backing store, while an explicitly saved `layer-images` value remains
    a compatibility fallback. Schema version 24 adds the `RendererPreference` field with stable
    `automatic`, `gpu`, and `software` values; missing or invalid values select
    Automatic. The preference is read before the first window and never switches
    an active renderer. Schema version 23 adds the
    `terminal_mouse_local_selection_priority` policy. The default and a missing
    legacy field select standard xterm mouse routing; an explicitly saved `true`
    retains local-selection-first behavior. Schema version 22 adds `terminal_text_brightness_percent`, stored from
    60 through 120 with a default of 100, and the default-disabled
    `terminal_semantic_highlighting` switch. Versions through 21 discard the old
    minimum-contrast field and migrate to 100 because there is no safe numeric
    mapping; saved semantic override colors remain available but inactive until
    enabled. Schema version 21 adds the system-aware interface-language policy;
missing or invalid values follow the system. Schema version 20 adds five optional
Terminal semantic color fields. Empty or invalid values follow the active ANSI
palette; non-empty values normalize to opaque `#RRGGBB`. The historical link/path
field remains persisted for configuration compatibility but is ignored by the
current renderer and Settings surface. Schema version 19 adds the SSH SFTP default-directory fields;
missing remote values default to `~` and an empty local value means the
platform home directory. Schema version 18 adds the default-disabled
    `copy_selection_on_select` preference; older files preserve their existing
    right-click behavior. Schema version 16 adds the collapsed
    group-label character count; `0` means Full name and missing values retain
    the default of two characters. Schema version 15 adds the independent application font; older files default it to
JetBrains Mono without changing their Terminal font. Schema version 14 replaces
flat SSH-only profile fields with an explicit tagged
`ConnectionProfile::{Ssh,Telnet,Serial}`; legacy flat profiles migrate to SSH,
and only that variant can contain trust or credential references. Schema version
13 adds `terminal.option_as_meta`; missing values from prior files
remain `false` so Option continues to produce native characters and IME/dead-key
input by default. Schema version 12 replaces the legacy
`credential_stored: true` profile marker with
`credential_storage: "system-keyring"`; profiles without a remembered password
omit that field. The alternative encrypted-vault record is stored separately in
the private application configuration directory and never includes its vault
password. Display strategy
is persisted independently as System, Light, or Dark; the selected color family
is AxSSH, Solarized, Arctic, Tokyo, Ember, Forest, or Custom. The fixed
families supply independent Light/Dark semantic palettes; when a palette
resolves Dark, it uses one shared axshell-compatible ANSI-16 table while
retaining palette-specific terminal background, default foreground, and
selection colors. Custom stores
separate Light and Dark sets of 13 canonical `#RRGGBB` or `#RRGGBBAA` semantic
UI/terminal-default colors. Schema version 11 splits the former combined modes:
Solarized Dark becomes Dark plus Solarized, while a legacy Custom palette is
assigned to its matching Light/Dark side and the other side receives a safe
AxSSH default. Theme normalization keeps Light surfaces light and Dark surfaces
dark, requires 4.5:1 contrast for text, focus/accent and status roles, requires
3:1 for essential borders, and repairs unsafe terminal foreground/selection
combinations with same-side defaults.
Schema version 10 promotes legacy profile group values into a normalized,
de-duplicated group list so empty groups and group renames can be persisted.
Schema version 9 migrates the former terminal color scheme into its matching
fixed theme so an upgrade preserves the prior appearance. Shell discovery runs
when Settings is first opened (and is merged into the in-memory settings); the
next explicit settings save persists the bounded list. Earlier migrations retain the schema version 7 compact 220px sidebar
default and the schema version 8 `*` mask default without overwriting custom
values. Passwords, passphrases, private-key contents, terminal output, tab
runtime IDs, child processes, and workers are never serialized.

The config domain rejects control characters and applies shared character
limits to profile names, hosts, usernames, private-key paths, host-key
fingerprints, serial identifiers, and group names. A store contains at most
1,024 profiles and 256 groups, and `sessions.json` is capped at 8 MiB before
deserialization and after encoding. Every deserialized profile and every store
save passes the same domain validation. Private configuration and vault writes
create a hidden, same-directory UUID temporary file with `create_new`, Unix
mode `0600`, and regular-file verification; the guard removes it on any write
or replacement failure. File sync, atomic platform replacement, final private
permissions, and parent-directory sync remain part of the commit, and no fixed
`.tmp` path is followed.

The expanded session sidebar remains available even with no saved profiles so
its blank-area context menu can create an empty group or add a first server.
Manual collapse switches it to the narrow rail, which keeps Local Shell and the
same row/list context menus available. Settings and About remain in the platform
menu and shortcuts instead of the rail.

`crates/axssh-app/src/app/view.rs` sends both validated Light and Dark sides of the selected
palette to `crates/axssh-app/ui/theme.slint`. System leaves the standard-widget
`Palette.color-scheme` as `ColorScheme.unknown` so Slint follows the runtime
platform palette; manual Light and Dark modes set it explicitly. One
`resolved-dark` selects the matching palette side, standard-widget direction,
custom AxSSH surfaces, and terminal ANSI palette. Theme state tokens name
dividers, frame/control borders, focus, hover, and selected surfaces so shared
components do not reinterpret base colors independently. Application menus
use `FlatActionMenu` and consume these exact Theme colors on Windows, Linux,
and macOS. The macOS screen menu remains an AppKit system surface. The theme
also owns type scale, spacing, radii, standard workspace geometry, Settings
control dimensions, editor widths, and overlay sizes.
`crates/axssh-app/ui/components/themed-combo-box.slint` owns every in-app selection control that
requires exact AxSSH colors. Its control surface, popup, hover and selected
rows, focus border, chevron, and scroll indicator consume semantic `Theme`
tokens rather than the Slint widget palette. It preserves the bounded string
model, current-index, selected callback, keyboard navigation, outside-click
close behavior, and combobox accessibility contract. Other standard widgets
continue to use the synchronized Slint `Palette`.
`crates/axssh-app/ui/components/flat-action-menu.slint` owns application menu surfaces, labels,
separators, disabled states, hover, and scrolling, including desktop titlebar,
terminal, session, SFTP, and text-edit menus. At most ten rows are visible at
once. Up/Down and Home/End skip separators and disabled actions, Enter/Space
activate, and Escape/outside click close. Recent workspaces open a themed
submenu by hover, click, or Right; Left closes it and restores parent focus.
Both panels share one popup lifetime, so pointer input can return to the parent
menu. Existing touch owners route right presses so left selection and file
dragging stay local.
`MenuActions` carries stateless UI helpers only; the Rust callback scans at most
128 model rows and retains no UI model. Recent workspace rows use fixed action IDs
and bounded indices, so path labels cannot become menu commands. Secret fields
offer Paste only.
Terminal and transfer menu models depend on stable scalar action state, so
output or progress snapshots do not replace the rows of an open menu.

`crates/axssh-app/ui/components/flat-text-edit.slint` owns non-secret multiline editing in the
filename-filter settings. It keeps TextInput selection,
IME, keyboard editing, and cursor-visible scrolling, and routes editing actions
through the same themed menu instead of the standard TextEdit's native menu.

`crates/axssh-app/ui/components/elided-controls.slint` owns the shared single-line text-button
presentation contract. `ElidedLabel` measures the configured font separately
from its visible elided label and exposes `natural-width`, `line-height`, and
`overflowed`; it creates a bounded, wrapping full-text tooltip only when the
label actually overflows. `ElidedButton` keeps the standard Slint `Button` as
the focus, keyboard, enabled, pressed, accessibility, and click owner. Its native
paint is transparent; the passive `ActionButtonSurface` and measured label provide
the visible control, with an enclosing hover observer that leaves clicks to the
standard button. SFTP action buttons use the same surface while retaining their
own context-menu and keyboard routing. Both use a 32px minimum height, 12px
horizontal and 6px vertical content padding, 16px icons and a medium text weight
from Theme. Buttons grow vertically for taller fonts, and constrained labels
retain elision. Ordinary actions have a light border; primary and selected
actions use accent tints, with distinct hover, pressed, focus and disabled states.
SFTP toolbar buttons retain 2px top/bottom breathing room, and icon/text groups
are centered together. Callers pass display `text`, optional `tooltip-text`,
independent `accessible-name`, `enabled`, and `clicked()` explicitly. Icon-only
buttons keep their purpose-specific tooltips. Button preferred width reserves
the overlay label's measured natural width plus its configured horizontal
padding, as well as the platform widget's minimum; typography and padding have
shared parameters and Theme defaults. Explicitly constrained buttons remain
shrinkable and show the same overflow tooltip. Session headings/field labels,
Settings labels, dropdown values/options, menu labels, SFTP columns, dialog
labels, and empty-input placeholders share `ElidedLabel`; placeholders pass
only their instructions, never editable or secret values. Labels above overlapping
pointer handlers let Tooltip observe hover without claiming clicks or focus.
`ElidedTooltipContent` derives minimum, preferred, and maximum dimensions from
the same bounded text measurement and internal padding; actual size follows
those constraints.
Slint 1.19.1 wraps custom tooltip content in its standard frame. The content
uses the application tooltip background, border, and text tokens at the exact
outer frame size, so the standard widget surface is fully covered and cannot
introduce a platform-colored strip. Its outer size follows the same content
limits for long paths, multiline summaries, and short labels.
These UI-local values do not
cross into Rust, persistence, diagnostics, workers, or transports.
`crates/axssh-app/ui/components/flat-text-input.slint` owns the matching theme-native single-line
control for non-secret Settings, session-editor, and management-dialog fields.
It keeps native cursor placement, selection, IME, keyboard focus, accessibility,
and the standard Copy, Cut, Paste, Select All shortcuts and edit context menu.
All three text wrappers use `crates/axssh-app/ui/components/editing-text-input.slint` as their
shared TextInput primitive. Its stateless `TextEditing.handle-key` callback
passes only a KeyEvent; `crates/axssh-app/src/app.rs` registers it once for each main/detached
window using a weak handle. `crates/axssh-app/src/app/text_editing.rs` derives a single edit
policy from the focused input's platform, input type, read-only/single-line
properties, and IME preedit state. macOS physical Control (`meta` in Slint)
maps A/E, B/F, H/D, and multiline P/N to standard paragraph, grapheme, deletion,
and visual-line events. Shift preserves the native selection anchor for ordinary
movement. Windows/Linux events and macOS Command/Option shortcuts retain native
handling. Secret inputs retain local clipboard/select-all guards even before
callback registration; the adapter rechecks their policy and suppresses selection
extension. Recognized deletion in read-only fields and added actions during
composition are consumed without editing. The adapter uses the pinned
i-slint-core 1.19.1 focus/item event boundary to call only the focused TextInput,
avoiding global redispatch, terminal routing, or a second text/cursor/undo store.
Slint upgrades must verify that boundary and rerun Unicode, reverse-selection,
undo, IME, and protected-clipboard regressions.
`crates/axssh-app/ui/components/secret-text-input.slint` is the separate password-only control
for SSH passwords, vault passwords, and private-key passphrases; it deliberately
allows paste from its context action but does not inherit ordinary selection or
copy/cut behavior. Numeric inputs remain
standard `SpinBox` controls so their range and increment semantics are not
reimplemented.
`crates/axssh-app/ui/components/settings-controls.slint` consumes those tokens to provide the
shared Settings glyph, navigation, page, compact right-aligned field, row,
toggle, shortcut, action header, fixed search field, and result row primitives.
Setting rows keep a stable title and metadata column while standard controls use
one theme-configured height. `SettingsPage` provides the common detail scroll
container, while the longer Appearance, Terminal, and About pages retain their
equivalent page-local scroll containers.
`crates/axssh-app/ui/settings.slint` owns the shared draft behind its read-only
`SettingsViewState` boundary, the non-persistent selected category/search
query, and a bounded result list generated by the application bridge. It
coalesces edits into an immediate in-memory preview. Closing its tab starts the
separate close-to-save transaction; the category layouts live in
`crates/axssh-app/ui/settings/*.slint` with only their relevant local draft properties and
callbacks.
`crates/axssh-app/ui/settings/appearance.slint` separates Display mode from Color palette and
uses one shared `ThemePaletteEditor` component for the Custom Light and Dark
fields, preventing the two editors from drifting structurally.
`crates/axssh-app/src/app/view.rs` maps the current settings theme into the Slint global and
re-renders only the active terminal snapshot when its resolved colors change. Terminal rendering
uses the resolved default foreground, background, and selection colors while
retaining ANSI 16/256/true-color semantics. When explicitly enabled, its bounded
semantic overlay only changes eligible plain visible cells and derives distinct
success, information, warning, and error colors from the active terminal palette
unless a normalized Settings override is present. URL/path targets remain at
their terminal foreground and are indicated only by the transient Cmd/Ctrl
underline. The single foreground
pipeline resolves ANSI/indexed/true color, bold-color selection and inverse,
chooses the optional semantic foreground, and finally applies the configured
0.60-1.20 HSL-lightness factor once. Factor 1.00 preserves every non-dim resolved
foreground exactly. `dim` multiplies that final factor; backgrounds, selection,
and cursor colors bypass the adjustment. A coalesced appearance refresh is
scheduled after all Slint settings properties are applied. A theme refresh never
resizes a PTY, sends worker commands, or changes SSH/local-shell lifetimes.
The default compact terminal renderer publishes separate, merged non-default
background and decoration spans, draws text without a transparent per-run wrapper,
and retains the legacy item tree behind a Settings switch for A/B comparison. The
independent row-cache switch applies `cache-rendering-hint` only to static row
backgrounds, text, and decorations. Selection uses a stable per-row overlay with
one fixed logical-cell fill per selected column; selection changes rebuild only
that bounded overlay model, and geometry never comes from mixed Unicode text
advances. Cursor blink, target
feedback, and IME/preedit remain outside that layer. Compact and non-compact text content also keeps both fixed subtrees
allocated and toggles visibility when the setting changes, avoiding a full row
item-tree rebuild. Skia and FemtoVG can retain a row image;
the software renderer has no equivalent layer cache, and the option is therefore
disabled by default until CPU and graphics-memory measurements justify it.
The official Skia 1.19.1 renderer removes destroyed components from
`layer_cache` alongside the image, path, and text caches in
`free_graphics_resources`. This releases cached terminal rows while the window
is still open.
The terminal grid uses one bounded Slint repeater over `TerminalRenderLine`
values. Rust keeps the outer line model and nested run/background/decoration
models stable. `TerminalSnapshot` carries the changed visible row indexes, so a
partial output update renders and notifies only those rows; first frame,
viewport geometry changes, full damage, and render-key changes use the bounded
full-row fallback. There is no application-owned tile or partition model and no
second row repeater. The `Software block rows` setting is only a bounded backend
hint (1-16 terminal rows, default 4); it does not change the Slint row model or
the sidebar/tab layout. This keeps the UI geometry and interaction overlays on
one row coordinate system; it does not claim that a row model update becomes a
framebuffer partial present. The upstream `TermDamage` path in `TerminalModel`
remains responsible for producing the changed-row list, while Slint's own
renderer continues to visit its retained item tree and track internal dirty
regions.

The Slint 1.19.1 winit software backend forwards individual physical dirty
rectangles. The local copy in `vendor/i-slint-backend-winit/` carries the
window and softbuffer presentation patches. The macOS `softbuffer`
CoreGraphics backend keeps one persistent CPU framebuffer and partitions its
presentation surface into safe Core Animation layers. `TerminalPane` reports
terminal pane geometry in logical coordinates; the backend converts it to
physical pixels. Inside those pane regions, horizontal layers cover the full
pane width and vertical boundaries fall on the configured number of terminal
row heights. The pane reports only the complete top-aligned rows beginning at
its top edge; the fractional bottom remainder stays in fallback space.
Sidebar, tab, and unreported space use the fallback
256×128-physical-pixel grid. `present_with_damage` maps Slint's physical
rectangles to intersecting layers; each selected layer gets a fresh, owned
`CGImage` containing only its rows, while unchanged layers retain their prior
immutable images. This keeps Core Animation safe to read after a transaction
commits without cloning or color-converting the whole framebuffer for a small
terminal update. First frame, resize, Retina scale change, surface invalidation,
and restore reset buffer age and submit every layer. The backend checks the
container scale before rendering or presenting; a scale change rebuilds geometry
and forces that same full submit. The winit bridge invalidates the surface on
occlusion and submits an empty-damage frame when a new buffer still needs its
first present. This is a CPU-only presentation path; it does not impose an
application FPS cap. A large dirty region can still refresh all layers, and the
Slint API and terminal ownership boundaries remain unchanged. GPU/Metal still
clips Skia drawing to dirty regions but presents its drawable as a normal full
drawable, so it should be measured separately.

On Windows, returning keyboard focus also invalidates the winit renderer and
requests a redraw because a covered Win32 window may lose its visible pixels
without receiving an occlusion event. The Win32 softbuffer surface resets its
buffer age on invalidation, so software rendering redraws and presents the
entire window before returning to partial damage updates. Other renderer paths
retain their usual redraw behavior.

The undecorated-window edge-resize path in `vendor/i-slint-backend-winit/`
caches a `ResizeDirection` on `CursorMoved` whenever the window is undecorated
and resizable, and a left press with a cached direction calls
`drag_resize_window` without dispatching that press into the scene. The locked
winit 0.30.13 Windows backend sets a `dragging` flag when posting
`WM_NCLBUTTONDOWN`, returns early from further drag requests while the flag is
set, and clears it only on `WM_EXITSIZEMOVE`; upstream issue 4821 documents a
missed exit notification leaving window drag dead for the process lifetime.
The local backend patch blocks Windows edge resize while maximized or
fullscreen, checking both cursor movement and the current native state on
press. A blocked press clears the cached direction, restores the default cursor,
and continues normal Slint pointer dispatch instead of entering native resize.
Normal Windows resizing and non-Windows behavior are unchanged. The desktop package's
integration test `crates/axssh-desktop/tests/window_resize.rs` deliberately includes the backend's
private resize source through the application's locked dependencies, without
adding a public application API; existing native CI test steps
run these regressions without the backend's standalone GUI test harness.
The guard prevents this known trigger only; it cannot heal an already stuck
process (restart once), and Windows native move/size behavior still requires
real-machine verification. Upstream sources are recorded in
`docs/project-implementation-tracker/research.md`.

The winit backend treats `CursorLeft` on a native Wayland surface as a
pointer cancellation. During a title-bar move the compositor takes pointer
focus and may consume the button release. The adapter clears its pressed
state and dispatches the exit to Slint so the next click is hit-tested
normally. It identifies Wayland from the native window handle, so XWayland
keeps the X11 pointer handling.

The patched `softbuffer::Surface::damage_support()` exposes the native
presentation contract without changing the `present_with_damage` call. Windows,
Wayland surfaces with `wl_surface.damage_buffer` (protocol version 4+), X11
XShm, and Core Graphics tiles report direct rectangle/tile handling. Web reports
bounding-rectangle upload, KMS reports driver-dependent handling, and X11 Wire,
older Wayland surfaces, Orbital, and Android report a full-frame or lock-time
fallback. The winit software bridge uses that capability to avoid building a
damage list when the backend cannot consume it. This keeps the application
damage model reusable while making platform-specific savings explicit; the
macOS `SoftwarePresentationMode` remains macOS-only.

The macOS `SoftwarePresentationMode::DamageBackingStore` setting switches only
this Software presentation boundary to the default lower-CPU `CALayerDelegate`
path. `LayerImages` remains an explicit compatibility fallback. If
`AXSSH_EXPERIMENT_CA_BACKING_STORE` is present, truthy values select the
damage backing store and all other values select the layer-image path for that process. Both
the saved setting and override are consumed before surface creation. The default path preserves
the existing pane/fallback layer geometry and ordering. Each layer retains a
synchronized CPU backing store; present copies only its intersections with the
physical damage list and calls `setNeedsDisplayInRect` in layer points. On
macOS, tile-local top-left framebuffer rectangles are converted to the
standalone layer's bottom-left coordinate system; the delegate applies the
inverse conversion to the Core Graphics clip before reading pixels. It then
makes an independently owned image for that clipped rectangle and draws it into
the layer context. Delegates are retained beside their layers and cleared before
rebuild or destruction. The
`setContents(CGImage)` path remains available for direct A/B and visual
fallback. The backing-store path does not promise zero-copy composition: Core
Animation may still copy or color-convert its backing store, so Retina/resize,
stale-pixel, tearing, CPU, and sample results remain release acceptance checks.

The pane geometry bridge is enabled only for the macOS Software renderer. It
keeps a bounded, window-keyed logical geometry hint rather than terminal,
session, or SSH state. Pane movement and notice/grid-clip changes republish the
affected geometry; a native scale-factor event republishes every region using
the new physical scale. Closing, returning, or failing to create a detached
window unregisters its layout. Application locks are released before Slint or
softbuffer calls. During rendering, the CoreGraphics surface reads only the
layout generation once per buffer/present cycle and clones the region snapshot
only when the generation or layer scale requires a rebuild. Other renderers do
not run the presentation-layout revision, timer, or callback path.
Runtime terminal geometry and user choices remain in versioned `AppSettings`;
the Theme global remains a visual resolver rather than a persistence owner.

## Staged scope

The current application validates and persists SSH, Telnet, and Serial profiles;
confirms per-profile SSH host fingerprints and reads the user's OpenSSH
`~/.ssh/known_hosts` as a bounded shared trust source; authenticates SSH with transient
passwords, local private keys, or a bounded runtime SSH agent; provides bounded remote SFTP and local metadata
directory browsing plus regular-file downloads into the selected Local files
directory for an authenticated SSH Tab; and owns multiple independent transport or
local-shell terminal tabs, including duplicate targets. New-session editing and the singleton Settings
workbench remain visible workspace tabs; only short-lived trust and secret
prompts remain overlays. The following remain
separate steps:

- richer known-hosts administration beyond the shared parser, including an in-app
  revoke/replace UI and system-wide policy editing;
- richer SFTP conflict resolution and cross-process edit recovery;
- persisted workspace restoration beyond the bounded in-process reconnect policy;
- richer full-screen terminal compatibility and mouse reporting.

## Terminal media ownership

`crates/axssh-app/src/app/platform_support.rs` serializes a persistent arboard clipboard on the UI thread and reports failures. Linux clipboard ownership remains alive until event-loop exit. OSC 52 revocation clears both model/application pending requests; read payloads are checked before Base64 formatting, and the complete response is sent atomically through the transport's bounded raw-data paste queue without adding paste markers. Queued writes revalidate the original connection generation and current permission epoch, including a disable/re-enable cycle.

`crates/axssh-media/src/media.rs` owns bounded PNG encoding and private temporary files. `crates/axssh-app/src/app/terminal_media.rs` owns clipboard attachment intent, session/generation tokens, audio settings persistence and small `MediaSnapshot` values. Legacy transcription/configuration remains compatible internally, but the terminal and settings pages expose no manual recording/transcription entry. The CLI owns speech recognition. PNG encoding, file I/O/destruction and persistence run on workers; Slint never receives stream/device handles. Audio settings remain serde-defaulted and preserve older stored transcription fields.

`crates/axssh-media/src/audio.rs` owns CPAL input lifecycle. An owned recording request precedes permission/device access; a shared semaphore lease stays with the physical worker until its stream closes, including async cancellation. A fixed native block and bounded callback queue avoid callback allocation, waits, logs and file I/O. A worker uses rubato FFT anti-alias resampling/channel adaptation and emits roughly 20 ms signed s16le packets into an eight-packet queue. Overflow terminates capture; no unbounded audio backlog is retained. Graceful stop drains the final input/resampler frames, removes filter delay and pads only the final packet. Matching hardware formats are preferred. macOS AVFoundation permission completion returns through a oneshot; unsafe code is confined to the Apple constant/block lifetime contract. CPAL remains pinned at 0.17.3 to preserve the existing macOS deployment floor.

`crates/axssh-media/src/audio/transcription.rs` retains the legacy bounded local transcription API and its cancellation tests. It is independent of automatic recording and has no terminal entry. The automatic bridge neither invokes a recognizer nor matches a CLI name, command, version or terminal output. Local Shell programs use native operating-system recording directly.

`crates/axssh-transport/src/ssh/worker/media.rs` opens separate authenticated SFTP/exec channels; it never sends PNG or PCM through the PTY. Uploads create exclusive UUID attachment directories/files, enforce private modes and acknowledge all chunks before returning a path. Worker-owned directories are cleaned before transport shutdown.

`crates/axssh-transport/src/ssh/worker/media/automatic.rs` owns the standard recording bridge. After host-key verification and authentication, the terminal worker prepares a unique Linux PulseAudio/pipewire-pulse source with a private FIFO before opening the shell. Preparation has a five-second deadline and handles disconnect; an unavailable audio service does not prevent normal SSH use. `SshTerminalSettings` carries owned X11/audio configuration, and the shell requests `PULSE_SOURCE`. The helper also selects the user's default input to handle rejected environment requests, affecting other default-input clients. It subscribes to standard source-output events and snapshots source identity plus `Corked: no`; a running source device alone does not trigger capture. Only non-paused streams on the owned source start CPAL. Idle/paused/closed streams stop it and discard queued PCM. Preparation failures stay quiet; failures after recording demand emit a bounded MicrophoneUnavailable event, validated against the original connection attempt before updating status, while SSH stays usable. [PulseAudio recording semantics](https://github.com/pulseaudio/pulseaudio/blob/master/src/pulse/def.h), [pactl interface](https://github.com/pulseaudio/pulseaudio/blob/master/src/utils/pactl.c)

Only validated numeric PCM settings and a generated source name enter the fixed POSIX helper. Control parsing is bounded, attachment jobs remain separately bounded, and only one bridge may own the host microphone. EOF/TERM reclaims owned helper children, module and FIFOs; the old default is restored only if still owned. Auxiliary tasks receive explicit shutdown and deadline joins before transport reclamation; total worker shutdown has a 20-second bound within the application’s 25-second exit budget. Remote cleanup after lost transport cannot be guaranteed. No second SSH implementation, listening audio server, remote installer, credential persistence or reference-project coupling is introduced.

Linux native CI/release builds require libasound2-dev; Windows desktop permissions and macOS packaged-app TCC remain platform concerns. Remote automatic forwarding currently supports Linux PulseAudio/pipewire-pulse clients, including ALSA defaults routed through Pulse; direct hardware access and other remote operating systems require different system audio support. FIFO/module behavior, permissions and device selection still need real remote/device acceptance.
