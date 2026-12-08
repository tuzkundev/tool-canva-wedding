#!/usr/bin/env bash
# Builds dist/CanvaWedding.dmg: a universal (Apple Silicon + Intel) CanvaWedding.app.
# Secrets are compiled in from the repo-root .env (see crates/core/build.rs), so never publish the .dmg.
# Usage: scripts/build-dmg.sh            (universal)
#        ARCHS=aarch64 scripts/build-dmg.sh   (Apple Silicon only, faster, less disk)
set -euo pipefail
cd "$(dirname "$0")/.."

APP_NAME="CanvaWedding"
DISPLAY_NAME="Điền thiệp cưới"
BUNDLE_ID="vn.canvawedding.app"
BIN="canva-wedding"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
ARCHS="${ARCHS:-aarch64 x86_64}"
OUT="dist"
APP="$OUT/$APP_NAME.app"

[ -f .env ] || echo "Cảnh báo: không có .env, app sẽ thiếu key Canva/Gemini." >&2

binaries=()
for arch in $ARCHS; do
  target="$arch-apple-darwin"
  if ! rustup target list --installed | grep -qx "$target"; then
    echo "Bỏ qua $target: chưa cài (rustup target add $target)." >&2
    continue
  fi
  cargo build --release -p "$BIN" --target "$target"
  binaries+=("target/$target/release/$BIN")
done
[ ${#binaries[@]} -gt 0 ] || { echo "Không build được kiến trúc nào." >&2; exit 1; }

rm -rf "$APP" "$OUT/$APP_NAME.dmg"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create "${binaries[@]}" -output "$APP/Contents/MacOS/$BIN"
cp crates/app/assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$APP_NAME</string>
  <key>CFBundleDisplayName</key><string>$DISPLAY_NAME</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleExecutable</key><string>$BIN</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
</dict>
</plist>
PLIST

# Ad-hoc signature: required to run on Apple Silicon; not an Apple Developer ID (users approve the first launch).
codesign --force --deep --sign - "$APP"

staging="$(mktemp -d)"
cp -R "$APP" "$staging/"
ln -s /Applications "$staging/Applications"
hdiutil create -volname "$DISPLAY_NAME" -srcfolder "$staging" -ov -format UDZO "$OUT/$APP_NAME.dmg" >/dev/null
rm -rf "$staging"

echo "Đã tạo $OUT/$APP_NAME.dmg ($(lipo -archs "$APP/Contents/MacOS/$BIN"))"
