#!/usr/bin/env bash
# Build DB Napkin for macOS: a universal app (Apple Silicon and Intel) in a .dmg.
#
#   ./scripts/build-mac.sh    builds dist/DB-Napkin-<version>.dmg
#
# Needs Rust (https://rustup.rs) and the Xcode command line tools.
set -euo pipefail

cd "$(dirname "$0")/.."

fail() { echo "build-mac: $*" >&2; exit 1; }
[ "$(uname)" = "Darwin" ] || fail "run this on a Mac."
command -v cargo >/dev/null || fail "Rust is not installed. Install it with: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

echo "==> Building DB Napkin $version (arm64 + x86_64)"
rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --locked --target aarch64-apple-darwin
cargo build --release --locked --target x86_64-apple-darwin

app=dist/DB\ Napkin.app
rm -rf dist && mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/db-napkin" \
  target/aarch64-apple-darwin/release/db-napkin \
  target/x86_64-apple-darwin/release/db-napkin
sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"

# App icon from the 1024px PNG.
iconset=$(mktemp -d)/db-napkin.iconset
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) assets/icon.png --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/db-napkin.icns"

# Not signed with an Apple Developer ID: an ad-hoc signature lets Apple
# Silicon Macs run it after the usual "Open Anyway" step.
codesign --force --deep --sign - "$app"

echo "==> Making the disk image"
staging=$(mktemp -d)
cp -R "$app" "$staging/"
ln -s /Applications "$staging/Applications"
dmg="dist/DB-Napkin-$version.dmg"
hdiutil create -volname "DB Napkin" -srcfolder "$staging" -ov -format UDZO "$dmg" >/dev/null
echo
echo "Built $dmg"
