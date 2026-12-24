[简体中文](terminal-protocols.zh.md) · [egui migration](plan.md)

# egui Terminal Protocols and Codex Image Compatibility

Clipboard image paste is implemented in the preview. Native local and SSH Codex acceptance is pending.

| Order | Work | Acceptance |
| --- | --- | --- |
| 1 | Paste clipboard images from a shortcut, the Edit menu, or the terminal context menu. Reuse private PNG files and SSH attachment uploads, then paste the path into the initiating pane. | Cover text, images, and upload failure. In native windows, attach a screenshot to local and remote Codex. Check split panes, detached windows, disconnect, and temporary file cleanup. |
| 2 | Validate Kitty Graphics queries, direct and virtual placement, deletion, and tmux passthrough against the shared terminal model. Update capability reporting after validation. | Check thumbnails, sidebar previews, and `/pet` with Codex. Recheck Sixel, OSC 1337, and scrolling. |
| 3 | Wire OSC 52 and OSC 5522 into the existing clipboard policy, format limits, and per-read confirmation for the initiating pane and connection. | Test disabled access, allow, deny, timeout, pane switching, and reconnect. |
| 4 | Complete Kitty keyboard / CSI-u events, OSC 22 pointer changes, and OSC 66 text rendering. | Check repeat, release, modifiers, IME, cursor, pointer hit testing, and selection. |
| 5 | Wire BEL and OSC 9 / 99 / 777 to rate-limited notifications and OSC 5113 to confirmed file receipt, exclusive writes, and session cancellation. | Check rate limits, file size, name conflicts, and cleanup. |
| 6 | Connect existing Telnet and Serial transports and their settings. | Verify loopback Telnet, a native serial device, reconnect, and cancellation. |

Verify image attachments and image rendering independently. Attachment paths use the terminal's paste encoding. An explicit paste gesture initiates clipboard access, and SSH uploads use the initiating pane's authenticated connection. [Extended OSC](../usage.md#extended-osc)
