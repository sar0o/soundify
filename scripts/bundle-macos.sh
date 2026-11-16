#!/bin/sh
# macOS için Soundify.app paketi üretir: target/release/Soundify.app
# Ad-hoc imzalı (kişisel kullanım); başka Mac'te ilk açılışta sağ tık → Aç gerekir.
# SESTEN=1: sesten sözlü sürüm (`sesten` özelliği; GitHub'da Soundify-SestenSoz-Mac.zip).
set -eu
cd "$(dirname "$0")/.."

if [ -n "${SESTEN:-}" ]; then
  cargo build --release --features sesten --bin Soundify
else
  cargo build --release --bin Soundify
fi
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP=target/release/Soundify.app

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/Soundify "$APP/Contents/MacOS/Soundify"
cp assets/Soundify.icns "$APP/Contents/Resources/Soundify.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Soundify</string>
  <key>CFBundleDisplayName</key><string>Soundify</string>
  <key>CFBundleIdentifier</key><string>com.sar0o.soundify</string>
  <key>CFBundleExecutable</key><string>Soundify</string>
  <key>CFBundleIconFile</key><string>Soundify</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

codesign --force --deep --sign - "$APP" 2>/dev/null || echo "uyarı: imzalanamadı"
echo "$APP"
