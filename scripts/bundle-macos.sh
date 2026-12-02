#!/usr/bin/env bash
# Construit « Stitch.app » et l'installe dans /Applications.
# Usage : ./scripts/bundle-macos.sh [--no-install]
set -euo pipefail

cd "$(dirname "$0")/.."
APP_NAME="Stitch"
BUNDLE_ID="io.github.agagnepain.stitch" # identique à BUNDLE_ID dans src/notify.rs (vérifié par un test)
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
APP="target/release/${APP_NAME}.app"

echo "→ Compilation release…"
cargo build --release

echo "→ Assemblage de ${APP}…"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/stitch "$APP/Contents/MacOS/stitch"

# Icône .icns à partir de assets/icon.png (outils fournis avec macOS).
ICONSET="target/release/icon.iconset"
rm -rf "$ICONSET" && mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
  sips -z $size $size assets/icon.png --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) assets/icon.png --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/icon.icns"

# LSUIElement = true : pas d'icône dans le Dock, l'app vit dans la barre de menus.
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>${APP_NAME}</string>
  <key>CFBundleDisplayName</key><string>${APP_NAME}</string>
  <key>CFBundleIdentifier</key><string>${BUNDLE_ID}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleExecutable</key><string>stitch</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Signature ad hoc (suffisante pour un usage local).
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true

if [[ "${1:-}" != "--no-install" ]]; then
  echo "→ Installation dans /Applications…"
  pkill -x stitch 2>/dev/null || true
  # Ancien nom de l'app (avant Stitch).
  pkill -x pr-viewer 2>/dev/null || true
  rm -rf "/Applications/PR viewer.app"
  rm -rf "/Applications/${APP_NAME}.app"
  cp -R "$APP" /Applications/
  open "/Applications/${APP_NAME}.app"
  echo "✓ Installé. L'icône est dans la barre de menus."
else
  echo "✓ Bundle prêt : $APP"
fi
