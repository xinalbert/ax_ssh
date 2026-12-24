#!/bin/sh
set -eu

case "$#:${1:-}" in
    0:|1:--build-only) ;;
    *) printf 'Usage: %s [--build-only]\n' "$0" >&2; exit 2 ;;
esac

if [ "$(uname -s)" != Darwin ]; then
    printf '%s\n' 'The egui preview app bundle requires macOS.' >&2
    exit 1
fi

root_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root_dir"
target_dir=${CARGO_TARGET_DIR:-"$root_dir/target"}
mkdir -p "$target_dir"
target_dir=$(CDPATH= cd -- "$target_dir" && pwd)
app_dir="$target_dir/AxSSH egui Preview.app"

if [ -z "${AXSSH_BUILD_REVISION:-}" ] &&
    revision=$(git rev-parse --short=12 HEAD 2>/dev/null); then
    if [ -n "$(git status --porcelain)" ]; then
        revision="$revision-dirty"
    fi
    export AXSSH_BUILD_REVISION="$revision"
fi
cargo build --locked -p ax_ssh --bin ax_ssh_egui \
    --no-default-features --features egui-preview --target-dir "$target_dir"

resources_dir="$app_dir/Contents/Resources"
mkdir -p "$app_dir/Contents/MacOS" "$resources_dir/assets/fonts"
/usr/bin/install -m 0755 "$target_dir/debug/ax_ssh_egui" "$app_dir/Contents/MacOS/ax_ssh_egui"
cp "$root_dir/assets/ion/terminal_icon_all_formats/terminal_icon.icns" "$resources_dir/AxSSH.icns"
cp "$root_dir/LICENSE" "$root_dir/THIRD_PARTY_NOTICES.md" "$resources_dir/"
cp "$root_dir"/assets/fonts/*.txt "$resources_dir/assets/fonts/"
cat > "$app_dir/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>ax_ssh_egui</string>
    <key>CFBundleIconFile</key>
    <string>AxSSH.icns</string>
    <key>CFBundleIdentifier</key>
    <string>com.axssh.AxSSH.EguiPreview</string>
    <key>CFBundleName</key>
    <string>AxSSH egui Preview</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
</dict>
</plist>
PLIST
/usr/bin/codesign --force --sign - "$app_dir"

if [ "${1:-}" = --build-only ]; then
    printf '%s\n' "$app_dir"
else
    # Launch Services handles foreground activation, as when opening AxSSH.app from Finder.
    /usr/bin/open -n "$app_dir"
fi
