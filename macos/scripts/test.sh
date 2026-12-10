#!/usr/bin/env bash
# Runs the macOS unit tests. Works with the Command Line Tools alone.
# Set BLOSSOM_LOCAL_TOKEN (from scripts/dev-local.sh) to include the live localhost suite.
set -euo pipefail

MAC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
EXTRA=()
if [[ "$(xcode-select -p 2>/dev/null)" == *CommandLineTools* ]]; then
  # See build-app.sh: SDK 27 needs Xcode's SwiftUI macro plugin.
  if [[ -z "${SDKROOT:-}" && -d /Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk ]]; then
    export SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk
  fi
  # SwiftPM does not find the swift-testing macro plugin in the CLT on its own.
  PLUGINS=/Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing
  if [[ -d "$PLUGINS" ]]; then
    EXTRA=(-Xswiftc -plugin-path -Xswiftc "$PLUGINS")
  fi
fi

swift test --package-path "$MAC_DIR" "${EXTRA[@]}" "$@"
