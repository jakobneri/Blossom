#!/usr/bin/env bash
# Builds Blossom.app from the Swift package. Needs only the Xcode Command Line Tools.
#
#   ./macos/scripts/build-app.sh            # release build → macos/build/Blossom.app
#   ./macos/scripts/build-app.sh --debug    # debug build (defaults to http://127.0.0.1:8081)
#   ./macos/scripts/build-app.sh --open     # build, then launch
#
# Signing: ad-hoc by default. Set BLOSSOM_SIGN_IDENTITY to a "Developer ID Application"
# identity to sign for distribution.
set -euo pipefail

MAC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CONFIG=release
OPEN=0
for arg in "$@"; do
  case "$arg" in
    --debug) CONFIG=debug ;;
    --open) OPEN=1 ;;
    -h|--help) sed -n '2,10p' "$0"; exit 0 ;;
    *) echo "Unknown option: $arg" >&2; exit 1 ;;
  esac
done

VERSION="${BLOSSOM_VERSION:-0.1.0}"
BUILD_NUMBER="${BLOSSOM_BUILD:-$(git -C "$MAC_DIR" rev-list --count HEAD 2>/dev/null || echo 1)}"
OUT_DIR="$MAC_DIR/build"
APP="$OUT_DIR/Blossom.app"

# With only the Command Line Tools, the macOS 27 SDK fails on SwiftUI's macro-based @State
# (the SwiftUIMacros plugin ships with Xcode). Fall back to the macOS 26 SDK there.
if [[ -z "${SDKROOT:-}" && "$(xcode-select -p 2>/dev/null)" == *CommandLineTools* ]]; then
  CLT_SDK26="/Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk"
  if [[ -d "$CLT_SDK26" ]]; then
    export SDKROOT="$CLT_SDK26"
  fi
fi

echo "Building Blossom ($CONFIG)..."
swift build --package-path "$MAC_DIR" -c "$CONFIG" --arch arm64 --arch x86_64 2>/dev/null \
  || swift build --package-path "$MAC_DIR" -c "$CONFIG"
BIN_DIR="$(swift build --package-path "$MAC_DIR" -c "$CONFIG" --show-bin-path)"
if [[ -x "$MAC_DIR/.build/apple/Products/$( [[ $CONFIG == release ]] && echo Release || echo Debug )/Blossom" ]]; then
  BIN_DIR="$MAC_DIR/.build/apple/Products/$( [[ $CONFIG == release ]] && echo Release || echo Debug )"
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN_DIR/Blossom" "$APP/Contents/MacOS/Blossom"
sed -e "s/__VERSION__/$VERSION/" -e "s/__BUILD__/$BUILD_NUMBER/" \
  "$MAC_DIR/Support/Info.plist" > "$APP/Contents/Info.plist"
cp -R "$MAC_DIR/Resources/." "$APP/Contents/Resources/"

# App icon: rounded macOS shape from the square artwork, then an .icns via iconutil.
ICON_WORK="$(mktemp -d)"
trap 'rm -rf "$ICON_WORK"' EXIT
swift "$MAC_DIR/scripts/make-icon.swift" "$MAC_DIR/Support/AppIcon-source.png" "$ICON_WORK/icon.png"
ICONSET="$ICON_WORK/AppIcon.iconset"
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
  sips -z $size $size "$ICON_WORK/icon.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double "$ICON_WORK/icon.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

codesign --force --sign "${BLOSSOM_SIGN_IDENTITY:--}" --options runtime --timestamp=none "$APP" >/dev/null
echo "Built $APP (version $VERSION, build $BUILD_NUMBER)"

if [[ "$OPEN" -eq 1 ]]; then
  open "$APP"
fi
