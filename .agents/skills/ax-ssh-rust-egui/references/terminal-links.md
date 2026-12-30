# AxSSH Terminal Links

## Terminal and tmux routing

- Ordinary hover and left-click work on active OSC 8 targets. Links recognized
  from plain text use Cmd on macOS and Ctrl elsewhere. Test that dragging from
  an OSC 8 link selects text and that ordinary clicks on printed paths still
  follow the mouse reporting policy.
- Test tmux with an isolated socket and config and capture the bytes at the
  outer PTY. Record the tmux version and client `TERM`. Compare the inner
  program's OSC 8 file URI, OSC 7 directory report, and mouse reporting
  separately. With tmux 3.6a and an outer `xterm-256color`, the
  `hyperlinks` feature allowed OSC 8 through while bare OSC 7 was dropped.
- Resolve plain relative references against the working directory recorded
  when the clicked cells were written. In SSH tabs, confirm that the report
  matches the live peer. Preserve the TUI mouse route for bare source
  references without that provenance, including alternate-screen output.
  Check the absolute OSC 8 file URI path separately because it carries its own
  path and can resolve without a directory report even on the alternate screen.
- OSC 8 Markdown links can carry path references such as `docs/README.md`.
  Resolve them from the directory context on their cells. Keep that context
  for file links drawn on the alternate screen, where the TUI can use the
  preceding shell's OSC 7 report. Group repeated IDs by resolved destination
  as well as URI. Verify the host match and file-link scope after reconnect.
- Cover both mouse routing modes when testing fallback. With local selection
  priority enabled, Alt/Option forwards the click to the TUI.
- Include a pointer update before button release in mouse routing fixtures.
  winit delivers one on macOS even for a stationary click. Check that repeated
  report coordinates produce a press and a release and that SGR pixel mode
  still reports movement within a character cell. Codex opens an unmodified
  link on release and treats an intervening drag report as selection.

## Link-triggered SFTP downloads

- Reuse the matching SFTP companion and its normal authentication flow. Carry
  the pending target through directory pages and tie it to the navigation
  request. A match may arrive on a later page.
- Track the download intent by transfer ID in the current connection attempt.
  Invoke the system opener only after the transfer reaches the completed state
  and the worker has atomically published the local copy. Cover a late result
  after cancellation or reconnect when changing this flow.
- For an egui source link, create a private directory under the system
  temporary directory and canonicalize it before queuing the explicit
  destination. The local download writer reports its canonical destination,
  including the Windows verbatim drive prefix. Let the tab own the directory
  through shutdown and stop the transfer worker before removing it.
- Use the explicit-path SFTP download for source links. It streams through the
  regular disk writer. The size limit on the edit read path applies to SFTP
  file previews.
- A loopback SFTP fixture can verify completed bytes and the published path
  with a file larger than the preview limit. Track interactive SSH clicks and
  default-app launch as native verification.

[Implementation and verification record](../../../../docs/project-implementation-tracker/changes/2026/12.md#2026-12-28-ssh-源码链接使用系统临时目录)
