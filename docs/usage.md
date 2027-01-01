[简体中文](usage.zh.md) · [Project README](../README.md)

# Using AxSSH

## Start the application

AxSSH requires Rust `1.95.0` or newer and a desktop environment supported by eframe. From the repository root, run:

```bash
cargo run --locked
```

### Connect from the workspace

Start the [workspace](development.md#run-the-desktop-application) and choose a saved connection in the sidebar. SSH supports passwords, private keys and SSH agents. In **Edit Server**, enter a new password to save it in the configured credential store. To pin a host, expand **SSH options** and enter the SHA256 fingerprint you verified with the server administrator. **Trust once and connect** in the connection prompt applies to that connection. Changed or revoked system host keys still block the connection.

**New Server** and **Edit Server** open workspace tabs. Switching tabs keeps the draft. **Save** follows the form, updates the sidebar and closes that editor. **Cancel** discards its draft. Select **Private key** under **Authentication**, then use **Choose a key** to fill the path from keys detected in `~/.ssh`. You can also enter a path manually. Expand **SFTP** to edit default directories and per-server transfer limits.

Choose **Telnet** or **Serial** when creating a connection. Telnet sends data in plain text. For Serial, use **Find serial ports** and select the device, or enter its port name. Set the baud rate, data bits, stop bits, parity and flow control before connecting. After an unexpected terminal disconnect, AxSSH retries the same saved connection with increasing delays. Closing its tab or pane stops the retries.

Click **+** at the right of the tab bar to find a saved connection or open **Local Shell**. Press Enter to open the sole search result. Drag tabs to reorder them and scroll over the tab bar to see overflow. Hover over a tab to read its full title and connection status. Tab width follows the workspace setting, and terminal titles can update from the running shell.

Drag blank space in the tab bar to move the window. To open a local shell, SSH terminal, or SFTP tab in its own window, choose **Window > Move tab to new window**, click the overlapping-window button on the tab, or drag the tab clear of the bar and release it. The session stays connected and active transfers continue. Press Escape during a drag to cancel. Click the return button or use the native window close control to bring the tab back. On macOS, **Window > Return tab to main window** also brings it back. Use **Close Current Tab** or its shortcut to close the tab and disconnect its sessions.

Moving a split terminal between windows restores focus to its last focused pane. On macOS, the separate window shows the connection icon, current pane title, and session controls alongside the native window buttons. Drag between the connection icon and the session controls to move the window.

In a terminal tab, use the two split buttons next to **+** or choose **Pane > Split Right** or **Split Down**. The shortcuts are `Alt+Shift+L` and `Alt+Shift+J` (Option on macOS). Each split opens a new local shell or an independently authenticated SSH session from the same saved profile. Click a pane to focus it before splitting it again. Drag the divider to resize, or double-click to restore equal sizes. The **×** in an added pane closes only its session. Splits and their sizes travel with the tab when it moves to a separate window and back.

Exiting the outermost local or SSH shell closes its pane. When the last pane exits, AxSSH closes its tab or separate window. The main workspace stays open for other sessions and saved connections. If a connection drops unexpectedly, the pane stays open and shows the reconnection controls.

The SSH terminal pane or SFTP tab shows connection progress. When AxSSH needs you to verify the host fingerprint, enter a password or key passphrase, or unlock the credential vault, it opens a dialog in that tab’s window. The primary action sits at the lower right beside **Cancel**. Press Esc to cancel. SFTP drop confirmations use the same button layout.

Use the macOS system menu bar or the in-window menu bar on Windows and Linux. **File** creates saved SSH servers and groups. **Edit** follows the focused text field or terminal. In a terminal, **Select All** selects only visible text. **View** toggles the sidebar, focuses connection search with `Cmd/Ctrl+Shift+L`, and toggles full screen. **Pane** opens a local shell with `Cmd/Ctrl+Shift+T` or switches between an SSH tab and its SFTP companion. **Window** switches or closes tabs and can minimize the window.

**File > Import OpenSSH Configuration** defaults to `~/.ssh/config`. Enter a path or drop one configuration file into the window, then choose **Preview**. Review the listed aliases, destinations, authentication methods, and skipped entries. **Import** adds the reviewed sessions to the sidebar. AxSSH assigns a unique name if the alias already exists.

In a connected SSH terminal, choose **Pane > Run Remote Command** or use the terminal's context menu. The context menu is also available in detached windows. Check the destination shown in the panel, enter a command, then choose **Run**. The panel shows stdout, stderr, and exit status and marks output truncated at the 64 KiB capture limit. Choose **Cancel command** or press Escape while it runs to cancel the command channel.

In a connected SSH terminal, choose **Pane > Port Forwarding** or use the terminal context menu. Select local forwarding (`-L`), remote forwarding (`-R`), or a dynamic SOCKS5 proxy (`-D`). Enter `0` for an automatically assigned TCP port. The dialog lists the actual listening endpoints and lets you refresh the list or stop a listener. TCP listeners request the loopback address on the listening side. Closing the SSH pane releases its listeners.

Open **Pane > Forwarding Manager** or press `Cmd+Shift+F` on macOS or `Ctrl+Shift+F` on Windows and Linux. The **Saved server** selector shows the same server icons as the tab bar’s **+** menu. Choose a server and use **New Rule** beside **Saved rules** to add a rule even while the server is offline. The **SSH session** selector lists connected terminals for that server, including split panes and detached windows. **Refresh**, **Start**, and **Stop** act on the selected session. Saving a rule changes future connections. Enable **Start on connection** to start the rule automatically, including when a workspace restores an SSH terminal. The shortcut is editable in **Settings > Shortcuts**.

Right-click a server in the sidebar and choose **Edit** to set **Forward SSH agent** and **X11 forwarding**. Choose the local X server under **Settings > X11**. Saved changes apply to newly connected SSH terminals. Hover over the SSH tab or the connection icon in a detached window to see the X11 status and any failure reason. The shell remains available if forwarding is refused. SSH agent forwarding failures appear in the affected pane.

Select a server or named group in the sidebar and choose **File > Export Selected to Clipboard**. The default shortcut is `Cmd+Shift+E` on macOS and `Ctrl+Shift+E` on Windows and Linux. The menu item requires an exportable selection. **Copy Server** and **Copy Group** in the sidebar produce the same format.

Choose **File > Import from Clipboard** in the main window to add a copied server or group. The default shortcut is `Cmd+Shift+I` on macOS and `Ctrl+Shift+I` on Windows and Linux. AxSSH accepts exports from both current and previous releases, adds new saved entries, and renames conflicts with **Copy**. Saved passwords and trusted host fingerprints stay with the source installation. Open an imported server from the sidebar when you are ready to connect.

In the main window, choose **File > Open Workspace** to enter a path, or select a saved path under **File > Open Recent Workspace**. Confirm the switch to replace the current tabs and windows once the file passes validation. If a recent file fails to load, AxSSH shows the error, removes its history entry, and leaves the current workspace open. **Clear Recent Workspaces** in the submenu clears the history. **Save Workspace** updates the current file and asks for a path on the first save. **Save Workspace As** writes the layout to a chosen JSON file. AxSSH can read workspace files from the Slint release.

AxSSH checkpoints layout changes and saves again on quit in its private `egui/workspace.json`. On restart it restores tab order, active tabs, split layout and focus, separate windows with their saved sizes, and SFTP directories. Local shells start fresh with the saved visible terminal text. SSH and SFTP reconnect through normal host-key verification and authentication. Running shell processes, SFTP transfer queues, and exact window positions are outside the workspace snapshot. AxSSH egui has no fixed limit on open sessions, including multiple connections to one server. Workspace files still limit the layouts they can store. If a layout exceeds those limits, automatic checkpoints keep the last successfully saved layout. **Settings > Workspace** controls sidebar width, tab width, and the mask character used in sidebar addresses. AxSSH remembers the sidebar mode and which groups and servers you collapsed. It restores them at startup. On first launch, the sidebar and its groups start expanded. Opening a saved workspace keeps your current sidebar state.

To open the Settings tab on macOS, choose **Settings** in the application menu at the top left, just below **About**, or press `Cmd+,`. On Windows and Linux, use **Edit > Settings** or `Ctrl+,`. Invoking Settings from a separate session window brings the main window forward. Search across categories in the active language or in English. Select **Save** to write edits to the shared configuration or **Revert** to discard them. General offers all 12 bundled languages and **Follow system**. Saving applies the language to Settings, menus, tabs, the sidebar, session forms, SSH prompts, terminal context menus, and SFTP controls. Theme, icons, and widths also update after saving. Newly opened terminal and SFTP tabs use saved defaults. The release frontend uses the remembered password storage preference.

Choose **AxSSH > About AxSSH** on macOS, **Help > About AxSSH** on Windows and Linux, or **About** at the bottom of Settings. The page shows the app icon, version, build revision, interface, transport, runtime and license. It also opens the issue tracker or the local log folder. **Copy diagnostics** copies build and system information to the clipboard without including logs, paths, or connection data.

**Help > Keyboard Shortcuts** opens **Settings > Shortcuts** to view fixed shortcuts and change the bindings for opening Settings, new SSH servers, clipboard import and export, the sidebar, SSH/SFTP switching, and terminal copy and paste. Terminal copy and paste default to `Cmd+C` and `Cmd+V` on macOS, and `Ctrl+Shift+C` and `Ctrl+Shift+V` on Windows and Linux. Text fields use the standard system editing shortcuts. With the default terminal bindings, `Ctrl+C` sends an interrupt even when text is selected. On Windows and Linux, plain `Ctrl+V` also goes to the shell. When the clipboard is empty, release `V` while holding `Ctrl`.

To paste a screenshot into a terminal, use the terminal paste shortcut, **Edit > Paste**, or **Paste** in the terminal context menu. Local Shell pastes the path of a private PNG. SSH uploads the PNG on the same authenticated connection and pastes its remote path. The server must support SFTP. Attachments are limited to 4096 × 4096 pixels and 16 MiB per PNG. The initiating pane keeps its file until the session closes. At the Codex prompt, paste the image to try attachment recognition. From a shell, use the pasted path as the argument to `codex -i`.

Hover over an SSH or SFTP tab or the status dot in a detached window to see the SSH round-trip time and last update. The status dot changes colour with latency, and the tooltip reports when a reading is pending, timed out, expired, or unavailable. The focused connection in the foreground window is sampled every 10 seconds, and other connections every 30 seconds. Split tabs show the root session's reading.

In **Settings > Terminal > Refresh rate**, set the **Foreground refresh limit** and **Background refresh limit** for terminal output. Terminal output refreshes when it changes. During a continuous stream, AxSSH batches updates up to the active limit. The defaults are 60 FPS in the foreground and 4 FPS when you switch to another app. Switching tabs, panes, or AxSSH windows keeps the foreground rate. Hidden tabs coalesce their output without waking the window for text alone. Turn off **Limit background refresh** to use the foreground rate in both cases. Saving applies the changes to open terminals.

The egui terminal aligns box borders and block elements to the cell grid. To check single, double, heavy and rounded borders alongside joined emoji, run `cat crates/axssh-app/src/app/terminal/box_samples.txt` from the repository root in a terminal at least 32 columns wide.

In the foreground, AxSSH briefly groups redraw fragments to reduce jumps of the visible cursor. At 60 FPS, it waits for about 16.7 ms of quiet, with a cap of about 33.3 ms from the first fragment. Terminal programs that use synchronized output mark their own frame boundaries.

In a running local or SSH terminal, scroll to browse history and drag with the left button to select characters. A single click focuses the pane and clears the selection. For a double-click or triple-click, keep the pointer in the same character cell of the same pane.

- Double-click a word to select it. Double-click a separator such as a comma to select that character. A matched bracket selects the enclosed range with its brackets.
- Double-click a recognized HTTP(S) URL or printed Unix path to select the full target. For example, `./src/main.rs:42:7` selects `./src/main.rs` when you click the path.
- Triple-click to select the visible part of the logical line. Words, targets and logical lines can span rows wrapped by the terminal. Copying joins soft wraps and preserves hard line breaks when the selection crosses them.

By default, right-click opens the menu for copy, paste, or **Select visible text**.

New output preserves the selection while its rows stay the same. Changes to those rows, scrolling to a different part of the terminal, or changing the grid size clear it.

In **Settings > Terminal > Mouse**, enable **Right-click copy or paste** to copy a selection or paste when there is no selection. **Copy selection on select** copies completed selections and makes a plain right-click paste even when text is selected. **Shift+right-click** always opens the AxSSH menu. Saving applies these options to open terminals, including splits and detached windows.

When a program such as tmux or Vim enables mouse reporting, it receives mouse clicks, motion, and wheel input according to the mode it requests. Hold **Shift** to scroll history or select text. With **Local selection priority** enabled, mouse buttons act locally by default, and holding **Alt/Option** sends them to the program. Wheels still follow the terminal's requested mode.

Hover over an OSC 8 link to see its destination, then left-click to open it. For links recognized from plain text, hold **Cmd** on macOS or **Ctrl** on Windows/Linux while hovering and clicking. HTTP(S) links open in the default browser. A click on a remote directory opens it in the SSH session's SFTP browser. A remote file link without a source position selects the file in its parent directory, where it can be opened with a double-click.

In an SSH terminal, AxSSH recognizes printed Unix absolute paths such as `/var/log`, OSC 8 `file://` links, and relative paths such as `./error.log` when the shell reported a working directory for that output through OSC 7 and the reported host matches the connection.

The system input method places its candidate window near the cursor in the focused terminal pane. Composition appears inline, and the session receives the text once you confirm it.

The egui terminal includes font fallbacks for legacy computing graphics, mathematical symbols, less common Han characters such as `𠮷`, and Emoji such as `🫠` and `🫨`. Box drawing, block elements, Braille and Nerd Font symbols also use bundled glyphs. How closely adjacent glyphs meet depends on the font and display scale. [Bundled fonts](../assets/fonts/README.md)

Emoji are in color by default. Under **Settings > Terminal > Text > Emoji appearance**, choose **Monochrome** to use the terminal foreground color. Plain text variants such as `♥` and `♥︎` retain their text appearance. Supported combinations such as `♥️`, `👍🏽`, `🇨🇳`, and `👩‍💻` draw within their terminal cells. Selection and copying still use the original text.

The egui terminal draws Sixel and OSC 1337 images. Local shells and SSH terminals also enable Kitty Graphics for programs such as Codex CLI. See [Terminal graphics](#terminal-graphics) for the supported commands and SSH setup.

Double-click a file in either SFTP pane or focus it and press Enter to use the operating system’s default application. Common images, text, PDFs, office documents, audio and video are supported. Local files open in place. Remote files up to 8 MiB open as randomly named temporary copies. Changes are never uploaded. Each tab keeps the last eight copies and attempts cleanup on disconnect. Use Download for larger files or permanent copies. Executables, shortcuts and symbolic links cannot be opened directly.

Run `python3 scripts/axssh-img.py photo.png --width 24` in a local or SSH terminal to display an image using OSC 1337. Both the [script](../scripts/axssh-img.py) and the image must be on the machine running the command. It supports small PNG and common JPEG files up to 768 KiB and 1024 pixels per side. Choose a width of 1–32 columns. Try a plain shell first if tmux or another program filters escape sequences.

The expanded sidebar shows each group's server count and places the saved server name, system icon and masked address on one row. Hover over a server for its full connection details or over a tab for its title, protocol and connection status. Use the arrow beside the server to show or hide its open tabs, then click a tab row to switch to it. Right-click a tab and choose **Close tab** to disconnect. The compact sidebar shows the system icons and tab numbers. The same right-click actions are available in both modes. Click a group to select it and toggle its children. Switching to a tab for another server highlights that server. Drag the divider to resize the expanded sidebar. **Search connections...** matches groups, servers, addresses, tab titles and numbers such as `#2`. Clearing search restores the previous disclosure states.

Right-click the sidebar list background to create a group or SSH server. Group rows offer Add Server, Copy Group, Duplicate Group, Rename Group, and Delete Group. Deleting a group moves its servers to Ungrouped. Server rows offer Connect, Open SFTP, Copy Address, Copy Server, Duplicate, Edit Server, and Delete Server. Copy Server and Copy Group produce AxSSH JSON with credential references and host fingerprints removed. The SSH editor saves the name, group, host, port, username, and authentication method. To change the connection identity of a server with a remembered password, select **Remove saved password on save**. Deletions ask for confirmation. Press Shift+F10 on a focused sidebar menu target to open its menu.

When creating a new SSH server, select **Save & connect** to open a terminal after the profile has been saved. If all session slots are in use, **Save** remains available.

If AxSSH cannot remove a saved password, the **Delete Server** dialog stays open. Restore access to the credential store and click **Delete** again, or choose **Delete server profile only**. The second option removes the sidebar entry and may leave the saved credential on this device.

AxSSH picks server icons automatically after a successful SSH or SFTP connection. For example, macOS 14, 15, and 26 use the Sonoma, Sequoia, and Tahoe icons. A Darwin kernel version alone uses the generic macOS icon. Windows 10 and 11 use separate icons when the product name is available. Windows Server 2003, 2008, and 2008 R2 have dedicated icons and other Windows Server versions share an icon. Recognized Linux distributions use their own artwork, including when the remote system only provides the distribution name. Saved detections are reused, and a manually assigned icon takes priority.

In **Edit Server**, use **SFTP directories** to choose where new SFTP tabs open on the remote and local sides. Leave either field blank to use that side's home directory. Enter a full path for a different local directory. **SFTP transfer limits** can override the global bandwidth and per-tab concurrency settings for this server. A bandwidth limit of zero is unlimited.

Right-click a saved server and choose **Open SFTP** to browse remote files on the left and local files on the right. Double-click a folder, use Back, Forward or Parent directory, or click the path to edit it and press Enter. Hover over a shortened path or filename to read it in full. Each pane can show dotfiles with **Hidden**, copy its current path and refresh its list. **Load more** shows any remaining remote pages. Check rows to select files and folders, or use the header checkbox for all visible, loaded entries. Cmd/Ctrl-click toggles a row and Shift-click selects a range. **Upload** and **Download** copy the selection to the other pane’s displayed directory. Right-click a local file or folder for **Upload**, or a remote one for **Download**. Right-clicking a selected item transfers the selection. Right-clicking an unselected item transfers only that item. Folder uploads create the relative directories needed by the files they find.

In the remote pane, choose **Path actions > New Folder…**, check the destination, enter a folder name, and choose **Create**. If you are still viewing the destination, its file list refreshes after creation. Windows drive paths appear as `G:\work` when displayed or copied. The address bar accepts pasted paths such as `"D:\Program Files\Project"`.

The local list refreshes as downloads finish. The remote list refreshes after an upload batch changes its destination. AxSSH groups nearby download completions into one refresh and keeps the draft in the address bar when refreshing the same directory. Use **Refresh** to see changes made by another application or client.

Both file lists use this computer’s system icons for folders, symbolic links and file types. A built-in icon appears while the system icon loads or when it is unavailable.

For supported remote files, use **Edit remote file** to open a private copy. Save in the default app, then choose **Upload changes**. AxSSH checks that the remote file still matches the version you opened. The local copy is retained if uploading fails or when you choose **Close edit**.

After an SFTP disconnect, choose **Reconnect SFTP**. Use **Recover transfer** to resume from a recorded checkpoint on the same tab. Quitting the application preserves available checkpoints for the restored workspace. If publication may already have completed, inspect the destination before retrying.

Drag either divider to resize the panes. **Transferring** lists queued downloads by name as soon as you submit them, with progress, estimated speed and ETA when available. **All tasks** offers batch pause, resume and cancel. **Transferring** clears the active rows when the batch ends. **Failed** and **Success** show the most recent 100 results for the tab. Hover over a failed row to see the transfer or scan error. For **Keep both**, **Success** shows the name and path actually used on disk. Use the **…** menu to clear the recorded outcomes. The toolbar sizes the filters to their labels and counts. When the row runs short of space, pause, resume and cancel are available under **All tasks**. Close the tab to disconnect and cancel the active batch.

Scroll over the transfer rows or drag their scrollbar to reach the remaining tasks. The toolbar and column headings stay in place.

When an upload or download finds an existing destination file, the SFTP tab opens a dialog with the destination path and **Skip**, **Keep both** and **Overwrite** at the bottom. **Apply to this batch** reuses that choice for the remaining conflicts. Esc skips the displayed file. Choose **All tasks > Cancel** in the dialog to cancel the batch.

Drag a file, folder, or selection onto the opposite file list to start a batch. To upload items from Finder or another system file manager, open the destination directory in the SFTP tab, drop the items into the window, and confirm the server and directory with **Upload**.

In **Settings > SFTP**, use **Transfer Filters** to turn filtering on or off, include platform defaults, and enter custom filename patterns. Enter one pattern per line, such as `*.tmp`. AxSSH skips matching files and directories during uploads and downloads, including within selected folders. Save the settings to apply them to the next batch in any open SFTP tab. The file lists continue to use each pane’s **Hidden** toggle.

> This branch uses egui. Some desktop OSC effects, voice attachments, and drag-out to the OS file manager have not been migrated. The detailed notes below also describe the previous release; use the workspace instructions above for the current branch.

## Create and connect to a session

Use the arrow beside a server to expand or collapse its open connections. The server keeps that setting when you switch sidebar modes or fold its group. Click the server row to open a new connection, or choose a child row to switch to its tab. In the compact sidebar, child rows show tab numbers and reveal their titles on hover. The sidebar search also matches open connection titles and expands matching results under their server.

1. Choose **File > New Server**, press `Cmd+N` on macOS or `Ctrl+N` on Windows
   and Linux, or right-click blank sidebar list space and choose **New Server**.
   Change this shortcut in **Settings > Shortcuts**.
2. Choose **SSH**, **Telnet**, or **Serial**, then enter the fields for that
   protocol. SSH accepts host, port, username, and password, private-key, or
   **SSH agent** authentication. Its per-server **X11 forwarding** field offers
   **Off**, **Untrusted (-X)**, and **Trusted (-Y)**; new profiles default to
   Trusted to preserve the previous enabled behavior. Telnet accepts host and port and displays an unencrypted
   transport warning. Serial accepts a port name, baud rate, data bits, stop
   bits, parity, and flow control. AxSSH lists detected ports when the editor
   enters Serial mode; use **Refresh** after a device is attached, or enter a
   path/name manually. In the SSH-only **SFTP directories** section, set the
   remote and local directories that new SFTP Tabs should open first; `~` and
   the platform home directory are the defaults.
3. Save the session, then select it in the session navigator. For a new SSH
   profile, **Save & connect** saves the profile and immediately starts the
   normal host-key flow. The editor password is optional: leave it empty to
   save the profile without a password, or use a non-empty value once for that
   connection. Select **Save password (optional)** to persist it. A save with
   an encrypted-vault selection accepts an empty vault password: AxSSH generates
   a per-server random unlock key, stores it in the protected system credential
   store, and uses it only to unlock the encrypted record. The key is never
   shown; the OS may request authorization when saving or reading it.
   Opening the same saved session more than once creates
   independent terminal tabs with separate connections and output. Each SSH Tab
   can independently wait for host-key confirmation or authentication; the
   security prompt always belongs to the active Tab, and switching Tabs
   preserves the other pending prompt.
4. For SSH, compare the displayed SHA-256 host-key fingerprint on the first
   connection
   with a trusted source before confirming it. A changed key requires another
   explicit confirmation and should be investigated before acceptance.
5. For SSH password or private-key authentication, enter a transient password or private-key passphrase when prompted. A
   private-key passphrase is never persisted. To remember an SSH password,
   first choose **System credential store** or **Encrypted application vault**
   in **Settings > General**. The password prompt starts with that choice, and
   its **Save password in** menu can override the backend for this prompt.
   Select **Save password (optional)** to save after successful authentication.
   A requested encrypted-vault save with an empty vault password generates a
   hidden per-server unlock key in the protected system credential store; a non-empty
   vault password remains a user-managed vault record. Existing user-managed
   vault records still ask for their vault password, while generated records
   unlock in the background without showing the key.
   Password, vault-password, and passphrase fields cannot be copied, cut, or
   selected, and are cleared after a submitted secret is accepted or the prompt
   is cancelled.
   RSA private keys and RSA agent identities are supported for compatibility
   with existing servers.
   Closing a probing or pending-authentication Tab cancels or discards only that
   Tab's connection flow.
6. For **SSH agent**, AxSSH uses the agent available when the connection starts
   and does not show a password or passphrase prompt. Unix and macOS read the
   current `SSH_AUTH_SOCK`; Windows uses `SSH_AUTH_SOCK` when set, otherwise the
   default OpenSSH agent named pipe. The profile stores only the authentication
   method, not the socket path, identity comments, public keys, private keys, or
   passphrases. AxSSH tries at most five identities within one 30-second agent
   authentication timeout and releases the agent connection when authentication
   finishes or is cancelled. A locked agent may show its own system confirmation.
   If the agent is unavailable, empty, times out, or every offered identity is
   rejected, unlock or update the runtime agent and reconnect the Tab. Host-key
   confirmation remains mandatory before every first or changed-host connection.

Choose the local server under **Settings > X11**. macOS offers Auto, XQuartz,
MacXServer, and Custom; Windows offers Auto, VcXsrv, Xming, and Custom; Linux
offers System DISPLAY and Custom. AxSSH locates known providers through the
macOS application database or the Windows executable search path and Program
Files and displays the detected locations in Settings. For a nonstandard Windows
installation, select **Xming** or **VcXsrv** and enter the complete `.exe` path
in **X server executable**, for example `D:\Tools\Xming\Xming.exe`. Leave it empty
to retain automatic discovery; paths in these fields need no surrounding quotes
or command-line arguments. **Custom executable** remains a separate setting for
the Custom provider. Optionally enter a UTF-8 `.xlaunch` file in **XLaunch
configuration**, saved with **Start no client**. AxSSH imports its server
settings and additional server parameters, including fixed or automatic display
selection; it does not need XLaunch.exe or start programs from the file. A file
that disables access control also requires the explicit compatibility option
below. Leave the configuration path empty to search the actual Xming/VcXsrv
program folder first, then the system Desktop and Documents folders if the
program folder has no candidates. Discovery is nonrecursive. One candidate is
used automatically; for several candidates, select one under **Detected XLaunch
configurations** or enter its path. A manually entered path takes precedence;
no candidates retains AxSSH's usual provider arguments. Discovery is bounded;
too many files or an oversized directory requires an explicit path.
These Windows overrides apply to the explicitly selected provider, not Auto.

Trusted (`-Y`) forwarding keeps first-X11-
application startup enabled by default: opening an SSH shell only asks the
server for forwarding and never starts a local X server. Untrusted (`-X`)
forwarding asks the local X server to generate a short-lived restricted
authorization after host-key verification and SSH authentication but before the
X11 forwarding request, so it may prepare or start the selected local server
before the shell opens. It never falls back to no-auth or a real trusted cookie.
The trusted mode still requires an exact
`MIT-MAGIC-COOKIE-1` from `xauth`; XQuartz and system X.Org/Xwayland should use
this mode. **Allow local
connections without X authority** is off by default and should be enabled only
when needed for MacXServer or an AxSSH-started VcXsrv/Xming instance. Those
compatibility launches are loopback-only; the Windows servers receive `-ac`
only after this explicit choice.

Trusted forwarding validates the incoming application's X11 cookie before
reading local display settings, probing sockets, running `xauth`, or launching
the local server. A wrong cookie, a cookie from another SSH connection, or an
incomplete/timed-out handshake closes only that graphical channel. A program
that holds the correct cookie, including a background program, can still start
the local server. This isolates forwarding authorizations; it cannot identify
the remote process's user. Server-side `X11UseLocalhost yes` restricts access to
the server's loopback interface, rather than isolating users on that server.

The remote SSH server must also allow X11 forwarding, normally through
`X11Forwarding yes` and a usable server-side `xauth`. AxSSH does not change
`sshd_config`. A remote empty `DISPLAY` means that the forwarding request was not
established, commonly because `sshd` rejected it. If local preparation fails when
the remote graphical application opens, AxSSH rejects that graphical channel;
the shell remains connected and reports X11 as unavailable. An untrusted
authorization expires after 20 minutes; use Trusted only for remote programs
you trust with full access to the local X display.
Closing the Tab cancels every active X11 relay.

Telnet traffic, including any login text entered in the terminal, is sent
without encryption. AxSSH does not fill Telnet credentials. A Serial scan only
reads the operating system's available-port metadata; it does not open a port,
send probe bytes, toggle modem lines, or guess communication parameters. After
you explicitly connect, AxSSH scans again and uses saved USB vendor/product and
serial-number metadata to follow a device whose OS port name changed. Missing
or ambiguous matches are rejected so you can select the intended device.

Right-click a group to add a server, copy or duplicate the group, rename the
group, or delete it. The New Group and Rename Group dialogs focus the name field
on open. Rename Group selects the current name so typing replaces it. Press
Enter to save or Escape to cancel. Right-click Ungrouped to add a server.
Right-click a server to copy its address, copy its AxSSH configuration, or duplicate it. An SSH
server also provides **Open SFTP** to open a dedicated SFTP Tab without creating
a terminal shell; Telnet and Serial servers keep that action disabled. The same
server menu can still connect, edit, or delete the profile; edit reuses the same
session editor.

Choose **File > Import from Clipboard** to import a versioned AxSSH export. The
default shortcut is `Cmd+Shift+I` on macOS and `Ctrl+Shift+I` on Windows and
Linux. Select a group or server in either sidebar mode, then choose **File >
Export Selected to Clipboard**; its default shortcut is `Cmd+Shift+E` on macOS
and `Ctrl+Shift+E` elsewhere. Both shortcuts are configurable in **Settings >
Shortcuts**. Export reports a status message without changing the clipboard
when no persisted group or server is selected.

**Copy Server** and **Copy Group** write versioned AxSSH JSON to the clipboard.
The export is limited to 256 KiB and 128 servers and excludes profile identity,
remembered-password references, and trusted host-key fingerprints. Import only
adds profiles: it assigns new UUIDs, resolves name/group conflicts, and clears
credential references and host trust again before persistence. It never imports
a password, vault password, private-key passphrase, or trusted-host decision.

Changing an SSH host or port
clears the confirmed host-key fingerprint, so the new endpoint must be trusted
explicitly on its next connection. Switching an SSH profile to Telnet or Serial
removes its remembered SSH credential reference. The session editor never shows
a saved password; leaving the field blank preserves it. Renaming a profile or
changing its host, port, or username also preserves the saved password because
the credential is keyed by the profile's stable UUID. A newly entered password
can be used once by **Save & connect**, or persisted by selecting **Save
password (optional)** and a backend. An encrypted-vault save with an empty vault
password uses a hidden per-server unlock key held in the protected system
credential store. Changing the default in **Settings > General** only
initializes future storage selections and does not migrate the backend referenced
by an existing SSH profile.

Choose **Pane > New Local Shell** or the Local Shell control to open an
independent local terminal. Close a terminal with its tab control or **Window >
Close Current Tab**.

With an SSH or SFTP Tab active, choose **Pane > Switch SSH/SFTP Tab**. The
default shortcut is `Ctrl+M`; change it in **Settings > Shortcuts**. From an
SSH Terminal without a companion, the command creates a dedicated SFTP Tab
immediately after it. From a standalone SFTP Tab, it creates an SSH Terminal
immediately before it. Each new Tab repeats the normal host-key and
authentication flow with its own SSH transport. Once paired, using the command
in either Tab only activates its companion. Closing either Tab leaves the other
open and clears the pairing, so a later command can create a new companion.

The SFTP Tab opens only the `sftp` subsystem: it never allocates a PTY or
terminal shell. The upper area keeps remote and local file browsers side by
side with matching Name, Size, and Modified columns. Drag the vertical divider
to change the two browser widths, or double-click it to restore equal widths.
Drag the horizontal divider to resize the files and Transfers areas;
double-click it to collapse or expand Transfers. Both dividers participate in
Tab focus and accept the matching arrow keys, Home, and End. Enter or Space
performs the divider's double-click action. The layout remains while switching
Tabs in the current application run and returns to its defaults after restart.
The individual file-table columns are not resizable in this phase.

When there are no transfer records, Transfers stays as a compact bar so the file
browsers keep the available height. After a transfer appears, use the bar's
chevron to expand or collapse the transfer list; the horizontal divider remains
available for manual sizing.

Each browser's title row makes **Download** (remote to local) or **Upload**
(local to remote) the primary action. Its arrow shows the direction, and a
selection adds the number of selected entries to the label. The action is
available only with a ready selection and destination. **Refresh** uses an icon;
copy path and remote **Edit** remain secondary controls when there is room.
**Hidden** includes dot files in that browser: it stays in the title row on wide
panes and moves to the status row on narrow panes.

Both path rows place **Back**, **Forward**, and **Parent directory** buttons
before the current path and a **Path: Settings** gear at the right. The path
fills the remaining width. A fitting path is shown in full;
otherwise only the middle is replaced by `…`. Both ends are retained whenever
space allows, with roughly three quarters of the retained characters reserved
for the tail. The display uses the actual font width and updates on resizing
or font changes. Hover an abbreviated path to see the complete path.

Click the path, or choose **Edit path** in the gear menu, to edit the complete
path. Press Enter or choose **Open** in that menu to navigate; Escape returns
to the current path. `Cmd+L` on macOS or `Ctrl+L` on Windows/Linux also starts
editing while a path control has focus. The gear menu includes **Copy current path**, **Back**, **Forward**,
and **Parent directory**. Copying and navigation use the complete path;
the displayed ellipsis never becomes part of a filesystem target.

Windows local paths use the familiar drive or network-share format, such as
`D:\software\Xming` or `\\server\share`, in display, editing and copying.
The internal `\\?\` prefix remains only when needed to preserve a special path's
meaning. Directory refresh, history and transfers retain the canonical path;
remote addresses are displayed as returned by the server.

Back and Forward follow that browser's visited directories; Parent directory
opens the parent of its currently displayed path, even if the previous visit
was elsewhere. A successful parent navigation can be reversed with Back. The
parent control is disabled at the filesystem root and while a directory is
loading.
Refresh reloads the displayed directory without changing
Back or Forward history; Forward becomes available after going Back.

Enter an absolute path, a path relative to the
current directory, or `~` in the remote browser through **Edit path**, then press Enter or **Open**; double-click
a folder to enter it. The remote browser starts at the SSH profile's configured
default directory. The local browser starts at its configured directory (or the
platform home directory when that value is empty), and reads only bounded file
metadata.
Use **More** to release the next 250-item
local page or request the next bounded remote page. Click **Name**, **Size**, or
**Modified** to sort either file list; the default is newest Modified first.
Remote pages show the server's first available batch, up to 250 rows, so a slow
connection does not have to fill a page before displaying files. **More** may
remain available until the next request confirms the end of the directory.
Uploads and downloads use up to 16 concurrent 64 KiB chunk requests per file;
this is separate from the number of simultaneous files configured in Settings.
Progress updates are throttled to 100 ms, and unchanged file rows retain their
models during transfers. Remote editor operations run in a bounded background
queue so browsing and cancellation remain responsive.
Long names are elided to the available column width; hover an elided name to
see the complete name with wrapping. Rows use the target platform's file-type icon when one is available
and a built-in folder, link, or generic-file icon otherwise.

Double-click a regular file in the local pane to open the current snapshot entry
with the platform's default application. Directories continue to navigate and
symbolic links are not opened. AxSSH verifies the opened file's platform identity
outside the UI thread, copies that exact handle into its private bounded cache,
and opens the completed read-only snapshot. Replacing the original path after
validation cannot redirect the open request.
Set the maximum size of this local-open snapshot under **Settings > SFTP**
(default 512 MiB; 1 MiB to 20 GiB for a finite limit). Set 0 to remove both
the per-file limit and the private cache byte quota. The cache quota grows to
fit any finite per-file limit. Opening large files still requires enough local
disk space and copying time; 0 may use substantial disk space.

Right-click a local row to open a file or folder, reveal a non-link entry in its
local folder, or upload the selected files and folders. The local and remote list checkboxes,
including their header controls, update the active SFTP Tab's selection before a
menu action runs.

Right-click a remote file or folder and choose **Download**. Right-clicking an
unselected row first makes it the only selected row; right-clicking a selected
row keeps the current multi-selection, so the menu action applies to that
selection. Each file is written into
the current **Local files** directory; directory downloads recursively preserve
their selected directory tree. Existing local files are never overwritten.
Discovery streams the tree through a bounded queue and waits for space as files
finish, so large folders are not truncated by file-count, depth, or batch-size
caps. Unreadable, unsupported, or explicitly filtered entries are reported while
other files continue. Normal SFTP transfers have no client-imposed per-file size
cap. Server and operating-system limits still apply and are reported for the
affected file.

The directory row remains active until discovery has finished and every child file has reached a terminal state; its final summary includes failed, skipped, or cancelled children.

SFTP transfers can omit generated system files. In **Settings > SFTP**, enable
**Filter system files** to use the current platform preset (macOS includes
`.DS_Store`, `._*`, `.Spotlight-V100`, `.Trashes`, and `.fseventsd`; Windows and
Linux have their corresponding common metadata names). Add one custom filename
pattern per line; `*` matches any characters. The same filter applies to local
uploads, system file-manager drops, remote downloads, and every level of recursive directory
transfers. **Restore platform defaults** clears custom patterns and re-enables the
platform preset; settings changes follow the normal Settings draft/save flow.

The Transfers area has separate **Transferring**, **Failed**, and **Success**
pages. Select active rows with their checkboxes to pause, resume, or cancel
them in a batch from the right side of the **Transferring** page bar. These
actions share the page bar instead of reserving a separate row. Pause/resume preserves the downloaded prefix through the live worker and continues from that offset. AxSSH also saves a private checkpoint for accepted file transfers. After reconnect or application restart, the queue can show **Ready to resume**. AxSSH verifies source metadata, the owned partial file, and the SHA-256 digest of the confirmed prefix before continuing. Download resumes read the remote prefix before appending. Upload resumes reuse only the matching AxSSH temporary file and truncate writes that were not acknowledged. A changed source or prefix stops the transfer and asks for a fresh transfer. An uncertain remote publish remains for manual inspection. Each SFTP Tab runs at most two

active transfers at once by default; **Transfers per SFTP tab** in
**Settings > SFTP** changes this limit from 1 to 16. **Global simultaneous
uploads** changes the process-wide upload limit from 1 to 32 (the default is
8); additional files wait in the queue or are subject to the existing transfer
state. Cancel removes unverified partial content, including a file published just
before cancellation wins. Cancelling a waiting recovery marks its checkpoint as
cancelled and removes its partial content on the next authenticated SFTP worker.
Completed local downloads remain in the chosen directory.
Closing the SFTP Tab cancels and joins pending discovery, subsystem-opening, and
active download work before closing the browser and SSH transport.

Every transfer row prefixes its filename with **Upload** or **Download**,
including queued, in-progress, failed, cancelled, and successful records. The
progress column continues to show the percentage or terminal result such as
`Uploaded` or `Downloaded`.
When an upload finds a remote file with the same name, a dialog offers **Skip**,
**Keep both**, or **Overwrite**. **Apply this choice to this upload batch** uses
the same choice for the remaining files in that upload/drop batch. Skip appears
as a completed `Skipped` transfer. Overwrite requires server support for atomic
replacement; if the remote file changes during the upload, it fails and leaves
the existing file intact.

Right-click an active transfer for its applicable Pause, Resume, or Cancel
action. Right-click a failed, cancelled, or successful record to remove it, or
to reveal its local source or downloaded file when that path is available.
After a remote folder creation, upload, deletion, rename, or external edit upload succeeds, AxSSH
refreshes **Remote files** when that pane still shows the affected directory or
an ancestor. After a download succeeds, it likewise refreshes **Local files**
when that pane still shows the destination directory or an ancestor. Changes
completed while a listing is loading are coalesced into one follow-up refresh;
navigation to another directory is not interrupted. Failed, cancelled, and
skipped operations do not trigger an automatic refresh.
Uploads can still target the current remote directory while that same directory
is refreshing. Navigation to another remote directory pauses new uploads until
its destination is known. Returning to an SFTP Tab keeps the loaded Local files
selection, including after an SFTP reconnect. Changes made to the displayed
local directory by Finder, Explorer, or another local program trigger a fresh
listing. Use **Refresh** when a filesystem, such as a network mount, does not
deliver change notifications.
An unexpected SSH or SFTP subsystem disconnect is detected even while the
browser is idle. Reconnection restores the last displayed remote directory (or the Tab's
initial target if no page loaded yet); unfinished transfers are not replayed.
Directory permission errors stay on the current connection. A password prompt
or host-key confirmation may still be required by the normal SSH security flow.

The remote row context menu offers **Download**, **Rename**, and **Delete**
(directory deletion is non-recursive). **Rename** accepts one selected entry
and opens a dialog with its current name; Enter confirms and Escape cancels.
On an unselected row, file actions select only that row. Rename is
disabled on a selected row when multiple entries are selected.
Right-click a remote row or empty space in the remote list and choose **New folder**
to create a folder in the displayed directory. Enter a single folder name and
confirm. AxSSH refreshes the list after success. The empty-space menu also
offers **Refresh**. The directory
toolbar retains **Edit** in the system-associated application. Edit downloads
a private local copy and opens the program associated with its extension on
Windows, macOS, or Linux. AxSSH has no built-in SFTP editor. Text encodings and
binary bytes are preserved. **Settings > SFTP > Remote edit file limit (MiB)**
controls both downloaded and saved copies (default 4 MiB, range 1–64 MiB).
Files above the configured limit can use the normal Download/Edit/Upload workflow. Set file
associations in your operating system; a launcher failure is reported, and
AxSSH never falls back to an internal editor.

Saving the local copy uploads changes after a 500 ms debounce. **Auto upload**
is on by default and applies to all files edited in this tab; turn it off to use
**Upload changes** for the file shown in the edit status bar. Repeating Edit for
the same remote file reopens its existing local copy, preserving pending changes.
Each tab supports eight edited files. **Show local copy** reveals the copy in the
system file manager. **Stop editing**, disconnect, reconnect, or closing the tab
ends monitoring; the copy remains available, and reconnect does not replay an
old edit. Up to 128 copies are retained in the application cache's `sftp-edit`
folder. Preserve needed files and remove old copies there if that limit is reached.
Saving under a different local filename does not change the watched file or
remote destination; upload that new file through the normal upload action.

Before uploading and again before publishing, AxSSH checks the original remote
size/mtime. A conflict or failed upload retains local changes and pauses automatic
retries; **Upload changes** can retry a transient failure. The server must support
`posix-rename@openssh.com` for atomic replacement; otherwise the original remote
file is retained. These checks cannot detect a remote rewrite that preserves both
size and timestamp, and there is no three-way merge or cross-process edit recovery.
The local toolbar uploads all selected files and folders.
Dragging a selected local row carries the current selection; dragging an unselected
row carries that row. Local files and folders, or files and folders dragged from a
system file manager such as Finder, Windows Explorer, or a Linux file manager,
dropped onto Remote files upload to the current remote directory. Folder uploads recursively discover regular
files, preserve relative paths, and create needed remote directories. Empty folders
without eligible files do not create a remote directory. Upload discovery streams
through a bounded queue and waits for capacity, without arbitrary file-count,
depth, or batch-size caps. Links, unreadable entries, and explicitly filtered
names appear in the result while scanning continues. Normal SFTP transfers have
no client-imposed per-file size cap; server and operating-system limits still
apply and are reported for the affected file.
Dragging a remote file or folder onto Local files queues a download
into the current local directory. Completed downloads remain there and never
open automatically. On macOS, dragging a remote regular file can
also be dropped into Finder as a native file: AxSSH downloads it only after the
target accepts the drop. Returning that same drag to its originating AxSSH SFTP
window downloads it into the Local files directory that was visible when the
drag started. Folders, links, and filtered entries retain the in-app drag
behavior; Finder-to-Remote uploads are unchanged.

## SSH tools

In the main window, select a connected SSH terminal pane. Use **Pane > Run Remote Command** to send a single command to the remote shell over a separate SSH exec channel. The result shows stdout, stderr and the server's exit status when available. Each terminal runs one command at a time. AxSSH captures up to 64 KiB and allows up to 60 seconds after opening the channel. **Cancel command** and closing the dialog close the channel. A remote process that survives channel closure can keep running. Commands never run again automatically after reconnecting.

On Windows and Linux, choose **Pane > Port Forwarding**. On macOS, choose **Pane > Port Forwarding** from the system menu bar. The action is available only while the active pane is a connected SSH terminal.

Each saved SSH server can hold up to 16 forwarding rules. A successful start in **Port Forwarding** records the rule when space is available. Open **Recent forwarding rules** in that dialog to fill the editable mode, listen endpoint and destination. Dynamic SOCKS5 entries restore the local listen port. Disabling an active rule from that dialog stops the selected rule. Saved rules survive application restarts and are cleared from server exports.

Choose **Pane > Forwarding Manager** or press `Cmd+Shift+F` on macOS and `Ctrl+Shift+F` on Windows/Linux to open or switch to the forwarding page. You can change the shortcut in **Settings > Shortcuts > Forwarding Manager**. If the default shortcut is already assigned in an older configuration, the existing assignment is preserved and Forwarding Manager starts with no shortcut. The table shows each rule's server, mode, listening endpoint, destination, connection state and enabled state. Changes to **Enabled** are persisted to the server profile and take effect on the next SSH connection. Hover over the **Forwarding Manager** tab for its description.

Right-click the table background and choose **New forwarding**, then select a saved SSH server and enter the mode and endpoints. Saving a new **Enabled** rule starts it on an existing SSH terminal connection and shows the result. If the server is offline, the rule starts on the next connection. If startup fails, the rule stays saved and the dialog shows the error. Right-click a saved rule or open its **…** menu to start or retry it on a connected terminal, check it, edit it, delete it, or create a new rule with that server preselected. Saving validates the endpoints and rejects duplicates. Deleting asks for confirmation. **Check forwarding** validates the saved configuration and queries the current listener. For TCP port `0` it shows the actual assigned port. To verify that an application can reach its destination through the tunnel, connect to the listener with that application.

Edits, deletions, and changes to **Enabled** in Forwarding Manager apply on the next SSH connection. Use **Pane > Port Forwarding** on the connected terminal to stop an active listener.

| Mode | Listener | Destination |
| --- | --- | --- |
| **-L Local → Remote** | This computer | Resolved and opened by the SSH server |
| **-R Remote → Local** | The SSH server | Resolved and opened by AxSSH on this computer |
| **-D SOCKS5 proxy** | This computer | Supplied by the local SOCKS5 client over TCP |

For **-L Local → Remote**, entering a fixed local port such as `18080` shows `127.0.0.1:18080` as the default destination on the SSH server. Leave the destination blank to use that address. To reach another device from the SSH server, enter its address and port, for example `192.168.1.50:8080`. The local client still connects to `127.0.0.1:18080`. Provide an explicit destination if the listener uses port `0` or a Unix socket.

For **-R Remote → Local**, set **Remote listening endpoint** to `18080` and **Local destination** to `127.0.0.1:8080`. A client on the SSH server can then connect to its own `127.0.0.1:18080` to reach the service on this computer at port `8080`.

For TCP listeners, enter a port or use 0 for automatic allocation. The result shows the assigned port. Use `host:port` for a fixed TCP destination and brackets for IPv6, as in `[::1]:5432`. The TCP listen address is `127.0.0.1`. AxSSH requests remote loopback and only accepts SSH forwarding channels for that address and port with a loopback origin reported by the server. OpenSSH servers can override the actual bind address with `GatewayPorts`. SOCKS5 supports unauthenticated TCP CONNECT with IPv4, IPv6 or a hostname. A hostname is resolved on the server side. Other users on the same computer can connect to a loopback listener. [OpenSSH server configuration](https://man.openbsd.org/sshd_config#GatewayPorts)

For local or remote forwarding, use an absolute Unix socket path as either endpoint. A socket on the AxSSH machine requires macOS or Linux. For a local listening socket, choose a private directory owned by your user, such as a directory with mode `0700`. AxSSH leaves existing paths alone and removes its own socket file when it stops listening. A socket on the SSH server requires StreamLocal support and follows the server's filesystem and cleanup policy. [OpenSSH StreamLocal](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL)

Closing the dialog leaves the forward active. **Stop forwarding**, closing the terminal or a disconnect ends the rule and closes its active relays. After reconnect, AxSSH starts the saved rules whose **Enabled** checkboxes are selected. If a remote setup or cancellation becomes uncertain, AxSSH requests shutdown of the owning SSH transport so the server can release the listener.

Enable **Forward SSH agent** in a server's editor and reconnect if a trusted server needs to use the local agent. Inbound agent channels require a confirmed forwarding request and successful OpenSSH session binding. The bridge forwards identity lookups, signature requests and session binding. A server that can access the forwarded socket can ask the local agent to sign while the terminal is connected, subject to the agent's restrictions. AxSSH shows a connection status message if forwarding is unavailable.

**File > Import OpenSSH Configuration** reads `~/.ssh/config` or another selected file. **Preview** lists the aliases, destinations and authentication choices. **Import** adds those profiles, choosing unique names where needed. The importer applies matching `Host` blocks in file order and recognizes `HostName`, `User`, `Port`, the first `IdentityFile`, `ForwardX11` and `ForwardX11Trusted`. Without an explicit identity file, the profile uses the running SSH agent. Files containing `Include` or `Match` require a standalone config. Hosts that depend on a custom proxy, identity provider or host trust file are listed as skipped. Port forwarding rules, agent forwarding and command hooks appear as skipped options. Import makes no network connection and creates no host-key trust decision.

## Workspace and terminal controls

AxSSH automatically saves the open workspace after layout changes settle and
again on exit in a separate private `workspace.json`. After restart it restores
main/detached window sizes, positions and maximized state, tab order, the active
tab, terminal split panes and ratios, bounded terminal text, and SFTP browser paths.
Fullscreen and minimized states are not restored. If a display has been removed,
windows are fitted to a remaining display; Wayland controls absolute positioning.
Changes normally save about one second after you stop moving/resizing, while
forced termination can lose the latest changes that have not reached disk. Saved connections are recreated as new
workers rather than persisted live connections. SSH still follows the normal
trusted host-key and authentication flow, and missing profiles are skipped.

Use **File > Save Workspace** to write the same bounded snapshot to the path in
the workspace dialog. The default path is the private `workspace.json`, so
saving it there also defines what the next AxSSH launch restores. **File > Open
Workspace** validates the selected JSON before changing the current workspace,
then stops its workers, restores all valid Tabs and pane/window layouts, and
starts fresh workers through the normal trust and authentication flow. A custom
path can be used for named snapshots. Successful opens are kept in **File >
Open Recent** (up to eight paths). The next launch first restores the private
`workspace.json` checkpoint; only when it is missing or invalid does AxSSH try
recent files from newest to oldest and remove unavailable entries. Autosave does
not overwrite named workspace files; use Save Workspace to update them.
**Clear Recent** removes only this path history. Saving a snapshot does not
change the recent-open order, and the Save dialog still defaults to the private
`workspace.json` to avoid accidental overwrites.

Saved sessions are organized beneath collapsible group rows in the expanded
navigator. Right-click blank list space to create an empty group or an
Ungrouped server even before any profile exists. Use the search field to find a
group or server by name or connection details; matching groups expand to show
results. Groups show a folder icon, name, count, and disclosure chevron. Click a
group row, or focus it and press Enter or Space, to expand or collapse it.
In both sidebar modes, the chevron sits to the left of the folder. It points down
when the group is expanded and right when it is collapsed. Guide lines branch
from an expanded group to its indented server rows. In the expanded sidebar, each
server row shows a system icon, name, and masked endpoint. After a successful SSH
or SFTP connection, AxSSH tries to read a short
remote release label for the tab and its sidebar icon. An unavailable release
keeps the connected session usable and uses a generic server icon.

**View > Toggle Session Sidebar** switches between the expanded sidebar and a
narrow icon rail. Expanding it with the sidebar button, menu, or shortcut
focuses the search field for immediate typing. Groups use
folder icons, and servers use their detected system's icon. Linux distributions
such as Ubuntu, Debian, Fedora, Rocky Linux and openSUSE use their own artwork;
Tux is the fallback for Linux with no recognized dedicated mark.
Automatic selection uses the current artwork for openSUSE Leap from 15.6,
Tumbleweed from snapshot 20241024, and Ubuntu Studio from 22.04. Earlier
identified releases use the legacy artwork. When a release has no version,
the current artwork is used. Ubuntu Studio must be named in the release
information, which can identify an Ubuntu flavor simply as Ubuntu. Both
artwork generations can also be selected manually.
The Local Shell entry and its tabs use the host operating system's icon,
regardless of the chosen shell or tab title; unsupported systems use a terminal
icon. Hover for names and connection details;
keyboard focus and accessible labels retain each action's identity. The rail
keeps group disclosure and the same row context menus. The obsolete collapsed
group-label picker is removed from Settings; existing saved values remain
compatible and the rail always stays narrow. System icons, including Local
Shell's, retain their source colors by default. With AxSSH closed, edit
`settings.appearance.system_icons_follow_theme` in `sessions.json`: `false` is
the default; set it to `true` and restart to tint system icons in the sidebar,
tabs, detached title bars, and `+` connection list with the current theme.
This option has no Settings control, and Settings
preview/save preserves its value. Folder, terminal, and generic-server UI
symbols continue to use theme colors. Group folders, server icons, and Local Shell
use a shared 20px icon box in the sidebar; the `+` connection list uses the same
size for server icons. Indentation and disclosure arrows express the sidebar
hierarchy. Tab and detached title-bar icons retain their compact 16px size.

Click `+` in the top-right corner to open saved connections and type directly
into the focused search field. Search matches connection names and displayed
addresses without regard to case. Press Enter to open a single matching result
or Escape to close the list. Reopening starts with an empty search.

In the server editor, **System icon** is a compact dropdown with the current icon
and system display name. Its separate search popup shows up to six rows at once,
with centered icons and a check beside the current choice; it leaves the form's
height unchanged. Search by name, ID, or alias. Use arrow keys and Enter to select,
or Escape/click outside to dismiss. The **Automatic** row restores automatic
selection. A manual choice takes priority.
**Automatic** stays first, followed by a common-system shortlist beginning with
Ubuntu, Debian, Windows, macOS, CentOS, and Rocky Linux. Other choices are sorted
alphabetically by display name, ignoring case. Search results use the same order
in both the server and Local Shell pickers.
The profile's optional `system_icon_override` stores the canonical ID. Successful
SSH/SFTP discovery saves a bounded release label and icon ID in the profile's
`detected_system`; later connections, closed tabs, and application restarts reuse
it without probing again. Cache validity includes host, port, username, and host-key
fingerprint. Failed detection is not cached; successful unknown systems retain a
generic icon without repeated probes. To update an automatic choice after changing
the server OS, select **Detect again on next connection**, save, and reconnect.
Manual choices skip the icon probe. Editing the destination invalidates automatic
metadata while preserving the manual choice. Exports preserve manual choices and
omit detected metadata.

**Settings > General > Local shell icon** uses the same picker and saves immediately
to `settings.appearance.local_shell_icon_override`; **Automatic** restores host
identification. Unknown or invalid IDs in configuration fall back to automatic.
Local Shell's platform icon is available before opening
a shell. On Linux, AxSSH reads local os-release once in the background to select
the distribution icon; unavailable or unrecognized information keeps Tux.
The [system name index](../assets/os-icons/names.md) lists canonical IDs,
display names, accepted aliases and shared icon paths.
The selected group or server remains highlighted across expanded and compact
views, and release updates preserve the current group's disclosure state.
Deleting a group moves its servers to Ungrouped. Deleting a profile also removes
its remembered password but does not close terminal tabs already open.

Text buttons, including the session editor's Cancel, Save & connect, and
Save session actions, reserve enough width for their actual font when space
allows. When constrained, their label shows an ellipsis; hover to read the
complete text in a bounded tooltip. Form labels/descriptions, dropdown values
and options, menu labels, and SFTP columns use the same behavior. Empty-field
instructions can also show a full-text hint; password values never do.
Icon-only controls continue to describe their
action with their existing tooltip and accessible name.

The sidebar masks usernames and IPv4 addresses by default: a username keeps its
first and last two characters when available, and `192.168.1.202` becomes
`192.*.202`. Change the single mask character in **Settings > Workspace**.
Hostnames remain visible so they can still be distinguished at a glance.
New-session editors and terminal sessions share the workspace tab bar, while
Settings opens as a separate workbench view. The `+` at the right end of that
bar lists every saved connection with its system icon, name, and masked endpoint,
and connects the selected profile. Its icons use the same manual choice, valid
cache, current release, and generic fallback priority as the sidebar, including
before any Tab is opened; opening the list never probes a server. **File >
New Server** and the sidebar blank-area context menu open the session editor.
Activating a connection or opening a new editor synchronizes keyboard focus to
the active workspace Tab and scrolls it into view; the editor then focuses its
**Session name** field.

Connected SSH and SFTP Tabs use the status dot to show smoothed SSH round-trip
response time: green below 100 ms, yellow from 100 to below 250 ms, orange from
250 to below 500 ms, and red at 500 ms or above. Hover the Tab's title, icon,
order or status dot for its full title, available system details, latency and
last update time, even when its title fits. Measuring, timed-out, expired or
unavailable data shows the corresponding state; disconnecting removes the
connection data. Dragging temporarily hides the tooltip, and close/window
buttons keep their own action areas. Colours use a 20% exponentially weighted moving
average and require two consecutive samples in a new band before changing.
The first sample and recovery after a timeout use the fresh value immediately.

AxSSH sends a reply-requesting keepalive on the existing authenticated SSH
connection immediately after connection, then every 10 seconds for the focused
session in the active window and every 30 seconds for other sessions. This
measures SSH response time, including transport and server processing; it does
not use ICMP, open another connection, or execute a remote command. A probe
that exceeds 5 seconds turns the dot red without declaring the connection lost.
Only one probe remains outstanding; sampling resumes after its late response.
Unmeasured, unavailable, or 90-second-old data is grey. Latency is kept in memory
and cleared on reconnection. Local Shell, Telnet, and Serial keep their ordinary
green connected dot. In a split workspace the visible Tab dot belongs to its
root session; each pane samples according to its own focus.

Workspace Tabs participate in Tab navigation; `Enter` or `Space` activates the
focused Tab.
When switching between host-backed workspace Tabs, the matching server row in
the sidebar becomes selected and highlighted. Non-host Tabs leave the sidebar
selection unchanged, so terminal and editor keyboard input keeps its focus.
Drag a workspace Tab to reorder it. Its leading number changes with its current
position, while an instance suffix such as `#1` remains unchanged.
Use **Window > Previous Tab** / **Next Tab** to cycle through that current order;
the selection wraps at either end. The fixed shortcuts are `Cmd+Shift+[` /
`Cmd+Shift+]` on macOS and `Ctrl+Shift+[` / `Ctrl+Shift+]` on Windows and Linux.
They are available when at least two Tabs are open and are temporarily disabled
while recording a shortcut or answering a security prompt.
When activation moves to a Tab outside the visible strip, the Tab bar scrolls
that Tab into view automatically.
Activating a connected Terminal Tab restores its native input focus after the
Tab layout update, so the next keystroke is ready for the selected session.
During connection, the new terminal page already takes focus, so Enter does
not repeatedly reopen the sidebar server. Input typed while waiting is discarded
and is never replayed after login. Restored history also reflows to the actual
pane width before the connection completes. Explicitly activating a server
again still opens an independent connection.
Returning to AxSSH from another application or window also restores the active
Terminal Tab's input focus automatically (unless a blocking dialog is open).
Moving between existing split panes focuses the destination immediately.

To make a connected Terminal and any terminal panes in its current workspace a
separate native window, use the overlapping-window button on a connection Tab or
choose **Window > Move Current Workspace to New Window**. The terminal panes and
their SSH/SFTP companions move as one workspace group and keep existing terminal
output, SFTP directory state, transfers, host-key prompts, and authentication
phases. SSH, Telnet, and Serial tabs automatically reconnect after an unexpected
disconnect using at most five attempts with 1, 2, 4, 8, and 16 second backoff
(capped at 30 seconds). The affected pane shows the reason and countdown in a
centered card with actions at the bottom. Select **Reconnect now** to skip the
wait or **Stop automatic retries** to leave the pane open. The card offers
**Reconnect** after automatic retries stop or the connection fails. SFTP has
the same card inside its own tab and restores the previous directory after
reconnecting. You can switch tabs and use other
split panes while a recovery card is visible. A detached Terminal window shows only its
terminal panes, while a detached SFTP view shows only SFTP. In the detached
macOS window, the native title bar shows the connection's system icon and matches
the active Terminal or SFTP surface
and its overlapping-window return icon merges the same workspace layout back. Hovering
the icon shows **Return workspace to main
window**. Closing the detached window performs the same merge and
leaves workers running. Settings and session-editor Tabs remain in the main
window.
The main and detached macOS windows share the same split and overlapping-window
icon artwork. Their split icons and button spacing match; detached
buttons have no system bezel, and their icon colors update with the AxSSH theme.
Windows/Linux use the shared return icon in their detached control row too.

Application popup menus follow the selected AxSSH palette on Windows, Linux,
and macOS, including terminal, session, SFTP, and text-edit menus. Use Up/Down
or Home/End to select an enabled action, Enter/Space to activate, and Escape
or a click outside to close. Recent workspaces open a submenu on hover, click,
or Right; Left returns to the parent menu. Long menus scroll. Secret inputs
continue to offer Paste only. The macOS screen menu retains the system appearance.

Text fields in SFTP, Settings, session editors, and dialogs use the platform's
standard editing shortcuts: `Cmd+A/C/X/V/Z` on macOS and `Ctrl+A/C/X/V/Z` on
Windows/Linux. macOS also supports `Ctrl+A/E` for the beginning/end of the
current paragraph (the whole field for single-line input), `Ctrl+B/F` for
backward/forward movement, and `Ctrl+H/D` for backward/forward deletion.
Multiline fields support `Ctrl+P/N` for the previous/next visual line. Shift
extends ordinary selections for these movement commands. Password fields
permit navigation and paste while blocking select-all, copy, and cut; Control
movement never extends a password selection. Read-only fields permit movement
but block deletion. Added Control actions wait until IME composition ends.
These field shortcuts do not change terminal key handling.

On Windows and Linux, the main window's menu shares the top row with the
window controls; there is no separate visible system title bar. Drag the empty
part of that row to move the window, or double-click it to maximize or restore.
On native Wayland, controls can be clicked immediately after a title-bar drag ends.
The right-hand controls show a minimize line, a maximize window (overlapping
windows when maximized, to restore), and a close cross. These vector icons
remain visible when the application font changes. Hover for the action name,
or focus a control with Tab and activate it with Enter or Space.
The detached window uses the same frameless controls and places Return at the
left of its top row. Closing it still merges its workspace into the main
window. Its top-row blank area also moves that detached window. The Tab-row
blank area never moves a Windows or Linux window. The detached top row shows
the system icon and connection name. It reuses manual choices and existing
discovery results without probing again; Local Shell uses its host icon or saved
override. In a split Terminal, both title and icon follow the focused pane.
Changes to a connected profile's icon or arriving system information update the
title bar too. Its colors follow the same configuration as Tab icons, and hover
shows the connection name and system information. Window titles remain
available to the taskbar and window switcher.

The terminal Tab toolbar has two controls beside the saved-connection button.
On macOS, a detached Terminal window places the same pair in its native title
bar immediately before the Return icon, leaving its client area for full-height
panes. The left control splits vertically and opens a new pane to the right,
while the right control splits horizontally and opens a new pane below.
They always act on the active terminal pane. Splitting does not add another
top-level Tab: one visible Terminal Tab owns the complete pane layout. Use `Alt+H`, `Alt+J`,
`Alt+K`, and `Alt+L` in a terminal to focus the left, down, up, and right
pane. Use `Alt+Shift+H`, `Alt+Shift+J`, `Alt+Shift+K`, and
`Alt+Shift+L` to create an independent terminal session on that side. Each
pane has its own local PTY or profile connection; SSH panes repeat normal trust
and authentication, including any required password or passphrase prompt. SFTP
cannot be split into a terminal pane and remains an independent visible Tab.
Each non-root pane has a small close control in its upper-right corner. Closing
it removes only that pane and its session, then collapses the remaining layout;
the root pane has no independent close control. A normal `exit` from a local or
SSH shell closes its root visible Terminal Tab and selects the following visible
Tab, or the preceding Tab if it was last; the same normal exit from a child
closes only that pane. SSH recognizes this only when the server explicitly sends
the shell channel EOF/Close. An intentional Disconnect performs the matching
close. An SSH transport disconnect without EOF/Close, or an unexpected
Telnet/Serial disconnect, keeps the Tab and terminal scrollback, shows the
current retry countdown, and retries with a fresh worker. Password SSH sessions
without a readable credential stay at an authentication prompt; encrypted-vault
sessions require an unlock. Unknown or changed host keys always stop for the
existing explicit confirmation flow. After the retry limit, the Tab remains open
with a manual recovery message.
AxSSH also reads the platform user's OpenSSH `~/.ssh/known_hosts` (or the Windows
equivalent), including aliases, non-default ports, hashed hosts, multiple keys,
and `@revoked`. A valid non-revoked match can proceed to authentication; changed
keys still require confirmation, and revoked keys are always rejected. Explicit
confirmation appends the observed key atomically without replacing unrelated
records. Read failures and malformed lines only reduce trust, and the normal
confirmation button cannot bypass a revoked record.
Connection and authentication failures remain visible for diagnosis. Closing
the visible Terminal Tab still closes every terminal pane in that layout.
When a connection attempt fails or an unexpected disconnect exhausts its retry
budget, the owning pane shows a non-blocking notice with **Retry** and **Close**;
a failed local shell offers **Restart** instead. Host-key, authentication, and
vault-unlock prompts remain the blocking security dialogs for their own Tab.

Each split has a visible divider. Drag a vertical divider to change pane widths
or a horizontal divider to change pane heights; double-click it to restore an
equal split. Dividers participate in Tab focus and accept the matching arrow
keys, Home, End, and Enter or Space for reset. Each side remains between 10%
and 90% of that split. The ratios survive Tab switching and detached-window
round trips during the current run, then return to equal splits after restart.
Terminal rows, the cursor, preedit text, and the native input proxy remain
clipped to their pane even when nested splits make one side unusually small.
Every pane anchors its first complete terminal row at the pane top. Height that
is not a whole cell stays below the final complete row instead of clipping it;
space beyond the maximum row count also remains below the grid. Only a pane
shorter than the three-row floor clips older top rows.
This clipping and top-aligned grid are established on the pane's initial layout,
not only after the first window or divider resize.
Releasing or cancelling a mouse drag returns focus to the focused terminal
pane's input target, including its waiting area while connecting;
keyboard and accessibility divider actions retain
divider focus.
The window client area has no additional application-drawn outer frame;
individual Terminal panes remain borderless, including split panes.

The terminal supports bounded scrollback, ANSI colors, text selection, native
input methods, F1-F24, and common xterm-style control and navigation sequences.
Local Shell sets `COLORTERM=truecolor`, and SSH sessions request the same
variable while retaining `TERM=xterm-256color`. OpenSSH servers must permit it
with `AcceptEnv COLORTERM`; their default policy rejects extra client environment
variables. Programs that rely on terminfo may also need the `xterm-direct`
entry installed remotely. AxSSH keeps the broadly available `xterm-256color`
terminal type so hosts without that entry remain compatible.
The terminal starts with legacy key sequences. A foreground program can
negotiate Kitty/CSI-u for disambiguation, repeat and release, alternate key
values, keypad and modifier keys, and associated text. IME commits use the
committed text once. Programs can also enable xterm `modifyOtherKeys` mode 1
or 2. Kitty takes precedence while its flags are active. Application shortcuts
and the Option-as-Meta setting apply to terminal input.
Standard terminal events are preserved: OSC 0/2 can update the runtime Terminal
Tab title, CSI 22/23 restores the title stack, and BEL produces a short visual
hint. Dynamic titles are runtime-only and are not saved in profiles or workspaces.
A leading Braille spinner uses the same glyph style in active and inactive tabs.
F13-F16 use the xterm shifted-F1-F4 forms (`CSI 1;2P` through `CSI 1;2S`),
and F17-F24 use the standard extended tilde forms. SGR 21 draws a double
underline and preserves bold. When an application sets LNM (`CSI 20 h`),
Return sends CRLF and LF, VT, and FF move to the start of the next row.
DEC private mode 1048 saves and restores the cursor on the active screen.
TUI programs can save and restore supported DEC private modes with
`CSI ? Pm s` and `CSI ? Pm r`. Each listed mode or mode group keeps its most
recent value. For example, `CSI ? 1 ; 2004 s` saves application cursor keys
and bracketed paste. A soft reset preserves these saved values. A full reset
clears them.
Older terminal programs can enter VT52 compatibility with `CSI ? 2 l`
and return to ANSI with `ESC <`. The mode uses 7-bit output from the remote
program, VT52 cursor and erase commands, and VT52 sequences for the arrow
keys and F1–F4. `ESC c` performs a full reset to ANSI.
SGR 5/6 makes text and its decorations blink slowly/rapidly; SGR 25 or 0
restores steady text. Backgrounds and copied text stay unchanged. Selecting
text, moving input focus away or disconnecting keeps blinking text visible.
Modes 47 and 1047 preserve the current cursor when switching screens. Mode 47
retains alternate contents, while leaving with 1047 clears the alternate buffer.
`CSI ?5 h/l` enables/disables screen reverse video without changing copied text.
It exchanges default colors and ANSI black/white pairs; other explicit colors
and the logical OSC set/query palette remain unchanged. `CSI ! p` performs a
soft reset of supported input/character modes and scrolling margins while
retaining the screen, history, current cursor position, title and clipboard policy.
It restores the initial enabled autowrap setting. `ESC c` performs a full reset.
Applications can enable left/right margins with `CSI ?69 h` and set them with
`CSI Pl;Pr s`. Text wrapping and scrolling then stay within the rectangle formed
with top/bottom margins. Side content is protected; narrow scrolls do not enter
history. Origin-mode positioning and cursor reports use both margins. Disabling
69, a soft/full reset or resizing restores full-width margins. With 69 disabled,
default `CSI s` retains its save-cursor meaning. Rectangular wraps copy as physical
rows; erasing lines or the page still uses their full physical bounds.
`CSI ?3 h/l` selects a fixed 132/80-column page, clears it and restores full-page
margins and the home cursor. A narrow pane scrolls horizontally to expose the
full page, with the cursor kept in view. The desktop window and font size stay
under local control. Pane resizing updates rows and pixels while the selected
columns remain fixed; `CSI ! p` preserves this choice, while `ESC c` returns to
the latest automatic pane width. The same page dimensions are sent to the
current SSH/local PTY or Telnet session and used for terminal size replies.
Applications can mark subsequent text as protected with `CSI 1 " q`, or erasable
with `CSI 0 " q` / `CSI 2 " q`. `CSI ? Ps J` and `CSI ? Ps K` then erase only
erasable text: Ps 0 clears from the cursor to the end, 1 from the start through
the cursor, and 2 the whole display or line. Ordinary ED/EL/ECH still erase
protected text. SGR reset leaves protection unchanged; cursor save/restore includes
the write attribute, while soft/full reset restores erasable output.
Programs can also copy, fill and erase rectangles on the active screen with
DECCRA, DECFRA and DECERA. DECSERA erases only unprotected text in the
rectangle and retains its existing text attributes. Copy page arguments of
0 or 1 refer to the active page.
The terminal answers `CSI 14 t` and `CSI 16 t` from measured text-area and
cell metrics. `CSI 18 t` uses the current row and column counts.
`CSI Ps b` repeats the preceding printable Unicode scalar. Zero-width suffixes
do not replace the repeat source. Control and escape sequences, and REP itself,
end the repeat chain. A multi-codepoint emoji repeats only its final printable
scalar, not the full grapheme.
OSC color queries use the palette at the point of the query, including when a
single output batch contains several palette changes. OSC 8 links accept URIs
up to 2 KiB. HTTP(S) and supported file targets require an explicit user click.
Remote OSC 52 clipboard access is disabled by default. To
allow a remote program to copy text into the local default clipboard, enable
**Settings > Terminal > Allow remote terminal clipboard access**. Remote writes
use the default clipboard with a single `c` target or an empty target and a
64 KiB decoded-text limit. A
remote read shows an Allow/Deny notice for that tab; Allow reads only the
default clipboard (maximum 64 KiB), while Deny, a 20-second timeout, disabling access, disconnect, retry, or tab
close cancels the request. Default clipboard access applies to OSC 52 and OSC 5522.
The terminal deliberately leaves unsupported reports unanswered: DA3/tertiary
device attributes, DSR queries other than status and cursor position, and
window-position/full-screen queries cannot be answered without corresponding
device or geometry data. Telnet reports `xterm-256color`
through TTYPE and sends NAWS only after negotiation; Serial is a raw byte stream
with no TERM/PTY/NAWS contract.
Foreground programs control raw input through their local or remote PTY.
AxSSH forwards terminal input bytes through the corresponding transport.
When a normal terminal grows taller, actual scrollback may become visible above
the current viewport. If no history is available, existing output stays at the
top and the added blank rows remain below it.
When a resize wraps a wide character onto the next row, the cursor keeps its
position in the text and subsequent output continues from that position.
Full-screen programs that enable xterm mouse reporting can receive
clicks, releases, wheel events, drag motion, and cell motion using their
selected SGR, UTF-8, or legacy encoding. A plain left-click on an active OSC 8
link opens it through AxSSH before either mouse-routing policy. Hold `Cmd` on
macOS or `Ctrl` on Windows/Linux to open recognized plain-text URLs and paths.
Dragging from an OSC 8 link with the left button selects text. `Shift` bypasses
link activation and reporting for local selection. **Standard xterm mouse routing**
is the default: reporting receives other clicks, releases, drags, and motion,
and `Alt`/`Option` is only a reported modifier. Enable **Local selection
priority** in **Settings > Terminal** when ordinary left clicks, double/triple
clicks and drags should stay local. Hold `Alt` (`Option` on macOS) to send an
ordinary button gesture to a reporting TUI. AxSSH uses the key to choose the
mouse route and leaves it out of the report, so the TUI can handle an ordinary
click. A local
click is never replayed to the remote program on release, so a double-click
cannot create both a local selection and a remote selection from the same gesture.
Wheel events go to the TUI while reporting is active in both modes; `Shift` +
wheel scrolls local history. Without mouse reporting, an alternate-screen
program can still receive wheel movement as Up/Down keys through alternate
scroll. For example, tmux with `mouse off` lets `Ctrl+B`, `Page Up` enter copy
mode, then the wheel moves its copy-mode cursor without any tmux-specific AxSSH
setting. **Settings > Terminal > Mouse > Keep cursor at line start while scrolling**
is off by default. Enable it to send one unmodified Home after each Up/Down
key produced by a wheel step, requesting line start on the destination line.
Multiple steps repeat the complete `Up/Down + Home` pair. This applies to all
alternate-screen programs, including editors, and Home follows the current
application-cursor mode. The program's key bindings determine the final cursor
position; this setting does not change keyboard input or locally reposition
the displayed cursor.
Programs with mouse reporting enabled continue to receive mouse events without
the extra Home.
The setting takes effect immediately and is saved when Settings closes.
These mouse and wheel rules apply in both the main window and detached
Terminal windows, including split panes. On the normal screen, direct left-drag
selection and wheel scrolling remain local. A pointer gesture keeps
the owner chosen at button press through release or cancellation, including
motion outside the grid, so one drag is never handled by both AxSSH and the
remote program. Release reports the current modifier state; cancellation uses
the last observed pointer state. High-frequency motion keeps only the newest
cell per display frame, while the final motion is flushed before release.
In the Slint release, a local double-click selects a word, a separator such as
a comma, or the full range enclosed by matching brackets. A third left click
in the same sequence selects the logical line, including soft wraps. Hold
Shift to select locally when a remote program has enabled mouse reporting.
Copy-on-select applies to both gestures. The [workspace](#connect-from-the-workspace)
also recognizes printed paths and URLs when double-clicking.
Alternate scroll is enabled by the terminal's default mode; DEC mode 1007 can
explicitly toggle it, and it never takes ownership of button gestures. Moving
focus to another pane, a divider, or another window
control clears a terminal selection; an actual grid resize or an effective local
scroll clears it when the coordinates no longer describe the same viewport.
Screen output refreshes update the grid without cancelling the selection, and
**Copy** reads the latest cells under the selected coordinates. The terminal
context menu keeps a stable selection long enough to use **Copy**. While reporting is active, standard mode uses
`Shift` + right-click for that local menu; Local selection priority uses an
ordinary right-click, while `Alt`/`Option` + right-click remains remote.
Home and End follow application-cursor mode in full-screen programs. Plain
`Ctrl+C` sends an interrupt when the terminal has keyboard focus.
**Edit > Copy**, **Paste**, and **Select All** follow keyboard focus. With the
sidebar search, saved connection search or another text field focused, use the
system text shortcuts, including `Cmd+A/C/V` on macOS and `Ctrl+A/C/V` on
Windows and Linux. With the terminal pane focused, its shortcut settings
apply. Default terminal Copy/Paste shortcuts are `Cmd+C` / `Cmd+V` on macOS and
`Ctrl+Shift+C` / `Ctrl+Shift+V` on Windows and Linux; these can be changed in
Settings. Select All is fixed to `Cmd+A` on macOS and `Ctrl+Shift+A` elsewhere.
Plain `Ctrl+A`, `Ctrl+C`, and `Ctrl+V` remain terminal input on Windows/Linux.
The same keyboard shortcuts work in a detached Terminal window. On macOS, the
screen menu follows the active window. Switching between main and detached
windows keeps each command with its window, for both newly detached and
restored workspaces.
Main-window management actions are disabled in a detached window; the macOS
application menu's Settings/About commands open their pages in the main window.
Blocking dialogs disable terminal menu actions. Non-secret text fields retain
their native editing shortcuts and themed context menus; secret fields allow
paste but remain non-copyable.
Left-click a visible OSC 8 link to open it through AxSSH. Hovering underlines
the linked text and shows its destination. For URLs and paths recognized from
plain text, hold `Cmd` on macOS or `Ctrl` on Windows/Linux while hovering and
clicking. These clicks take priority over remote mouse routing, whether the
output is shown directly or through tmux. Starting a selection clears the underline.
AxSSH opens HTTP and HTTPS links in the local default browser. In a local
terminal it opens files and directories through the system file handler.
In an SSH terminal it opens or selects the SFTP tab for the current endpoint
and locates the file or opens the directory. Relative text paths use the
working directory attached to the original output. On Windows, a local OSC 7
report such as `file://localhost/C:/project` resolves `./report.md` under
`C:/project`.

AxSSH recognizes source positions such as `src/main.rs:42:7`,
`src/main.rs#L42-L48`, and OSC 8 file targets with a `#L42` fragment. A range
opens at its first line. AxSSH uses the system's `vscode:` handler for
line and column navigation. If the handler cannot open the link, AxSSH opens
the file in the default application. For SSH source positions, AxSSH streams
the regular file over the current SFTP connection to the local system's
temporary directory. It opens the copy at the requested position after the
download completes. The 8 MiB limit applies to SFTP pane previews. The tab
keeps the latest eight temporary copies across both actions and attempts
cleanup when it disconnects or closes.

A shell can report its working directory using OSC 7 (`file://host/path`).
AxSSH remembers the directory of the original output as the text scrolls or
rewraps. For example, clicking `./error.log` printed in `/srv/a` after a later
`cd /srv/b` locates `/srv/a/error.log` in SFTP. Clicking a
directory enters it. The reported host must match the configured host used by
the live SSH connection. Hostless directories, including VS Code
`OSC 633;P;Cwd=`, and directories reported by a different host are available
for display. Right-click the terminal to see the reported directory or choose
**Open directory in SFTP**. Use **Shift+right-click** when ordinary right-click
pastes or belongs to a mouse-reporting application.

Shells that emit OSC 133 or 633 markers (`A/B/C/D`) enable **Previous command**,
**Next command** and **Select command output** in that menu. Right-click the
command or its output. Copy includes retained output outside the visible pane.
A failed command has a colored mark beside its prompt. The menu shows its exit
code, or `exit ?` if the shell omitted it. Selection and navigation search up to
4,096 rows in either direction. A command output selection must fit within
1 MiB of UTF-8 text, including line breaks.
Applications can also report tab progress with OSC 9;4. For example,
`printf '\033]9;4;1;47\007'` displays 47%, and `printf '\033]9;4;0\007'`
clears it. These features consume sequences emitted by the running shell or program.

Textual URLs use the same range for opening and the underline preview. Chinese
sentence punctuation and quotation marks end that range:
`https://www.rfc-editor.org/rfc/rfc9110.html#section-15)。HTTP` resolves to the
URL ending at `#section-15`. Balanced ASCII parentheses, IPv6 brackets, Unicode
hosts/paths, query parameters, and fragments remain supported. If a URL needs
literal Chinese prose punctuation, percent-encode it. Explicit OSC 8 links keep
the URI supplied by the program.

OSC 8 can attach a file or directory to any label, including a single symbol.
For example, this prints a link to an absolute path with a space in its name.

```sh
printf '\033]8;id=report;file:///srv/project/my%%20report.md\033\\↗\033]8;;\033\\\n'
```

Left-click the label. In a local shell, AxSSH opens a local
document or directory with the system default handler. A Shift-click skips
target opening and follows the usual local-selection bypass.
On Windows, use a drive URI such as `file:///C:/project/report.md`. In an SSH
terminal, the same click locates the file in the matching SFTP tab or opens
the directory. A link with a source position opens a temporary copy. Local
edits to that copy remain local. A hostless URI uses the output's session.
If the URI includes a host, it must match the local hostname or localhost
in a local terminal, or the connected host in an SSH terminal. Percent-encode
spaces, number signs and question marks that form part of the filename.
An OSC 7 report from a different host blocks a hostless SSH file link.
AxSSH also accepts OSC 8 Markdown destinations such as `/srv/project/README.md`
and `docs/README.md#L42`. Relative destinations use the working directory
reported before the link was drawn, including on the alternate screen. In
SSH tabs that directory must identify the connected host. Visible runs sharing
the same OSC 8 `id`, URI and resolved destination highlight together.

If tmux drops OSC 8, add `set -as terminal-features ',xterm-256color:hyperlinks'`
to the remote `~/.tmux.conf` and reattach the tmux client. Absolute OSC 8 file
URIs carry their own paths. A plain reference such as `src/app.rs:42` needs a
matching SSH working directory attached to its cells. tmux 3.6a drops bare
OSC 7 reports in this setup, and alternate screens may lack that cell metadata.
When a TUI enables mouse reporting, its own links can be handled within the
TUI. With local selection priority enabled, hold Alt/Option to forward the
click. This applies to Codex, Claude Code, and OpenCode whenever they enable
mouse reporting.

Applications can set the mouse pointer over the terminal grid with OSC 22.
For example, `printf '\033]22;crosshair\007'` requests a crosshair and
`printf '\033]22;\007'` restores the text pointer. The primary and alternate
screens keep separate shapes. Link hover and local text selection take
precedence. Shape names without a Slint equivalent use the text pointer.
This subset supports a single shape per sequence.

### Terminal graphics

Local and SSH egui terminals accept the in-band part of the [Kitty Graphics Protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/) used by Codex CLI image thumbnails, sidebar previews and `/pet`. This includes chunked PNG, raw RGB/RGBA (including the capability query), numbered images, direct and virtual placements, and deletion. Image transmission through local files or shared memory is unavailable. The [DEC Sixel](https://vt100.net/docs/vt3xx-gp/chapter14.html) subset accepts square-pixel raster data, indexed RGB/HLS colors, repeat commands and transparency. These graphics use a 1024 × 1024 source limit, a 2 MiB control string or assembled Kitty transfer limit, and a 16 MiB retained raster budget per screen. AxSSH does not advertise general Sixel support in DA1.

New local shells receive `TERM_PROGRAM=AxSSH-KittyGraphics` alongside `TERM=xterm-256color`. Codex 0.179.0 uses the program name as a Kitty Graphics hint. AxSSH requests the same `TERM_PROGRAM` when opening an SSH shell. If the server rejects the request, run `TERM_PROGRAM=AxSSH-KittyGraphics codex` in the remote shell. Codex running inside tmux uses virtual placements in full-screen mode with tmux's `allow-passthrough all` setting. AxSSH accepts Kitty Graphics packets inside the tmux wrapper. [Codex image detection](https://github.com/openai/codex/blob/rust-v0.179.0/codex-rs/tui/src/terminal_capabilities/images.rs)

### Extended OSC

| Protocol | AxSSH support |
| --- | --- |
| OSC 9 / 99 / 777 | Plain-text desktop notifications. Enable **Settings > Terminal > Allow terminal desktop notifications**. OSC 99 supports title and body chunks plus capability queries. Delivery is limited to once per tab every five seconds and once application-wide every two seconds. On macOS, use the registered AxSSH app bundle and allow notifications in System Settings. Windows portable runs use the backend's Windows PowerShell toast identity. |
| OSC 66 | Single-row fractional font size and alignment. Text uses normal Unicode widths or an explicit one- or two-cell span. |
| OSC 1337 | Inline PNG/JPEG, including multipart input. Dimensions are bounded to 1024 × 1024 source pixels and 32 × 16 terminal cells. Each terminal can retain up to eight images across the grid and scrollback. |
| OSC 5113 | Receive one regular uncompressed file per request, up to 4 MiB, with tab-local confirmation. AxSSH uses the filename in the local Downloads directory and refuses to replace an existing file. The request expires after 90 seconds. |
| OSC 5522 | Default clipboard `text/plain` and `text/html`, up to 1 MiB in total. Enable **Allow remote terminal clipboard access**. Reads of content require confirmation. Format discovery returns type names. An HTML write can include a plain-text alternative. |

Run these in an AxSSH terminal to check notifications, fractional text and a
clipboard write. Wait at least five seconds between notification samples.

```sh
printf '\033]9;AxSSH notification test\007'
printf '\033]99;i=check:d=0;AxSSH\007\033]99;i=check:p=body;Done\007'
printf '\033]777;notify;AxSSH;Done\007'
printf 'Normal \033]66;n=1:d=2;Half size\007 Normal\n'
printf '\033]5522;type=write\007\033]5522;type=wdata:mime=dGV4dC9wbGFpbg==;QXhTU0g=\007\033]5522;type=wdata\007'
```

Paste into an editor to verify the clipboard contains `AxSSH`. To try an inline
image, run this with a small PNG in the shell's current directory.

```sh
printf '\033]1337;File=inline=1;width=8;preserveAspectRatio=1:%s\007\n' "$(base64 < small.png | tr -d '\r\n')"
```

From an SSH session with the Kitty `kitten` CLI installed, run
`kitten transfer --compress=never small.txt axssh-osc-test.txt` and allow the
request. Verify `axssh-osc-test.txt` in Downloads. Repeating the transfer with
the same name should preserve the existing file.

Optional semantic highlighting uses regex rules for standard log severity names
and HTTP status codes with explicit context. It is disabled by default.
`TRACE`, `DEBUG`, `INFO`, `NOTICE`, and `INFORMATIONAL` use Information;
`WARN`/`WARNING` use Warning; `ERROR`, `FATAL`, `CRITICAL`, `ALERT`, and
`EMERGENCY` use Error. Names match complete ASCII words without case sensitivity.
These names follow [OpenTelemetry log levels](https://opentelemetry.io/docs/specs/otel/logs/data-model/#severity-fields)
and the [syslog severity table](https://www.rfc-editor.org/rfc/rfc5424#section-6.2.1).
HTTP codes are recognized in response summaries such as `HTTP/1.1 200 OK` or
`HTTP/2 200`, Common/Combined access-log request fields such as
`"GET / HTTP/1.1" 404`, and explicit attributes such as
`http.response.status_code=503`, `http.status_code=503`, or `http_status=503`
(`http_status_code` also works). HTTP `1xx`/`3xx` use Information, `2xx` Success,
`4xx` Warning, and `5xx` Error. The categories follow
[HTTP semantics](https://www.rfc-editor.org/rfc/rfc9110.html#section-15);
the color mapping is an AxSSH preference. Bare numbers, IP octets, and ordinary
state words such as `OK`, `connected`, `pending`, and `timed out` are not colored.
Recognition is bounded to plain ASCII text runs of at most 512 bytes, without
joining different style runs or wrapped screen rows.
URLs and paths open through AxSSH when clicked, while keeping their normal
foreground. The platform primary modifier displays a temporary underline. When semantic highlighting is enabled, its
status colors follow the selected terminal palette unless Settings overrides a
category; explicit ANSI or true-color foregrounds are never replaced. Non-default
backgrounds, inverse, dim, and hidden styles also keep the program's styling.
In **Settings > Terminal**, **Local selection priority** is an opt-in
selection-first interaction; standard xterm mouse routing remains the default.
**Copy selection on select** is disabled by default.
When enabled, completed pointer selections and **Select All** copy immediately,
and a direct right-click always pastes.
The default **New Server** shortcut is `Cmd+N` on macOS and `Ctrl+N` elsewhere.
The default File-menu transfer shortcuts are `Cmd/Ctrl+Shift+I` for import and
`Cmd/Ctrl+Shift+E` for export of the selected group or server. macOS displays
these shortcuts as native menu accelerators; Windows/Linux retain the same
shortcuts with the custom menu titlebar. They are temporarily disabled while
recording a shortcut or answering a security prompt.

On macOS, Option continues to enter native characters, dead keys, and IME text
by default. In **Settings > Terminal**, enable **Option acts as Meta** only when
you want Option-modified keys sent as Escape-prefixed terminal Meta input.
Windows/Linux Alt behavior remains terminal Meta input, while local keyboard
layouts can submit AltGr characters through the text-input path.

Terminal input has no local undo history. Unless assigned to an application
action, macOS `Cmd+Z` and `Cmd+Shift+Z` do not undo or resend terminal input.
Physical `Ctrl+Z` and `Ctrl+Y` still reach the terminal as control input on every
platform. Ordinary text fields retain their standard undo and redo shortcuts.

On macOS, Settings and About are in the standard AxSSH application menu, and
the Settings item follows its configured shortcut. On
Windows and Linux, Settings is under Edit and About is under Help. Settings
contains General, Appearance, Terminal, X11, Workspace, Shortcuts, and About pages.
The Shortcuts page lists both configurable shortcuts and fixed platform shortcuts such as
Select All, Previous Tab, and Next Tab.
Opening Settings or returning to its tab focuses the search field. It finds
category names, setting titles, and descriptions across all pages. Select a
result to open its category. Every category detail area scrolls independently
when its content exceeds the window.
Changes take effect immediately in the current application and are persisted
when the Settings tab is closed with its tab `x` control, except renderer
selection, which is applied only after restart. Using the Settings shortcut
while that tab is already open activates the existing singleton Tab.
About identifies
AxSSH as `GPL-3.0-only` and includes Slint's standard, clickable attribution.
The About page also provides **Report a bug**, **Open log folder**, and **Copy
diagnostics** actions. The first opens the AxSSH issue tracker, the second opens
the local rolling-log directory, and the third copies only version, build
revision, operating system, architecture, and build profile. No diagnostic
action uploads data.
**Settings > General**
selects **Follow system**, **English**, **Deutsch**, **Español**, **Français**,
**English (United Kingdom)**, **日本語**, **한국어**, **Português (Brasil)**,
**Русский**, **Українська**, **简体中文**, or **繁體中文** for the AxSSH
interface, and also selects the default backend for a password you choose to
remember on a future connection. Language changes are persisted before they are
applied and update the main and detached windows immediately; a failed save
keeps the previous selection. **Follow system** uses Simplified Chinese for
`zh`, `zh-CN`, `zh-SG`, and `zh-Hans`, and Traditional Chinese for `zh-TW`,
`zh-HK`, `zh-MO`, and `zh-Hant`. It selects the matching bundled language for
other supported system locales, including regional French, Spanish, German,
Japanese, Korean, and Portuguese locales. Portuguese uses the Brazilian variant;
unsupported languages fall back to English.
Russian and Ukrainian systems select **Русский** and **Українська** respectively.
`en-GB` selects British English, while other English regions keep the original
English option. Interface options represent languages and regional variants;
`uk` is the Ukrainian language code, not the British English locale.
AxSSH translates its application-owned Slint interface; remote terminal content, user-provided
names/paths, logs, and runtime technical error details remain unchanged.
The SFTP page owns the optional transfer filter described above and a
per-connection upload-plus-download bandwidth cap (0-1024 MiB/s; 0 means
unlimited). Normal SFTP transfers have no client-imposed per-file size cap. In
an SSH server's editor, **Use server-specific limits** overrides the bandwidth and per-tab
concurrency values for new SFTP connections to that server. The
process-wide simultaneous-upload limit remains global. A changed policy takes
effect for a connection when its SFTP worker starts or reconnects; it does not
interrupt transfers already running.
The unlimited-by-default transfer-size policy applies to normal streaming uploads
and downloads, including a remote file dragged to Finder. The separately
configurable local-open snapshot limit affects only the cache copy used to
open a local file from the SFTP pane, not those transfers.
**Remote edit file limit (MiB)** separately controls remote Edit downloads and
external save uploads (default 4 MiB, range 1–64 MiB). The next download or local
save check uses the changed value without reconnecting; queued network operations
retain their submitted limit. Lowering it preserves existing copies and suspends
oversized saves; raising it triggers another check. Server-specific transfer
policies and the local-open snapshot limit do not override this setting.

In **Settings > Appearance**, Font family changes the application interface
without changing terminal cell metrics. Renderer selects **Automatic**, **GPU**,
or **Software** for the next application launch: Automatic uses GPU/Skia on
macOS and software on Windows/Linux; GPU uses Skia and Software uses the
software renderer. `SLINT_BACKEND` overrides this saved choice for the current
process. On macOS, **Software presentation** selects the CPU renderer's
presentation path for the next launch: **Damage backing store (default)** uses
the lower-CPU `CALayerDelegate` damage invalidation path, while **Layer images
(fallback)** keeps the independently owned `CGImage` compatibility path. This choice is
ignored when the active renderer does not use the macOS software surface and
does not change the FPS policy. Display mode selects **Follow system**,
**Light**, or **Dark**. Color palette independently selects **AxSSH**,
**Solarized**, **Arctic**, **Tokyo**, **Ember**, **Forest**, or **Custom**, so
every fixed palette can be used in both Light and Dark modes. Arctic is a cool
technical palette, Tokyo is a night-oriented palette, Ember is warm, and Forest
uses green contrast. In Dark mode, all palettes share axshell's vivid ANSI-16
colors while retaining their own terminal background, default foreground, and
selection colors; Light mode retains the readable light ANSI palette.
Custom exposes separate Light and Dark semantic colors. During the immediate
preview and on persistence, invalid hex values or colors that would hide text,
essential borders, focus/status states, or terminal text are replaced with
readable defaults for that side.

**Compact terminal rendering** is enabled by default and removes redundant run
wrappers and default-background items. Disable it only to compare the legacy item
tree. **Cache unchanged terminal rows** is disabled by default; on GPU/Skia it can
reuse static row layers at the cost of additional graphics memory. It does not
provide an equivalent cache in Software mode. Both choices preview immediately
and are persisted when the Settings tab closes.

**Focused refresh rate** and **Unfocused refresh rate** in the same Rendering
section set terminal presentation caps on every renderer in frames per second. They
accept 1-120 FPS and default to 60 FPS for the focused pane and 4 FPS for a
visible pane that is not focused. The non-software focused strategy still adapts
sustained output through its 16/33/50 ms stages; a lower configured cap limits
those stages. Software follows the configured focused rate without the adaptive
reduction. Every focused output batch waits briefly for nearby redraw fragments
and cursor restoration: up to about 16.7 ms of quiet, with a fixed coalescing
limit of about 33.3 ms from its first fragment. Higher configured rates shorten
these windows. Frame-rate caps still apply; continuous output without quiet gaps
can approach 30 FPS with the default coalescing budget. Unrelated UI refreshes
retain the admitted terminal frame until the next output frame is ready, and
slow UI updates keep the latest admitted frame. Longer gaps can still expose intermediate positions
unless the application uses synchronized output. When an AxSSH window loses
native activation, all visible panes use the Unfocused refresh cap, including the
pane that was last focused. Hidden tabs do not publish terminal frames, and
parser responses, errors, disconnects, and shutdown remain immediate. Changes
preview immediately and are persisted when the Settings tab closes.

**Software block rows** in **Settings > Terminal** controls the macOS CPU
presentation block height for terminal panes. It accepts 1-16 terminal rows and
defaults to 4. The backend aligns pane presentation boundaries to that many
measured row heights; sidebar and tab areas remain on the fallback presentation
grid. This is a presentation hint only and does not limit FPS or change terminal
content, input, or the Slint row model. Changes preview immediately and are
persisted when the Settings tab closes.

**Blink terminal cursor** in the same Rendering section is enabled by default.
Disable it to keep the focused terminal cursor continuously visible; this does
not change terminal cursor visibility, IME input, or selection behavior. The
choice previews immediately and is persisted when the Settings tab closes.

**Settings > Terminal** independently controls the Terminal font, font size,
line height, software presentation block rows, text brightness, bright ANSI
colors for bold text,
optional semantic highlighting, scrollback, mouse behavior, and the platform-specific Option-as-Meta
preference. Text brightness ranges from 60% to 120% in 5% steps and defaults to
100%, which preserves resolved ANSI/256/true-color foregrounds exactly. Rendering
first resolves the program color and inverse state, then an enabled semantic
foreground, and finally applies the brightness once to the visible text. `dim`
participates in that same final adjustment. Backgrounds, selection, and the cursor
are not adjusted. When semantic highlighting is enabled, enter an opaque `#RRGGBB`
for Success, Information, Warning, or Error; leave a field empty to follow the
active terminal palette. URL/path target colors are not configurable because the
target indication is an interaction-only underline. Bundled fonts appear before
discovered system monospace fonts in both font lists. AxSSH measures the selected
Terminal font's actual cell advances. If they are not equal, it uses JetBrains
Mono for the grid without changing the saved choice. Missing Han glyphs use
bundled Maple Mono NF CN first. AxSSH draws single-cell arrows, tree connectors,
Braille patterns, and keyboard symbols using terminal-cell geometry.
Braille dots follow the encoded pattern and remain visibly separated in the
full eight-dot glyph `⣿`. U+2800 is a blank cell.
These paths retain the program's ANSI foreground color and original copied
characters. Other text symbols, including plain `ℹ` and `ⓘ`, use Iosevka Term,
then automatically discovered system monospace fonts and platform fallbacks. Explicit emoji
sequences and default emoji keep emoji presentation. For example, `◾ ◽` display
as emoji by default. Appending U+FE0E to each square (`◾︎ ◽︎`) requests a
monochrome glyph in the terminal foreground color. Restored and retried
terminals initialize the same font fallbacks automatically.

AxSSH fits overhanging Nerd Font icons such as ``, ``, and `` inside their
single terminal cell using the bundled Maple Mono NF CN outlines. The bundled
fallback adds 231 icons, bringing coverage to all 10,617 code points in the
Nerd Fonts v3.5.1 catalog. These 231 icons use the regular outline in both
normal and bold text. The fallback loads automatically when you open a
terminal. Adjacent text stays in its own columns, and copied text retains the
original characters.

Legacy Computing sextants, diagonal mosaics, fractional blocks, and segmented
digits use the bundled Iosevka Term. On macOS, the built-in zsh line editor can
echo these characters as highlighted code points such as `<0001fb00>`. To see
the glyphs in terminal output, run this command in zsh with a UTF-8 locale.

```zsh
printf '%b\n' '\U0001FB00 \U0001FB40 \U0001FB70 \U0001FB80 \U0001FBF0'
```

The basic arrows `← ↑ → ↓ ↔ ↕` share the same shaft length. Long arrows
`⟵ ⟶ ⟷ ⟸ ⟹ ⟺`, gapped circular arrows `⟳ ⟲`, and turning arrows `⤴ ⤵` each
fit in one cell. These arrows and `➜ ➝ ➞ ➟ ➠ ➧ ➨` draw the same way across
terminal fonts at the normal text size.

The key symbols `⌘ ⌃ ⌥ ⇧ ⇪`, `↵ ⏎ ⌤`, `⎋ ⌫ ⌦`, and `␣ ⎵` each
have a distinct single-cell shape. `⌨` uses a monochrome keyboard outline.
Adding U+FE0F (`⌨️`) requests an emoji glyph.

AxSSH centers `• ◦ ● ○ ◉ ◎ ◌ ◍ ◯ ⦿ ⏺`, partially filled circles
(`◐ ◑ ◒ ◓ ◔ ◕`), and quadrant circles (`◴ ◵ ◶ ◷`) in their individual cells.
The solid `•` and hollow `◦` have the same outer diameter,
about 60% of the cell's drawing width. AxSSH also draws arrows such as `↴`,
tree-output marks such as `↳` and `⎿`, Braille spinner frames, and the `⌘` and `⌃`
shortcut symbols.
The glyph and its color still follow the program's output, so these symbols
look consistent across selected terminal fonts while retaining ANSI colors.

Joined emoji such as `👩‍💻`, `👋🏽`, and `🇨🇳` occupy two cells and are copied as
one glyph. Keycaps and emoji presentation selectors can expand a glyph to
two cells. If it grows at the right edge, automatic wrapping moves the
whole glyph to the next row when there is room. Otherwise it keeps its
existing span. Ambiguous East Asian characters use narrow width.
For bidirectional text such as Hebrew or Arabic mixed with Latin or numbers,
the terminal resolves paragraph direction from the text and places each glyph
in its visual cell. The cursor and pointer follow the displayed positions.
Copying follows logical cell order and preserves the retained Unicode text,
even when a selection highlights separate visual spans.
Adjacent Arabic, Bengali, Devanagari, Gujarati, or Gurmukhi cells with matching
font attributes and blink mode can shape together across ANSI foreground color
changes. Terminal punctuation is preserved literally in these styled spans.
A block cursor inside a shaped span preserves the joined letterforms and
recolors only the part inside the cursor cells.
Devanagari, Bengali, and Gujarati virama conjuncts remain one copied grapheme
when a selection intersects either occupied cell.
Light, heavy, mixed-weight, double, single/double, rounded, and dashed box lines
use the terminal grid to align corners and junctions across rows and ANSI styles.
Dashed lines preserve regular gaps. Block elements and Powerline
separators also use cell geometry. Ordinary text uses the font's measured shaping width
for its paint area, so wide fallback glyphs are not clipped to a narrow logical
cell. Terminal applications continue to address the original logical grid.

**Settings > X11** controls the platform-local X server provider, first-X11-
application startup behavior, and the explicit loopback-only no-auth
compatibility mode. Known provider locations are detected and shown read-only;
an application path is available only for Custom and must name an executable
file. These settings are non-secret; X11 cookies remain transient and are never
saved.

## Local data and credentials

AxSSH stores profiles, non-secret group names, and settings in a versioned
`sessions.json` inside the platform application configuration directory. On
Linux this normally resolves to `~/.config/ax_ssh/sessions.json` while respecting
`XDG_CONFIG_HOME`; macOS and Windows use their standard application directories. Each
profile contains one explicit SSH, Telnet, or Serial configuration. Only SSH
may contain a confirmed host-key fingerprint, private-key path, or non-secret
reference to the backend holding a remembered password, plus the non-secret
per-profile X11 forwarding mode. X11 cookies are never stored. A Serial profile may
store non-secret USB identity metadata for stable matching. Profiles do not
contain passwords, vault passwords, private-key passphrases, private-key
contents, terminal output, or live process state.

Remembered passwords are stored through macOS Keychain, Windows Credential
Manager, or Unix Secret Service only when **System credential store** is
explicitly selected. The **Encrypted application vault** is the default and
stores one private encrypted record per profile in the application
configuration directory. When its vault password is left blank, a random
unlock key is held in the protected system credential store and is never
shown; a user-entered vault password is never saved. System authorization may
be required. Legacy local unlock files migrate only after a protected save
succeeds; a backend failure preserves the source and is reported. Daily logs are written separately to the `logs` subdirectory of the
platform-local application data directory, with at most 15 files retained. `RUST_LOG`
overrides the default `ax_ssh=info,russh=warn` filter. Credentials and terminal
contents must not be logged. Operational logs may still contain connection
metadata such as a host, port, session ID, or host-key fingerprint, so review
them before attaching them to an issue.

To manage one server's password, open its editor and check **Authentication >
Saved password**. This shows the backend referenced by the profile, without
reading the password. Select **Clear saved password** and confirm **Clear** to
remove it immediately from that backend and clear its saved-password reference.
An application-vault record's protected automatic unlock entry and any legacy
local unlock file are removed too. Canceling
the confirmation leaves the saved password intact. Other unsaved editor fields,
trusted host keys, private-key files, and connected terminals are preserved.
If writing the profile fails, AxSSH restores the removed credential. You can
save a replacement by entering a new password and selecting **Save password
(optional)**. An externally removed record is detected on the next connection;
the editor status describes the profile reference rather than enumerating the store.

System-password entries use service `com.axsoft.ax_ssh` and account
`session:<profile UUID>`, independent of the server's display name or endpoint.
On macOS, open Keychain Access and search for the service, then inspect the
account to match it to the profile's `id` in `sessions.json`. The default
application vault uses `credentials/<UUID>.json` under the application
configuration directory. Its automatic unlock key uses system account
`vault-unlock:<UUID>` under the same service. Existing local
`credentials/<UUID>.unlock` files are migrated into that protected account
and removed only after saving succeeds; existing keyring entries remain valid.
AxSSH does not enumerate or clean unreferenced system entries. Use the editor
before removing a profile's UUID or credential reference manually; editing JSON
alone does not trigger credential deletion.

A connected terminal may legitimately have no shell output. AxSSH uses SSH
transport keepalive and inactivity policy, not a shell-output timer, to decide
when such a connection is no longer live.

## Current limitations

In-app known-hosts administration beyond the shared parser,
cross-process edit recovery and three-way merge remain planned work. Serial availability, device permissions, and supported parameter
combinations depend on the target operating system and hardware; Telnet has no
encryption or automated login.

## Clipboard images and voice for terminal agents

Paste uses the platform clipboard with visible errors. Text is sent through the existing bracketed-paste path (4 MiB maximum). If an image is present, AxSSH encodes a PNG in the background (at most 4096 × 4096 pixels and 16 MiB). In an SSH terminal it uploads over a separate SFTP channel on the same authenticated connection, then inserts the remote path. Local Shell inserts a local temporary path. Telnet and Serial report that image attachments are unavailable. SFTP must be enabled on the server. The image is an attachment file; it does not enable inline terminal image protocols. A CLI must support a pasted image path or an image argument such as `codex -i <path>`; inserting a path alone does not guarantee attachment recognition in every CLI.

Attachment directories/files use `0700`/`0600` on Unix and the user's inherited temporary-directory ACL on Windows. Each session retains at most 32 attachments and removes its own files on close. Remote cleanup is best effort after transport loss; an interrupted connection can leave `.axssh-attachment-*` in the remote home directory. OSC 52 remains text only, off by default and subject to individual read confirmation. Its read and write limits are both 64 KiB; disabling it also revokes pending requests.

**Settings > Terminal > Microphone** saves the remote sample rate and channel count. Click **Save audio settings**; new SSH connections use the saved format. Remote PCM is signed 16-bit little-endian, with 8/16/22.05/24/32/44.1/48/96/192 kHz and 1/2/4/6/8 channels; default is 48 kHz stereo. AxSSH prefers matching hardware, otherwise resamples and adapts channels. Mono averages input channels; extra output channels repeat existing channels.

Use the CLI's own recording action. Local Shell programs use the operating system's native audio interface directly. For Linux SSH terminals, AxSSH prepares a unique PulseAudio/pipewire-pulse input after authentication, then observes standard recording streams attached to that input. A non-paused stream starts local capture; closing or pausing all its recording streams stops capture. CLI names, commands and terminal text do not affect this behavior. There are no manual microphone/dictation buttons or transcript panel. Speech recognition belongs to the CLI; AxSSH does not require whisper-cli or a speech model for this flow. [PulseAudio recording API](https://github.com/pulseaudio/pulseaudio/blob/master/src/pulse/def.h)

The remote Linux user needs a running PulseAudio or pipewire-pulse service, `pactl`, and `module-pipe-source`; AxSSH does not install them. The source uses a private FIFO and a separate authenticated SSH channel. AxSSH requests `PULSE_SOURCE` for the shell and temporarily selects its source as the user's default input, covering servers that reject environment requests. This fallback affects other applications using that remote user's default input. Programs choosing a different source or reading hardware directly do not use the bridge; ALSA `default` must route to Pulse/PipeWire. An unavailable audio service leaves the normal SSH terminal usable. A failure after recording starts is reported through the connection status; reconnect after fixing permission/device issues to prepare a fresh input. [PipeWire pipe source](https://pipewire.pages.freedesktop.org/pipewire/page_pulse_module_pipe_source.html), [PulseAudio FAQ](https://wiki.freedesktop.org/www/Software/PulseAudio/FAQ/)

At most one AxSSH bridge owns the local microphone at a time. Idle terminals do not request microphone permission or open the device. Closing, disconnecting or retrying stops the bridge, unloads its module and removes its FIFO. The old default is restored only if the default still points to this bridge, preserving external changes. A hard crash or lost transport can leave remote resources requiring cleanup.

On macOS, run the packaged `.app` and grant microphone permission when the CLI starts recording; after denial, enable AxSSH in **Privacy & Security > Microphone**. Windows desktop microphone access must be enabled in system privacy settings. Linux needs a usable local ALSA input. Audio forwarding still requires the CLI to support the system audio interface used on the remote host.

For acceptance, check both main and detached terminals have no idle media row; use a standard recording client to open, pause, resume and close the generated input. Check mono/stereo and higher-rate formats, permission denial and disconnect during capture/upload. Confirm that session close removes the owned source/FIFO and preserves any externally changed default. Native Windows/Linux CI and real devices/remote services remain required checks.
