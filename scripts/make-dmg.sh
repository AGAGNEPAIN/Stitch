#!/usr/bin/env bash
# Crée un .dmg (glisser « PR viewer » dans Applications) à partir de l'app construite par bundle-macos.sh.
# Usage : ./scripts/bundle-macos.sh --no-install && ./scripts/make-dmg.sh
set -euo pipefail

cd "$(dirname "$0")/.."
APP_NAME="PR viewer"
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
APP="target/release/${APP_NAME}.app"
DMG="target/release/PR-viewer-${VERSION}-$(uname -m).dmg"

if [[ ! -d "$APP" ]]; then
  echo "✗ ${APP} introuvable : lance d'abord ./scripts/bundle-macos.sh --no-install" >&2
  exit 1
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"

rm -f "$DMG"
hdiutil create -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
echo "✓ $DMG"
