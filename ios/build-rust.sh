#!/bin/sh
# Xcode "Run Script" adımı: Soundify'ı iOS için derler ve uygulama paketine koyar.
# CARGO_TARGET_DIR verilirse o derleme klasörü kullanılır (masaüstü derlemesiyle kilitlenmesin).
set -e
# /opt/homebrew/bin: sesten söz (whisper.cpp) cmake ister.
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
cd "$SRCROOT/.."
case "$SDK_NAME" in
  iphonesimulator*) T=aarch64-apple-ios-sim ;;
  *) T=aarch64-apple-ios ;;
esac
DIR="${CARGO_TARGET_DIR:-$PWD/target}"
env -i HOME="$HOME" PATH="$PATH" IPHONEOS_DEPLOYMENT_TARGET=17.0 CARGO_TARGET_DIR="$DIR" cargo build --release --target "$T" --bin Soundify --features sesten-soz
cp "$DIR/$T/release/Soundify" "$TARGET_BUILD_DIR/$EXECUTABLE_PATH"
