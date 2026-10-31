#!/bin/zsh
# Sürüm yayınla: `v<sürüm>` etiketinin CI çalıştırmasından macOS ve Windows dosyalarını indirir,
# SHA256SUMS.txt üretir ve herkese açık sar0o/soundify-releases deposunda Release açar.
# Uygulamalar bu Release'i görüp kendini günceller (src/update.rs). Yerel `gh` oturumu kullanılır.
#
# kullanım: scripts/release.sh [notlar.md]
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TAG="v$VERSION"
REPO_SRC=sar0o/soundify
REPO_PUB=sar0o/soundify-releases
NOTES=${1:-}

RUN=$(gh run list --repo "$REPO_SRC" --workflow build.yml --limit 30 --json databaseId,headBranch,conclusion \
  --jq "[.[] | select(.headBranch == \"$TAG\" and .conclusion == \"success\")][0].databaseId")
if [[ -z "$RUN" || "$RUN" == "null" ]]; then
  echo "$TAG için başarılı CI çalıştırması yok (etiketi push ettin mi, bitti mi?)" >&2
  exit 1
fi
OUT=$(mktemp -d)
gh run download "$RUN" --repo "$REPO_SRC" --name soundify-macos --dir "$OUT/mac"
gh run download "$RUN" --repo "$REPO_SRC" --name soundify-windows --dir "$OUT/win"
mkdir -p "$OUT/pub"
cp "$OUT/mac/Soundify-macos.zip" "$OUT/pub/"
cp "$OUT"/win/Soundify-Kurulum-*.exe "$OUT/pub/"
(cd "$OUT/pub" && shasum -a 256 * > SHA256SUMS.txt && cat SHA256SUMS.txt)

if ! gh repo view "$REPO_PUB" >/dev/null 2>&1; then
  gh repo create "$REPO_PUB" --public --description "Soundify sürümleri (kurulum dosyaları; uygulama buradan güncellenir)"
fi
if [[ -n "$NOTES" ]]; then
  gh release create "$TAG" "$OUT"/pub/* --repo "$REPO_PUB" --title "Soundify $VERSION" --notes-file "$NOTES"
else
  gh release create "$TAG" "$OUT"/pub/* --repo "$REPO_PUB" --title "Soundify $VERSION" --notes "Soundify $VERSION"
fi
echo "yayınlandı: https://github.com/$REPO_PUB/releases/tag/$TAG"
