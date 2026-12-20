#!/bin/bash
# Download the Apple Silicon Tectonic sidecar used by APForge packaging and tests.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/src-tauri/binaries/tectonic-aarch64-apple-darwin"
if [[ -x "$DEST" ]]; then
  echo "Tectonic sidecar already present: $DEST"
  "$DEST" --version
  exit 0
fi
mkdir -p "$ROOT/src-tauri/binaries"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
URL="https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.15.0/tectonic-0.15.0-aarch64-apple-darwin.tar.gz"
echo "Downloading Tectonic 0.15.0 for aarch64-apple-darwin"
curl -fsSL -o "$TMP/tectonic.tar.gz" "$URL"
tar -xzf "$TMP/tectonic.tar.gz" -C "$TMP"
install -m 755 "$TMP/tectonic" "$DEST"
"$DEST" --version
echo "Wrote $DEST"
