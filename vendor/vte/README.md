vte
===

[![Build Status](https://travis-ci.org/alacritty/vte.svg?branch=master)](https://travis-ci.org/alacritty/vte)
[![Crates.io Version](https://img.shields.io/crates/v/vte.svg)](https://crates.io/crates/vte/)

Parser for implementing virtual terminal emulators in Rust.

The parser is implemented according to [Paul Williams' ANSI parser state
machine]. The state machine doesn't assign meaning to the parsed data and is
thus not itself sufficient for writing a terminal emulator. Instead, it is
expected that an implementation of the `Perform` trait which does something
useful with the parsed data. The `Parser` handles the book keeping, and the
`Perform` gets to simply handle actions.

See the [docs] for more info.

[Paul Williams' ANSI parser state machine]: https://vt100.net/emu/dec_ansi_parser
[docs]: https://docs.rs/crate/vte/

## AxSSH patch

The source is based on upstream VTE commit
[`d1734759ab`](https://github.com/alacritty/vte/commit/d1734759ab57493d4de707c4ec20523e386e746d).
The upstream GitHub source archive has SHA-256
`3b13c332c2bbc33976c1128033fa8e4093ae277502821d026c812ec2caaa79e7`.
Upstream declares version 0.15.0, Rust edition 2024, and Rust 1.88.

- Route LF, VT, and FF through the newline-mode callback and preserve IND.
- Map SGR 21 to double underline and expose `CSI 16 t` to the handler.
- Recognize legacy alternate-buffer modes 47 and 1047 independently of 1049.
- Recognize DECLRMM mode 69 and dispatch DECSLRM parameters without confusing
  them with default-parameter ANSI save-cursor. Malformed parameters stay inert.
- Recognize DECSCNM mode 5 and dispatch DECSTR through a separate soft-reset
  handler; canceled, extra or nonzero parameter sequences do not reset state.
- Dispatch DEC `ESC #3/#4/#5/#6` physical-line dimensions to the terminal
  handler; row ownership, logical columns and rendering remain outside VTE.
- Dispatch DECSCA and DECSED/DECSEL through separate protection/selective-erase
  callbacks. Accept their single scalar parameters and ignore malformed or
  unsupported values without routing them to ordinary ED/EL.
- End printable runs at control boundaries and implement REP using the last
  printable scalar. Zero-width suffixes do not replace its source character.
- Use upstream UTF-8 continuation handling with the same scalar dispatch
  as the AxSSH ground parser. Keep upstream `Parser::is_idle`.
- Dispatch OSC 7 both to the upstream CWD callback and to the AxSSH shell
  integration callback, which validates paths and maintains directory context.
- Preserve bounded parsing of Kitty APC, Sixel DCS, and tmux passthrough.
- Consume all declared SGR color components before rejecting an invalid value.
- Handle synchronized output through the normal DEC private mode dispatch.
  Parse immediately and expose a 150 ms presentation deadline.
- Limit OSC payload and parameter counts, require complete BEL or ST
  termination, and discard canceled or overlong sequences.
- Pass the full OSC 52 target to the handler and keep raw OSC data out of
  diagnostics. Reject malformed UTF-8 in OSC 8 URIs.

The AxSSH handler owns palette lookup, clipboard target policy, hyperlink
limits, and delivery of protocol responses.
