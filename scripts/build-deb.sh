#!/usr/bin/env bash
# Build a Debian package of Napkin on this machine.
#
#   ./scripts/build-deb.sh            builds dist/napkin_<version>_<arch>.deb
#   ./scripts/build-deb.sh --install  builds it, then installs it with apt
#
# Needs Node.js 18 or newer (Debian 12: sudo apt install nodejs npm).
set -euo pipefail

cd "$(dirname "$0")/.."

fail() { echo "build-deb: $*" >&2; exit 1; }

command -v node >/dev/null || fail "Node.js is not installed. Run: sudo apt install nodejs npm"
command -v npm  >/dev/null || fail "npm is not installed. Run: sudo apt install npm"
major=$(node -p 'process.versions.node.split(".")[0]')
[ "$major" -ge 18 ] || fail "Node.js 18 or newer is needed; this is $(node -v)."
command -v ar >/dev/null || fail "'ar' is missing. Run: sudo apt install binutils"

case "$(dpkg --print-architecture 2>/dev/null || uname -m)" in
  amd64|x86_64)  arch=x64 ;;
  arm64|aarch64) arch=arm64
                 # electron-builder only ships its packaging tool for x64.
                 command -v fpm >/dev/null || fail "On arm64, install fpm first: sudo apt install ruby && sudo gem install fpm"
                 export USE_SYSTEM_FPM=true ;;
  *) fail "Unsupported architecture: $(uname -m)" ;;
esac

echo "==> Installing build dependencies"
npm ci --no-audit --no-fund

echo "==> Building the .deb ($arch)"
npm run bundle
npx electron-builder --linux deb "--$arch" --publish never

deb=$(ls -t dist/*.deb | head -n 1)
echo
echo "Built $deb"

if [ "${1:-}" = "--install" ]; then
  echo "==> Installing"
  sudo apt install -y "./$deb"
  echo "Installed. Napkin is in your app launcher."
else
  echo "Install it with: sudo apt install ./$deb"
fi
