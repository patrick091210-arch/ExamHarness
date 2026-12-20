#!/bin/bash
# Build an Apple Silicon APForge.app and .dmg. Reports the artifact paths and sizes.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This script builds a macOS .app and .dmg. Current OS: $(uname -s)" >&2
  exit 1
fi
if [[ "$(uname -m)" != "arm64" ]]; then
  echo "This script targets Apple Silicon. Current arch: $(uname -m)" >&2
  exit 1
fi

bash "$ROOT/scripts/fetch-tectonic.sh"
npm install
npm run tauri build -- --target aarch64-apple-darwin --bundles app,dmg

APP="$(find "$ROOT/src-tauri/target" -type d -name 'APForge.app' | head -n 1)"
DMG="$(find "$ROOT/src-tauri/target" -type f -name '*.dmg' | head -n 1)"

if [[ -z "$APP" || ! -d "$APP" ]]; then
  echo "APForge.app was not produced." >&2
  exit 1
fi
if [[ -z "$DMG" || ! -f "$DMG" ]]; then
  echo "APForge .dmg was not produced." >&2
  exit 1
fi

SIDECAR=""
for candidate in \
  "$APP/Contents/MacOS/tectonic" \
  "$APP/Contents/MacOS/tectonic-aarch64-apple-darwin"
do
  if [[ -x "$candidate" ]]; then
    SIDECAR="$candidate"
    break
  fi
done
if [[ -z "$SIDECAR" ]]; then
  echo "Bundled Tectonic sidecar is missing from $APP" >&2
  ls -la "$APP/Contents/MacOS" >&2 || true
  exit 1
fi

echo "APP $APP $(du -sh "$APP" | awk '{print $1}')"
echo "DMG $DMG $(du -sh "$DMG" | awk '{print $1}')"
echo "SIDECAR $SIDECAR $(du -sh "$SIDECAR" | awk '{print $1}')"
"$SIDECAR" --version
