#!/usr/bin/env bash
# Build MercuryNotifier.app (own icon + bundle ID, ad-hoc signed) into DEST_DIR.
# Needs only Apple tools: clang, sips, iconutil, plutil, codesign. No downloads.
set -euo pipefail
[[ $# -eq 1 && "$1" == /* ]] || { echo "Usage: $0 ABSOLUTE_DEST_DIR" >&2; exit 2; }
[[ "$(uname -s)" == Darwin ]] || { echo "macOS only" >&2; exit 2; }
dest="$1"
src="$(cd "$(dirname "${BASH_SOURCE[0]}")/../assets/macos-notifier" && pwd -P)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
app="$work/MercuryNotifier.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$src/Info.plist" "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null

# Render the SVG to a 1024px PNG, then to every iconset size. icon-16.png and
# icon-32.png are the pixel-grid versions of the same icon (rendered from
# assets/brand/icon-16.svg and icon-32.svg); qlmanage cannot rasterize those
# two at their native grid, so they ship as small PNGs and are used as is.
qlmanage -t -s 1024 -o "$work" "$src/icon.svg" >/dev/null 2>&1
master="$work/icon.svg.png"
[[ -f "$master" ]] || { echo "could not render icon.svg" >&2; exit 1; }
iconset="$work/MercuryNotifier.iconset"
mkdir "$iconset"
cp "$src/icon-16.png" "$iconset/icon_16x16.png"
cp "$src/icon-32.png" "$iconset/icon_16x16@2x.png"
cp "$src/icon-32.png" "$iconset/icon_32x32.png"
sips -z 64 64 "$master" --out "$iconset/icon_32x32@2x.png" >/dev/null
for size in 128 256 512; do
    sips -z "$size" "$size" "$master" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size * 2))" "$((size * 2))" "$master" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/MercuryNotifier.icns"

clang -fobjc-arc -O2 -Wno-deprecated-declarations -mmacosx-version-min=11.0 -framework Cocoa \
    -o "$app/Contents/MacOS/MercuryNotifier" "$src/main.m"
codesign --force --sign - --identifier dev.mercury.notifier "$app"
codesign --verify --strict "$app"

mkdir -p "$dest"
rm -rf "$dest/MercuryNotifier.app"
mv "$app" "$dest/MercuryNotifier.app"
