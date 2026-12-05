#!/usr/bin/env bash
# Build the Flatpak of DB Napkin from this checkout, and install it for the
# current user.
#
#   ./scripts/build-flatpak.sh          builds and installs it
#   flatpak run io.github.gmiddleton.db-napkin
#
# Needs flatpak-builder (sudo apt install flatpak-builder) and Python 3.11+.
# Downloads the freedesktop runtime and SDK from Flathub the first time.
set -euo pipefail

cd "$(dirname "$0")/.."

fail() { echo "build-flatpak: $*" >&2; exit 1; }
command -v flatpak-builder >/dev/null || fail "flatpak-builder is missing. Run: sudo apt install flatpak-builder"

id=io.github.gmiddleton.db-napkin
manifest=packaging/flatpak/$id.yml
work=.flatpak-builder
mkdir -p "$work"

# Every crate in Cargo.lock, for the offline build.
python3 scripts/flatpak-cargo-sources.py Cargo.lock > packaging/flatpak/cargo-sources.json

flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak-builder --user --install --force-clean --install-deps-from=flathub \
  --state-dir="$work" "$work/build" "$manifest"

echo
echo "Installed. Run it with: flatpak run $id"
