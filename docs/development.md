[简体中文](development.zh.md) · [Documentation index](README.md)

# Development

## Requirements

Use Rust 1.95.0 or newer. egui and eframe are pinned to 0.38.1. On Ubuntu
install `build-essential cmake pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-0 libasound2-dev`.
Use Xcode command line tools on macOS and the matching MSVC tools on Windows.

## Run the desktop application

```bash
cargo run --locked
sh scripts/run-macos.sh --build-only  # macOS only, packages AxSSH.app
```

The default build and release packaging use egui through `ax_ssh`. Omit
`--build-only` to launch the new macOS bundle. The desktop uses eframe's wgpu renderer.

### Development screenshot endpoint

On macOS and Linux, start a development build with `AXSSH_DEV_SCREENSHOT=1`.
AxSSH prints the path to its private Unix socket in the launching terminal.

```sh
AXSSH_DEV_SCREENSHOT=1 cargo run --locked
```

From a second terminal, set `socket` to the printed path and request a PNG.

```sh
socket='/path/from/launch/output/capture.sock'
umask 077
curl --fail --show-error --silent --unix-socket "$socket" \
  http://localhost/screenshot.png --output axssh.png
```

The PNG includes the whole rendered main window, including tabs, sidebar,
terminal panes and egui dialogs. Add `?window=1` for the first detached window,
`?window=2` for the second, and so on. Native window decorations and the
macOS system menu bar are outside the rendered area. Restore a minimized
window before requesting its frame. The socket is accessible to the launching
user. Release builds omit the endpoint.

## Verification boundaries

```bash
cargo fmt --all -- --check
cargo check --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo tree --workspace --locked --offline -e normal,build,dev --prefix none
python3 scripts/check_repository.py
python3 scripts/generate_system_icons.py --check
```

CI builds and lints each release target and runs tests on matching native runners.
Verify startup, shutdown, workspace restore, local shells, real SSH/SFTP and
native input from the packaged application. The user confirms visual
acceptance. The dependency graph must exclude Slint and its build dependencies.

## Interface translations

Fluent messages live in `translations/<locale>/egui.ftl`. For another locale
add `language.json` and register its catalog in `app/i18n.rs`. The application
tests verify catalog completeness, arguments, fallbacks and bundled font
coverage. See the [translation workflow](../translations/README.md).

## Platform packages

Build a macOS application bundle with:

```bash
packaging/macos/build-app.sh
```

Local, single-architecture release, and universal bundles use
`packaging/macos/sign-app.sh` after all resources and executable slices are
final. This applies and verifies an ad-hoc signature with the fixed
`com.axssh.AxSSH` identifier; no signing certificate is required. Run the native
identity checks with `python3 -m unittest scripts/test_macos_signing.py -v`.

When macOS requests access to a saved credential, choose **Always Allow** in
the system Keychain dialog to keep that item's grant after restarting the same
AxSSH build. Enter the device/login password only in that system dialog.
**Allow Once** covers only the current request. Reuse the same packaged app:
ad-hoc signatures identify the exact code, so recompilation or upgrading can
require authorization again even if the displayed version is unchanged.
Keychain locking and revoked access still follow system policy. AxSSH does not
modify the item's access controls or write an application authorization flag.

### Cross-compile Windows on macOS

Windows CI and releases target `x86_64-pc-windows-msvc` and
`aarch64-pc-windows-msvc`. Both run check, strict all-target Clippy, build, and
tests on native runners. ARM64 uses `windows-11-arm`; the shared
`setup-windows-arm64-build` action initializes the native ARM64 Visual Studio
developer environment, selects LLVM `clang-cl` for AWS-LC, and
sets the LLVM/libclang and Visual Studio VC paths for the native build, including VS 2026.
The [runner image manifest](https://github.com/actions/runner-images/blob/main/images/windows/Windows11-VS2026-Arm64-Readme.md)
lists the installed ARM64 C++ tools. The cross-compilation example below targets
x86_64; ARM64 release validation belongs to the native CI job.
The `aws-lc-sys` dependency also needs NASM when it builds its x86_64 Windows
assembly. The MSVC cross-link also needs the full Homebrew LLVM toolchain:
`llvm-lib` is supplied by LLVM and `lld-link` by the separate `lld` formula.
On macOS, install these tools, the Rust target, and `cargo-xwin` once:

```bash
brew install nasm llvm lld
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin --locked
```

Homebrew keeps LLVM and LLD keg-only. Put their tools first on `PATH` for the
build (the `brew --prefix` form works on both Apple Silicon and Intel macOS):

```bash
export PATH="$(brew --prefix llvm)/bin:$(brew --prefix lld)/bin:$PATH"
```

Build the Windows release binary from the repository root:

```bash
cargo xwin build --release --locked --target x86_64-pc-windows-msvc
```

The first `cargo xwin` build may download the Windows SDK/CRT files, so it
requires network access. If the build reports `NASM command not found`,
`llvm-lib` not found, or `lld-link` not found, install the tools above, export
the `PATH`, and rerun the same command. The executable is written to:

```text
target/x86_64-pc-windows-msvc/release/ax_ssh.exe
```

Create a portable ZIP with the runtime font resources and license notices:

```bash
stage="AxSSH-windows-x86_64"
rm -rf "$stage" "$stage.zip"
mkdir -p "$stage/assets/fonts"
cp target/x86_64-pc-windows-msvc/release/ax_ssh.exe "$stage/AxSSH.exe"
cp -R assets/fonts/. "$stage/assets/fonts/"
cp LICENSE THIRD_PARTY_NOTICES.md "$stage/"
ditto -c -k --sequesterRsrc --keepParent "$stage" "$stage.zip"
```

Copy the resulting ZIP to the Windows host and extract it as a directory.
Keep `assets/fonts/` beside `AxSSH.exe`; Maple Mono NF CN is required for the
single deterministic Han fallback, while Iosevka Term and Monaspace Neon remain
selectable primary families. JetBrains Mono is embedded and remains available
when testing the executable alone, but its Terminal Chinese fallback requires
the Maple runtime files. The cross-compiled binary still
needs manual validation on Windows for ConPTY, native window behavior,
credentials, and real SSH connections.

On Windows, `crates/axssh-desktop/build.rs` embeds the executable resource.
On Linux, `cargo deb --package ax_ssh` reads `[package.metadata.deb]` from the
desktop manifest to install the desktop entry, executable, hicolor icons,
runtime fonts and their licenses, `LICENSE`, and `THIRD_PARTY_NOTICES.md`. Release CI uses the same metadata with
`cargo-deb` 3.7.0 and `--no-build --no-strip --target <target>` after the release
build. Keep the asset source prefix `target/release/ax_ssh`: cargo-deb resolves
it to the selected target directory. Runtime package dependencies are detected
on the native Linux runner. See the [upstream asset contract](https://github.com/kornelski/cargo-deb#packagemetadatadeb-options). The macOS bundle keeps both notice files in
`Contents/Resources`. A Windows distribution must ship them beside the
executable or in its installer documentation. Platform shell caches may need
to be refreshed before a replaced icon appears.
The [RPM spec](../packaging/linux/axssh.spec) packages the same Linux release
executable with the desktop entry, hicolor icons, fonts, and license notices.
On Rocky Linux, download the RPM for your architecture and install it with
`sudo dnf install ./AxSSH-YYYY-MM-DD-linux-x86_64.rpm`, using the downloaded filename.

## GitHub releases

The repository uses date-based releases. The first public tag for a date uses
`YYYY-MM-DD`; a later release that day uses a positive revision suffix such as
`YYYY-MM-DD-1`. The first form maps to Cargo/Debian `YYYY.M.D` and macOS build
`YYYYMMDD`; the revision example maps to Cargo `YYYY.M.D+1`, Debian
`YYYY.M.D-1`, and macOS build `YYYYMMDD.1`, while its macOS short version stays
`YYYY.M.D`. On the default branch, synchronize the date tag with the committed
release metadata, then create and push an annotated tag:

```bash
python3 scripts/release_version.py sync --tag 2026-08-12
git add crates/axssh-desktop/Cargo.toml Cargo.lock packaging/macos/Info.plist
git commit -m "Release 2026-08-12"
git tag -a 2026-08-12 -m "AxSSH 2026-08-12"
git push
git push origin 2026-08-12
```

Pushing a valid annotated `YYYY-MM-DD[-N]` tag directly starts the Release
workflow. It verifies the tag and checked-in metadata before building and
publishes these assets:

- Windows x86_64 and ARM64 ZIPs (`windows-x86_64` and `windows-aarch64`) with the
  executable, bundled fonts, and license notices
- Linux x86_64 and aarch64 TAR.GZ archives plus matching `.deb` and `.rpm`
  packages. The RPM Version is `YYYY.M.D` and its Release starts at `1`,
  increasing to `N+1` for a same-day tag suffix `-N`
- macOS Apple Silicon (`macos-aarch64`), Intel (`macos-x86_64`), and universal
  `.app` ZIPs; every bundle contains the same icon, runtime fonts, and license
  notices, while the universal executable is assembled from the two native
  binaries

CI writes the shared Cargo cache only after successful default-branch runs;
failed jobs and pull-request/tag runs cannot save it. Release jobs restore that
cache but never save into it. The cache key includes the target triple, Rust
version, and `Cargo.lock` fingerprint, so a changed lockfile or different
architecture cannot reuse an incompatible cache.
Linux jobs select Clang 21 before restoring caches and include the compiler and
libclang selection in the cache fingerprint. The same setup covers both Linux
architectures, coverage, MSRV, and release preflight/build. The runners remain
Ubuntu 22.04, retaining its glibc baseline and system libstdc++ rather than
raising the runtime baseline to fix a build-tool incompatibility.
CI independently checks, lints, and links Windows x86_64/ARM64, Linux x86_64/aarch64,
and macOS arm64/x86_64. Every matrix job runs `cargo check --workspace --target`, strict
`cargo clippy --workspace --all-targets --target`, and `cargo build --workspace --target`; tests use
`cargo test --workspace --target` only when that target is native to its GitHub runner. The
Intel macOS job therefore compiles but does not execute x86_64 tests on the
Apple Silicon runner.
CI and Release pin these macOS jobs, including universal bundle assembly, to
the ARM64 `macos-15` runner. GitHub retired `macos-14` on November 2, 2026;
jobs using that label can be cancelled with a runner configuration error before
any build or cache step runs. This failure is separate from cache storage
limits. See the [runner retirement announcement](https://github.blog/changelog/2026-10-01-github-actions-macos-14-runner-image-retirement/).
Releases always compile a fresh `--release --locked` binary and never publish
CI's check or debug artifacts.

The release workflow verifies that the pushed ref names an annotated release
tag and that the Cargo package, lockfile, and macOS bundle metadata agree
before compiling. There is no Create or Retry workflow, tag CI dispatch, or
polling chain. Re-run the failed Release run from GitHub Actions for the same
immutable tag. The local
`packaging/macos/build-app.sh` script consumes the checked-in version and does
not mutate release metadata.

Before creating the GitHub Release, the workflow asks GitHub for the most recent
published, non-draft, non-prerelease AxSSH date tag and passes it to
`scripts/generate_release_highlights.py`. This explicit baseline prevents a
failed tag that never produced a GitHub Release from becoming the next
comparison point. The helper then writes a short, categorized **Highlights**
prefix with immutable commit links and a full-changelog comparison link. It
excludes implementation-tracking commit subjects and lists each selected commit
once, with at most eight recent commits per category. `softprops/action-gh-release` receives that file through `body_path` while
`generate_release_notes: true` remains enabled, so GitHub provides the complete
automatic change list below the curated prefix. The helper and its Git-backed
range behavior are covered by `scripts/test_generate_release_highlights.py` in CI.

## Runtime logs

About can open the log directory and copy public build information. When
reporting a crash, attach logs from the relevant time and remove private paths
or content first. See [Architecture](architecture.md) for ownership.
