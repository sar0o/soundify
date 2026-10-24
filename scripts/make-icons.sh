#!/bin/sh
# Logodan uygulama ikonlarını üretir. Çıktılar repoya girer; CI bu betiği çalıştırmaz.
#   assets/Soundify.icns       macOS paketi
#   assets/soundify.ico        Windows exe (PNG gömülü ICO)
#   assets/icon-256.png        pencere/dock ikonu (çalışma anında)
#   assets/icon-lol-256.png    Hextech teması seçilince pencere ikonu
#   assets/mark-96.png         kenar çubuğundaki logo (koyu temalar)
#   assets/mark-dark-96.png    kenar çubuğundaki logo (açık temalar)
# Gerekenler: python3, resvg (`cargo install resvg`), macOS'ta sips + iconutil.
set -eu
cd "$(dirname "$0")/.."

python3 -I design/logo/gen_final.py >/dev/null
mkdir -p assets
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

resvg -w 1024 -h 1024 design/logo/soundify-icon.svg "$TMP/icon-1024.png"
resvg -w 256 -h 256 design/logo/soundify-icon.svg assets/icon-256.png
resvg -w 256 -h 256 design/logo/soundify-icon-lol.svg assets/icon-lol-256.png
resvg -w 96 -h 96 design/logo/soundify-mark.svg assets/mark-96.png
resvg -w 96 -h 96 design/logo/soundify-mark-dark.svg assets/mark-dark-96.png

# macOS .icns
SET="$TMP/Soundify.iconset"
mkdir -p "$SET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$TMP/icon-1024.png" --out "$SET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d "$TMP/icon-1024.png" --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$SET" -o assets/Soundify.icns

# Windows .ico: her boyut ayrı PNG, ICO başlığıyla paketlenir.
for s in 16 24 32 48 64 128 256; do
  sips -z $s $s "$TMP/icon-1024.png" --out "$TMP/ico-$s.png" >/dev/null
done
python3 -I scripts/pack_ico.py assets/soundify.ico "$TMP"/ico-16.png "$TMP"/ico-24.png "$TMP"/ico-32.png \
  "$TMP"/ico-48.png "$TMP"/ico-64.png "$TMP"/ico-128.png "$TMP"/ico-256.png

ls -la assets
