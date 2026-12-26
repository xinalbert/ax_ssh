#!/bin/sh
set -eu

case "$#:${1:-}" in
    0:|1:--build-only) ;;
    *) printf 'Usage: %s [--build-only]\n' "$0" >&2; exit 2 ;;
esac

if [ "$(uname -s)" != Darwin ]; then
    printf '%s\n' 'The AxSSH app bundle requires macOS.' >&2
    exit 1
fi

root_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root_dir"
target_dir=${CARGO_TARGET_DIR:-"$root_dir/target"}
mkdir -p "$target_dir"
target_dir=$(CDPATH= cd -- "$target_dir" && pwd)
app_dir="$target_dir/AxSSH.app"

if [ -z "${AXSSH_BUILD_REVISION:-}" ] &&
    revision=$(git rev-parse --short=12 HEAD 2>/dev/null); then
    if [ -n "$(git status --porcelain)" ]; then
        revision="$revision-dirty"
    fi
    export AXSSH_BUILD_REVISION="$revision"
fi
cargo build --release --locked -p ax_ssh --bin ax_ssh_egui \
    --no-default-features --features egui-preview --target-dir "$target_dir"

AXSSH_BINARY_PATH="$target_dir/release/ax_ssh_egui" \
    sh "$root_dir/packaging/macos/build-app.sh" "$app_dir" >&2

if [ "${1:-}" = --build-only ]; then
    printf '%s\n' "$app_dir"
else
    # Launch Services handles foreground activation, as when opening AxSSH.app from Finder.
    /usr/bin/open -n "$app_dir"
fi
