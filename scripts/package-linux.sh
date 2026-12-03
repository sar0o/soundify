#!/usr/bin/env bash
# Linux paketleri: AppImage (her dağıtımda kurulumsuz çalışır, kendini günceller) ve .deb
# (Debian, Ubuntu, Mint…). Linux'ta çalışır (CI: ubuntu-22.04; glibc 2.35 ve sonrası).
# Önce: cargo build --release --bin Soundify
# Çıktı: dist-linux/Soundify-linux-x86_64.AppImage, dist-linux/soundify-linux-amd64.deb
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
BIN=target/release/Soundify
OUT=dist-linux
WORK=build-linux
APPIMAGETOOL_VERSION=1.9.1
[ -x "$BIN" ] || { echo "önce: cargo build --release --bin Soundify" >&2; exit 1; }

rm -rf "$OUT" "$WORK"
mkdir -p "$OUT" "$WORK"

# Masaüstü kaydı: uygulama menüsünde görünür; pencere `soundify` kimliğiyle eşleşir (main.rs).
desktop_entry() {
	cat <<EOF
[Desktop Entry]
Type=Application
Name=Soundify
GenericName=Music Player
GenericName[tr]=Müzik Çalar
Comment=Spotify and SoundCloud in one native player
Comment[tr]=Spotify ve SoundCloud tek oynatıcıda
Exec=soundify
Icon=soundify
Terminal=false
Categories=AudioVideo;Audio;Player;
Keywords=music;spotify;soundcloud;lyrics;player;
StartupWMClass=soundify
EOF
}

# Ortak ağaç: /usr/bin, simge, masaüstü kaydı.
tree() {
	local root=$1
	install -Dm755 "$BIN" "$root/usr/bin/soundify"
	strip "$root/usr/bin/soundify"
	install -Dm644 assets/icon-256.png "$root/usr/share/icons/hicolor/256x256/apps/soundify.png"
	mkdir -p "$root/usr/share/applications"
	desktop_entry >"$root/usr/share/applications/soundify.desktop"
}

# ── AppImage ──
APPDIR="$WORK/Soundify.AppDir"
tree "$APPDIR"
cp "$APPDIR/usr/share/applications/soundify.desktop" "$APPDIR/soundify.desktop"
cp assets/icon-256.png "$APPDIR/soundify.png"
ln -s soundify.png "$APPDIR/.DirIcon"
cat >"$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/soundify" "$@"
EOF
chmod +x "$APPDIR/AppRun"
TOOL="$WORK/appimagetool"
curl -fsSL -o "$TOOL" "https://github.com/AppImage/appimagetool/releases/download/$APPIMAGETOOL_VERSION/appimagetool-x86_64.AppImage"
chmod +x "$TOOL"
# CI'de FUSE yok: araç kendini açıp öyle çalışır.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$TOOL" --no-appstream "$APPDIR" "$OUT/Soundify-linux-x86_64.AppImage"

# ── .deb ──
DEB="$WORK/deb"
tree "$DEB"
mkdir -p "$DEB/DEBIAN"
cat >"$DEB/DEBIAN/control" <<EOF
Package: soundify
Version: $VERSION
Section: sound
Priority: optional
Architecture: amd64
Installed-Size: $(du -sk "$DEB/usr" | cut -f1)
Depends: libc6 (>= 2.35), libasound2t64 | libasound2, libssl3t64 | libssl3, libdbus-1-3, libgl1, libegl1, libxkbcommon0
Recommends: libxkbcommon-x11-0, xdg-desktop-portal, xdg-utils
Maintainer: sar0o <132088152+sar0o@users.noreply.github.com>
Homepage: https://sar0o.github.io/soundify-releases/
Description: Spotify and SoundCloud in one native player
 Soundify plays Spotify and SoundCloud from one queue and one library,
 with synced lyrics, listening stats and lossless local files.
EOF
dpkg-deb --root-owner-group -Zxz --build "$DEB" "$OUT/soundify-linux-amd64.deb"

# Paylaşılan kitaplıklar (günlükte görünsün: .deb bağımlılıkları bunlarla örtüşmeli).
readelf -d "$DEB/usr/bin/soundify" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort
ls -la "$OUT"
