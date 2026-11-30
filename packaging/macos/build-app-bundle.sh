#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP_MANIFEST="$ROOT/products/vityo_app/Cargo.toml"
AGENT_MANIFEST="$ROOT/products/vityo_coding_agent/Cargo.toml"
APP_TARGET="$ROOT/products/vityo_app/target/release"
AGENT_TARGET="$ROOT/products/vityo_coding_agent/target/release"
BUNDLE="$APP_TARGET/Vityo.app"
CONTENTS="$BUNDLE/Contents"
ICON_SOURCE="$ROOT/products/vityo_app/assets/icons/vityo_512.png"
VERSION="$(awk '/^\[workspace\.package\]/{f=1;next} /^\[/{f=0} f && /^version = /{gsub(/"/,"",$3); print $3; exit}' "$APP_MANIFEST")"
if [[ -z "$VERSION" ]]; then
  echo "error: unable to resolve workspace version from $APP_MANIFEST" >&2
  exit 1
fi

cargo build --release --manifest-path "$APP_MANIFEST" --bin vityo
cargo build --release --manifest-path "$AGENT_MANIFEST" --bin vityo-coding-agent

rm -rf "$BUNDLE"
mkdir -p "$CONTENTS/MacOS" "$CONTENTS/Helpers" "$CONTENTS/Resources"
cp "$APP_TARGET/vityo" "$CONTENTS/MacOS/vityo"
cp "$AGENT_TARGET/vityo-coding-agent" "$CONTENTS/Helpers/vityo-coding-agent"
chmod +x "$CONTENTS/MacOS/vityo" "$CONTENTS/Helpers/vityo-coding-agent"

cat > "$CONTENTS/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>io.vityo.desktop</string>
  <key>CFBundleName</key><string>Vityo</string>
  <key>CFBundleDisplayName</key><string>Vityo</string>
  <key>CFBundleExecutable</key><string>vityo</string>
  <key>CFBundleVersion</key><string>__VITYO_VERSION__</string>
  <key>CFBundleShortVersionString</key><string>__VITYO_VERSION__</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>CFBundleIconFile</key><string>Vityo</string>
</dict>
</plist>
PLIST

sed -i '' "s/__VITYO_VERSION__/$VERSION/g" "$CONTENTS/Info.plist"

if [[ -f "$ICON_SOURCE" ]] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICON_TMP="$(mktemp -d "${TMPDIR:-/tmp}/Vityo-icon.XXXXXX")"
  ICONSET="$ICON_TMP/Vityo.iconset"
  mkdir -p "$ICONSET"
  trap 'rm -rf "$ICON_TMP"' EXIT
  for spec in "16 icon_16x16.png" "32 icon_16x16@2x.png" "32 icon_32x32.png" "64 icon_32x32@2x.png" "128 icon_128x128.png" "256 icon_128x128@2x.png" "256 icon_256x256.png" "512 icon_256x256@2x.png" "512 icon_512x512.png" "1024 icon_512x512@2x.png"; do
    read -r size name <<<"$spec"
    sips -z "$size" "$size" "$ICON_SOURCE" --out "$ICONSET/$name" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$CONTENTS/Resources/Vityo.icns"
  rm -rf "$ICON_TMP"
  trap - EXIT
else
  echo "warning: Vityo.icns skipped; source icon, sips, or iconutil unavailable" >&2
fi

if [[ "$(uname -s)" == "Darwin" ]] && command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$BUNDLE"
fi

echo "built $BUNDLE"
