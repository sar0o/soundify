#!/bin/zsh
# Sürüm yayınla: `v<sürüm>` etiketinin CI çalıştırmasından macOS, Windows ve Linux dosyalarını indirir,
# SHA256SUMS.txt üretir ve herkese açık sar0o/soundify-releases deposunda Release açar.
# Uygulamalar bu Release'i görüp kendini günceller (src/update.rs). Yerel `gh` oturumu kullanılır.
#
# kullanım: scripts/release.sh [notlar.md]
#          YEREL=1 scripts/release.sh [notlar.md]  → dosyaları CI yerine bu Mac'te üretir
#          (ağ GitHub'ın artefakt deposuna ulaşamayınca; Windows kurulumu çapraz derlenir).
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TAG="v$VERSION"
REPO_SRC=sar0o/soundify
REPO_PUB=sar0o/soundify-releases
NOTES=${1:-}
# Not dosyası verilmediyse uygulamanın "Yenilikler" penceresindeki notlar (assets/yenilikler/tr.md,
# bu sürümün bölümü) GitHub sürüm notu olur: kullanıcı ikisinde de aynı şeyi görür.
if [[ -z "$NOTES" ]]; then
  NOTES=$(mktemp)
  awk -v v="$VERSION" '/^## /{on=($2==v); next} on && /^- /{sub(/^- \[[a-z]+\] /,"- "); sub(/^- /,"- **"); sub(/: /,"**: "); print}' assets/yenilikler/tr.md > "$NOTES"
  if [[ ! -s "$NOTES" ]]; then
    echo "assets/yenilikler/tr.md içinde $VERSION için not yok" >&2
    exit 1
  fi
fi

OUT=$(mktemp -d)
mkdir -p "$OUT/pub"
if [[ -n "${YEREL:-}" ]]; then
  if [[ "$(git rev-parse HEAD)" != "$(git rev-parse "$TAG^{commit}")" || -n "$(git status --porcelain)" ]]; then
    echo "yerel derleme için çalışma ağacı temiz ve $TAG etiketinde olmalı" >&2
    exit 1
  fi
  # İki sürüm: sade (varsayılan) ve sesten sözlü (indirirken seçilir; bkz. src/update.rs).
  SESTEN=1 ./scripts/bundle-macos.sh >/dev/null
  ditto -c -k --keepParent target/release/Soundify.app "$OUT/pub/Soundify-SestenSoz-Mac.zip"
  ./scripts/bundle-macos.sh >/dev/null
  ditto -c -k --keepParent target/release/Soundify.app "$OUT/pub/Soundify-macos.zip"
  # Sesten söz eklentisi (ayrı yardımcı program; sesten sözlü sürüm ilk kullanımda indirir).
  cargo build --release --features sesten-soz --bin soundify-sesten
  cp target/release/soundify-sesten "$OUT/pub/soundify-sesten-macos"
  # Windows eklentisi çapraz derlenemiyor (whisper.cpp + MSVC): önceki yayından alınır.
  gh release download --repo "$REPO_PUB" -p soundify-sesten-windows.exe -D "$OUT/pub" \
    || echo "uyarı: soundify-sesten-windows.exe önceki yayında yok" >&2
  SESTEN=1 ./scripts/package-windows.sh >/dev/null
  cp "dist/Soundify-SestenSoz-Windows-$VERSION.exe" "$OUT/pub/"
  ./scripts/package-windows.sh >/dev/null
  cp "dist/Soundify-Kurulum-$VERSION.exe" "$OUT/pub/"
else
  RUN=$(gh run list --repo "$REPO_SRC" --workflow build.yml --limit 30 --json databaseId,headBranch,conclusion \
    --jq "[.[] | select(.headBranch == \"$TAG\" and .conclusion == \"success\")][0].databaseId")
  if [[ -z "$RUN" || "$RUN" == "null" ]]; then
    echo "$TAG için başarılı CI çalıştırması yok (etiketi push ettin mi, bitti mi?)" >&2
    exit 1
  fi
  gh run download "$RUN" --repo "$REPO_SRC" --name soundify-macos --dir "$OUT/mac"
  gh run download "$RUN" --repo "$REPO_SRC" --name soundify-windows --dir "$OUT/win"
  cp "$OUT/mac/Soundify-macos.zip" "$OUT/pub/"
  gh run download "$RUN" --repo "$REPO_SRC" --name soundify-sesten-macos --dir "$OUT/eklenti" \
    && cp "$OUT/eklenti/soundify-sesten-macos" "$OUT/pub/" || echo "uyarı: sesten söz eklentisi bu çalıştırmada yok" >&2
  cp "$OUT"/win/Soundify-Kurulum-*.exe "$OUT/pub/"
  gh run download "$RUN" --repo "$REPO_SRC" --name soundify-linux --dir "$OUT/linux"
  cp "$OUT/linux/Soundify-linux-x86_64.AppImage" "$OUT/linux/soundify-linux-amd64.deb" "$OUT/pub/"
  # Sesten sözlü sürümler (yalnız etiket çalıştırmasında üretilir) ve Windows eklentisi.
  for a in soundify-sestensoz-macos soundify-sestensoz-windows soundify-sesten-windows; do
    gh run download "$RUN" --repo "$REPO_SRC" --name "$a" --dir "$OUT/$a" \
      && cp "$OUT/$a"/* "$OUT/pub/" || echo "uyarı: $a bu çalıştırmada yok" >&2
  done
fi
(cd "$OUT/pub" && shasum -a 256 * > SHA256SUMS.txt && cat SHA256SUMS.txt)
# Özet listesini imzala (Ed25519): uygulama imzası tutmayan güncellemeyi kurmaz.
# (Hata ayıklama derlemesi yeter; yayın derlemesi bütün bağımlılıkları yeniden derliyordu.)
# IMZALA ile hazır bir imzalayıcı gösterilebilir — diskte yer darken `target/debug` silinip
# imzalayıcı sıcak `target/release` ağacından kullanılır:
#   cargo build --release --bin imzala
#   IMZALA=target/release/imzala YEREL=1 scripts/release.sh
if [[ -n "${IMZALA:-}" ]]; then
  "$IMZALA" "$OUT/pub/SHA256SUMS.txt"
else
  cargo run -q --bin imzala -- "$OUT/pub/SHA256SUMS.txt"
fi

if ! gh repo view "$REPO_PUB" >/dev/null 2>&1; then
  gh repo create "$REPO_PUB" --public --description "Soundify sürümleri (kurulum dosyaları; uygulama buradan güncellenir)"
fi
if [[ -n "$NOTES" ]]; then
  gh release create "$TAG" "$OUT"/pub/* --repo "$REPO_PUB" --title "Soundify $VERSION" --notes-file "$NOTES"
else
  gh release create "$TAG" "$OUT"/pub/* --repo "$REPO_PUB" --title "Soundify $VERSION" --notes "Soundify $VERSION"
fi

# Homebrew cask'ini yeni sürüme çek (brew install --cask sar0o/soundify/soundify).
# Tap ayrı bir depo; yoksa adım atlanır, yayın yine de tamamdır.
REPO_TAP=sar0o/homebrew-soundify
CASK=Casks/soundify.rb
MAC_SHA=$(awk '/Soundify-macos.zip$/ {print $1}' "$OUT/pub/SHA256SUMS.txt")
if [[ -n "$MAC_SHA" ]] && gh repo view "$REPO_TAP" >/dev/null 2>&1; then
  TAP=$(mktemp -d)
  git clone -q "https://github.com/$REPO_TAP.git" "$TAP"
  sed -i '' -e "s/^  version \".*\"$/  version \"$VERSION\"/" -e "s/^  sha256 \".*\"$/  sha256 \"$MAC_SHA\"/" "$TAP/$CASK"
  if git -C "$TAP" diff --quiet; then
    echo "cask zaten $VERSION"
  else
    git -C "$TAP" commit -qam "soundify $VERSION" && git -C "$TAP" push -q origin HEAD
    echo "cask güncellendi: $REPO_TAP"
  fi
  rm -rf "$TAP"
else
  echo "uyarı: Homebrew cask'i güncellenmedi ($REPO_TAP)" >&2
fi

echo "yayınlandı: https://github.com/$REPO_PUB/releases/tag/$TAG"
