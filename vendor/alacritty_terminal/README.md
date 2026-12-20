## AxSSH patch

The source is based on the `alacritty_terminal` crate at upstream Alacritty
commit [`3eb15387ad`](https://github.com/alacritty/alacritty/commit/3eb15387addf2861e07fbc02c3aa628725199333),
which declares version 0.26.1-dev. The upstream GitHub source archive has SHA-256
`85f522c12f9e2eeb02139e986a95d730f090c1c335c63411fa68994786b44303`.
The local cell APIs retain AxSSH’s 64-scalar grapheme budget and image tiles.
The patch preserves the cursor's position when shrinking a row inserts a
wide-character placeholder. The vendored copy uses modern Rust module paths
and includes the crate's unit tests. The upstream recording fixtures are
available in the original package.

The P0 patch also fixes overlarge DCH counts and origin-relative cursor
reports, preserves DECSC origin/wrap/active-charset state per screen,
implements legacy 47/1047 buffer switching separately from 1049,
and preserves SGR slow/rapid blinking flags for the application renderer.
Cell flags use u32 to keep the two blink attributes independent of geometry.
DECLRMM/DECSLRM add horizontal margins, origin-aware positioning and bounded
rectangular scrolling/editing in `src/term/margins.rs`. Narrow scrolls preserve
side cells without adding history; split wide glyphs are cleared, and rectangular
wraps do not join full rows for copy/reflow. Resize and resets restore page bounds.
DECCOLM selects a fixed 80/132-column grid, clears/homes the active page and
resets margins/DECLRMM without reflowing the cleared page into history. The
application owns pane scrolling, measured pixels and worker resize delivery.
DECSCNM stores a screen-mode flag with full damage on transitions. DECSTR
resets the supported modes, active character sets, output attributes and
margins while preserving buffers/history and unrelated negotiations. The
application projects reverse-video colors without mutating the logical palette.
DEC `ESC #3/#4/#5/#6` stores physical-row width/height in row snapshots, clips
the right half when entering double width, clamps logical cell operations, and
keeps sized rows out of text reflow. The UI scales and clips glyphs per row; the
DEC double-height halves remain independently written physical rows.
DECSCA adds a protected-character cell flag that survives SGR 0 and cursor
save/restore, while DECSTR/RIS reset the output template. DECSED/DECSEL erase
only unprotected glyphs through `src/term/selective_erase.rs`, including wide
pairs, without altering ordinary ED/EL/ECH. Protected blanks survive reflow.

<p align="center">
    <img width="200" alt="Alacritty Logo" src="https://raw.githubusercontent.com/alacritty/alacritty/master/extra/logo/compat/alacritty-term%2Bscanlines.png">
</p>

<h1 align="center">Alacritty - A fast, cross-platform, OpenGL terminal emulator</h1>

<p align="center">
  <img alt="Alacritty - A fast, cross-platform, OpenGL terminal emulator"
       src="https://raw.githubusercontent.com/alacritty/alacritty/master/extra/promo/alacritty-readme.png">
</p>

## About

Alacritty is a modern terminal emulator that comes with sensible defaults, but
allows for extensive [configuration](#configuration). By integrating with other
applications, rather than reimplementing their functionality, it manages to
provide a flexible set of [features](./docs/features.md) with high performance.
The supported platforms currently consist of BSD, Linux, macOS and Windows.

The software is considered to be at a **beta** level of readiness; there are
a few missing features and bugs to be fixed, but it is already used by many as
a daily driver.

Precompiled binaries are available from the [GitHub releases page](https://github.com/alacritty/alacritty/releases).

Join [`#alacritty`] on libera.chat if you have questions or looking for a quick help.

[`#alacritty`]: https://web.libera.chat/gamja/?channels=#alacritty

## Features

You can find an overview over the features available in Alacritty [here](./docs/features.md).

## Further information

- [Announcing Alacritty, a GPU-Accelerated Terminal Emulator](https://jwilm.io/blog/announcing-alacritty/) January 6, 2017
- [A talk about Alacritty at the Rust Meetup January 2017](https://www.youtube.com/watch?v=qHOdYO3WUTk) January 19, 2017
- [Alacritty Lands Scrollback, Publishes Benchmarks](https://jwilm.io/blog/alacritty-lands-scrollback/) September 17, 2018

## Installation

Alacritty can be installed by using various package managers on Linux, BSD,
macOS and Windows.

Prebuilt binaries for macOS and Windows can also be downloaded from the
[GitHub releases page](https://github.com/alacritty/alacritty/releases).

For everyone else, the detailed instructions to install Alacritty can be found
[here](INSTALL.md).

### Requirements

- At least OpenGL ES 2.0
- [Windows] ConPTY support (Windows 10 version 1809 or higher)

## Configuration

You can find the documentation for Alacritty's configuration in `man 5
alacritty`, or by looking at [the website] if you do not have the manpages
installed.

[the website]: https://alacritty.org/config-alacritty.html

Alacritty doesn't create the config file for you, but it looks for one in the
following locations:

1. `$XDG_CONFIG_HOME/alacritty/alacritty.toml`
2. `$XDG_CONFIG_HOME/alacritty.toml`
3. `$HOME/.config/alacritty/alacritty.toml`
4. `$HOME/.alacritty.toml`
5. `/etc/alacritty/alacritty.toml`

On Windows, the config file will be looked for in:

* `%APPDATA%\alacritty\alacritty.toml`

## Contributing

A guideline about contributing to Alacritty can be found in the
[`CONTRIBUTING.md`](CONTRIBUTING.md) file.

## FAQ

**_Is it really the fastest terminal emulator?_**

Benchmarking terminal emulators is complicated. Alacritty uses
[vtebench](https://github.com/alacritty/vtebench) to quantify terminal emulator
throughput and manages to consistently score better than the competition using
it. If you have found an example where this is not the case, please report a
bug.

Other aspects like latency or framerate and frame consistency are more difficult
to quantify. Some terminal emulators also intentionally slow down to save
resources, which might be preferred by some users.

If you have doubts about Alacritty's performance or usability, the best way to
quantify terminal emulators is always to test them with **your** specific
usecases.

**_Why isn't feature X implemented?_**

Alacritty has many great features, but not every feature from every other
terminal. This could be for a number of reasons, but sometimes it's just not a
good fit for Alacritty. This means you won't find things like tabs or splits
(which are best left to a window manager or [terminal multiplexer][tmux]) nor
niceties like a GUI config editor.

[tmux]: https://github.com/tmux/tmux

## License

Alacritty is released under the [Apache License, Version 2.0].

[Apache License, Version 2.0]: https://github.com/alacritty/alacritty/blob/master/LICENSE-APACHE
