#!/usr/bin/env bash
# Build a Debian package of DB Napkin on this machine.
#
#   ./scripts/build-deb.sh            builds dist/db-napkin_<version>_<arch>.deb
#   ./scripts/build-deb.sh --install  builds it, then installs it with apt
#
# Needs a recent Rust (see rust-version in Cargo.toml) and a C linker. The
# distributions' own Rust packages are too old, so use rustup (also in apt):
#   sudo apt install rustup build-essential && rustup default stable
set -euo pipefail

cd "$(dirname "$0")/.."

fail() { echo "build-deb: $*" >&2; exit 1; }

min_rust=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
install_hint="Install it with: sudo apt install rustup build-essential && rustup default stable"

command -v cargo >/dev/null || fail "Rust is not installed. $install_hint"
rust=$(rustc --version 2>/dev/null | awk '{print $2}')
if [ "$(printf '%s\n%s\n' "$min_rust" "$rust" | sort -V | head -n 1)" != "$min_rust" ]; then
  fail "Rust $rust is too old; DB Napkin needs $min_rust or newer. With rustup: rustup update stable. If Rust came from apt (the cargo package): sudo apt install rustup && rustup default stable"
fi
command -v cc >/dev/null || fail "No C linker found. Run: sudo apt install build-essential"
command -v dpkg-deb >/dev/null || fail "dpkg-deb is missing; this script needs Debian or Ubuntu."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
arch=$(dpkg --print-architecture)

echo "==> Building DB Napkin $version ($arch)"
cargo build --release --locked
bin=target/release/db-napkin

# The C library version the binary was linked against, so apt refuses to
# install it on a system too old to run it.
glibc=$(objdump -T "$bin" 2>/dev/null | grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' | sed 's/GLIBC_//' | sort -V | tail -n 1 || true)
[ -n "$glibc" ] || glibc=$(getconf GNU_LIBC_VERSION | awk '{print $2}')

# Graphics, keyboard and windowing libraries are loaded at run time, so
# they are listed here rather than detected.
depends="libc6 (>= $glibc), libgcc-s1, libgl1, libegl1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrender1, libwayland-client0, libwayland-egl1"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
install -Dm755 "$bin" "$stage/usr/bin/db-napkin"
id=io.github.gmiddleton.db-napkin
install -Dm644 packaging/linux/$id.desktop "$stage/usr/share/applications/$id.desktop"
install -Dm644 packaging/linux/$id.xml "$stage/usr/share/mime/packages/$id.xml"
install -Dm644 packaging/linux/$id.metainfo.xml "$stage/usr/share/metainfo/$id.metainfo.xml"
install -Dm644 assets/icon-512.png "$stage/usr/share/icons/hicolor/512x512/apps/$id.png"
install -Dm644 assets/fonts/OFL.txt "$stage/usr/share/doc/db-napkin/fonts-OFL.txt"

size=$(du -sk "$stage/usr" | cut -f1)
mkdir -p "$stage/DEBIAN"
cat > "$stage/DEBIAN/control" <<EOF
Package: db-napkin
Version: $version
Architecture: $arch
Maintainer: Graham Middleton <5668523+gmiddleton@users.noreply.github.com>
Installed-Size: $size
Depends: $depends
Recommends: xdg-desktop-portal
Conflicts: napkin
Replaces: napkin
Section: devel
Priority: optional
Homepage: https://github.com/gmiddleton/db-napkin
Description: Quick scratchpad for sketching database tables
 DB Napkin is a fast, minimal grid for sketching database designs in
 meetings: type column names, turn cells into tables, draw lines between
 related columns, zoom, and export to Excel.
EOF

mkdir -p dist
deb="dist/db-napkin_${version}_${arch}.deb"
dpkg-deb --root-owner-group --build "$stage" "$deb" >/dev/null
echo
echo "Built $deb ($(du -h "$deb" | cut -f1))"

if [ "${1:-}" = "--install" ]; then
  echo "==> Installing"
  sudo apt install -y "./$deb"
  echo "Installed. DB Napkin is in your app launcher, or run: db-napkin"
else
  echo "Install it with: sudo apt install ./$deb"
fi
