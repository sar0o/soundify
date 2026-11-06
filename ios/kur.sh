#!/bin/zsh
# Soundify'ı bağlı iPhone'a kurar ve açar: Xcode projesini üretir, Rust'ı derler, imzalar, yükler.
# Gerekenler: Xcode, xcodegen (brew install xcodegen), rustup target add aarch64-apple-ios,
# iPhone'da Geliştirici Kipi açık ve bu Mac'le eşli. İmza kişisel ekiple (UY5X2DZ6Z5): ücretsiz
# hesapta profil 7 günde bir dolar, betiği yeniden çalıştırmak yeniler.
#   DEVICE=<kimlik>  belirli bir cihaz (varsayılan: bağlı ilk iPhone)
#   CARGO_TARGET_DIR  ayrı derleme klasörü (masaüstü derlemesiyle aynı anda çalışırken)
set -euo pipefail
cd "$(dirname "$0")"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
xcodegen generate --quiet
# Rust ikilisini Xcode değil betik koyar: Xcode değişikliği görmeyip imzayı atlamasın diye paket
# her seferinde baştan oluşturulur (yalnız kopyalama ve imza; Rust derlemesi artımlı kalır).
rm -rf build/Build/Products/Release-iphoneos/Soundify.app
xcodebuild -project Soundify.xcodeproj -scheme Soundify -configuration Release \
  -destination generic/platform=iOS -derivedDataPath build -allowProvisioningUpdates \
  MARKETING_VERSION="$VERSION" CURRENT_PROJECT_VERSION="${VERSION//./}" -quiet build
APP=build/Build/Products/Release-iphoneos/Soundify.app
DEV=${DEVICE:-$(xcrun devicectl list devices | grep ' available (paired)' | grep iPhone | grep -oE '[0-9A-F]{8}(-[0-9A-F]{4}){3}-[0-9A-F]{12}' | head -1)}
[[ -n "$DEV" ]] || { echo "bağlı iPhone yok (kabloyla ya da aynı ağda, kilidi açık olmalı)" >&2; exit 1; }
xcrun devicectl device install app --device "$DEV" "$APP"
xcrun devicectl device process launch --device "$DEV" com.sarp.soundify || echo "kuruldu; telefonun kilidi açılınca simgeden aç"
