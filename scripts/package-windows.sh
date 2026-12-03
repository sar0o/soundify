#!/bin/sh
# Windows paketi (Mac'ten çapraz derleme): dist/Soundify.exe (taşınabilir) ve
# dist/Soundify-Kurulum-<sürüm>.exe (kurulum programı).
# SESTEN=1: sesten sözlü sürüm → dist/Soundify-SestenSoz-Windows-<sürüm>.exe (adında "kurulum"
# bilerek yok: eski sürümlerin güncelleyicisi yalnız sade kurulumu seçsin, bkz. src/update.rs).
# Gerekenler: rustup target add x86_64-pc-windows-gnu; brew install mingw-w64 makensis
set -eu
cd "$(dirname "$0")/.."

TARGET=x86_64-pc-windows-gnu
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

# Rust'ın kendi mingw kitaplıkları kullanılır; C bağımlılıkları (SQLite, mimalloc) mingw-gcc ile.
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
if [ -n "${SESTEN:-}" ]; then
  FEATURES="--features sesten"
  SETUP="dist/Soundify-SestenSoz-Windows-$VERSION.exe"
else
  FEATURES=""
  SETUP="dist/Soundify-Kurulum-$VERSION.exe"
fi
# shellcheck disable=SC2086
cargo build --release --target "$TARGET" --bin Soundify $FEATURES

# Kod imzası. Windows'taki SmartScreen uyarısını yalnızca geçerli bir kod imzalama sertifikası
# kaldırır; uygulamanın içinden kapatmanın yolu yok. Haziran 2023'ten beri özel anahtar donanım
# token'ında ya da bulut HSM'inde durmak zorunda, yani her CA'nın kendi aracı var (SSL.com
# CodeSignTool, DigiCert KeyLocker, token'la signtool...). Bu yüzden imzalayan komutu dışarıdan
# veriyoruz: IMZA_KOMUT, tek argüman olarak verilen PE dosyasını yerinde imzalamalı.
#   IMZA_KOMUT=~/bin/soundify-imzala scripts/package-windows.sh
# IMZA_KOMUT yoksa paket imzasız çıkar (bugünkü durum).
imzala() {
  [ -n "${IMZA_KOMUT:-}" ] || return 0
  echo "imzalanıyor: $1"
  "$IMZA_KOMUT" "$1"
}

mkdir -p dist
cp "target/$TARGET/release/Soundify.exe" dist/Soundify.exe
# Sembol tablosu dağıtılan kopyadan atılır (~73 → ~49 MB); target'taki tam hâli kalır.
x86_64-w64-mingw32-strip dist/Soundify.exe
# Önce uygulama imzalanır, sonra kurulum: NSIS imzalı exe'yi içine gömer.
imzala dist/Soundify.exe
# makensis Türkçe metinleri (UTF-8 BOM'lu betik) ancak UTF-8 yerel ayarıyla okur.
LC_ALL=en_US.UTF-8 makensis -V2 -DVERSION="$VERSION" -DEXE="../dist/Soundify.exe" -DOUT="../$SETUP" installer/soundify.nsi
imzala "$SETUP"
ls -la dist
