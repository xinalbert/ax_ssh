# Terminal images

## TERM_PROGRAM — clients select an unsupported image protocol

- Scope and trigger — changing terminal image support in one frontend.
- Cause — local PTY and SSH advertise the program independently of terminal
  query responses. Changing only the painter leaves clients with stale hints.
- Action — check both launch paths, direct and tmux-wrapped queries, and
  rendering. Keep keyboard negotiation separate from graphics support.
- Verify — egui local and loopback SSH tests expect `AxSSH`. The
  [protocol regression](../../../../../crates/axssh-terminal/src/terminal/tests/protocol_graphics.rs)
  `disabled_kitty_ignores_direct_and_tmux_packets_after_reset` expects silence.
  `image_rows_share_a_texture_until_cleared` still exercises OSC 1337.
