# AxSSH Terminal Links

## Terminal and tmux routing

- Use Slint's normalized primary modifier (`control`) for both highlighting
  and activation. Test ordinary clicks on a recognizable target through the
  real activation callback, including their fallback to mouse reporting.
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
- Cover both mouse routing modes when testing fallback. With local selection
  priority enabled, Alt/Option forwards the click to the TUI.

## Link-triggered SFTP downloads

- Reuse the matching SFTP companion and its normal authentication flow. Carry
  the pending target through directory pages and tie it to the navigation
  request. A match may arrive on a later page.
- Track the download intent by transfer ID in the current connection attempt.
  Invoke the system opener only after the transfer reaches the completed state
  and the worker has atomically published the local copy. Cover a late result
  after cancellation or reconnect when changing this flow.
- Keep link copies in the dedicated marked cache namespace. Base retention on
  the recorded completion time so editing the copy has no effect on expiry.
  Include reserved bytes in quota checks and preserve partial files with an
  active writer, including paused downloads.
- A loopback SFTP fixture can verify the completed bytes and local path before
  opening. Use temporary cache fixtures for expiry and paused-writer tests.
  Track interactive SSH clicks and default-app launch as native verification.

[Implementation and verification record](../../../../docs/project-implementation-tracker/changes/2026/12.md#2026-12-19-从终端打开远端文件)
