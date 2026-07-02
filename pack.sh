#!/usr/bin/env bash
# Build EchoCapture.app from the compiled binary, with the Info.plist +
# entitlements needed for the macOS system-audio tap, then ad-hoc sign it.
set -euo pipefail
cd "$(dirname "$0")"

APP="EchoCapture.app"
BIN="target/release/echo-capture"

[ -f "$BIN" ] || { echo "build first: cargo build --release"; exit 1; }

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp macos/Info.plist "$APP/Contents/Info.plist"
cp "$BIN" "$APP/Contents/MacOS/echo-capture"

# Ad-hoc sign with the audio-input entitlement + hardened runtime (enough for
# LOCAL testing; real distribution needs a Developer ID + notarization).
codesign --force --options runtime \
  --entitlements macos/echo-capture.entitlements \
  --sign - "$APP"

echo "✅ built $APP"
echo "run:  ./$APP/Contents/MacOS/echo-capture ~/Desktop/test2.wav 10"
codesign -d --entitlements - "$APP" 2>/dev/null | grep -A1 audio-input || true
