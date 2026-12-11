#!/usr/bin/env bash
# Build a signed .ipa for TestFlight / App Store (needs a Mac with Xcode and xcodegen).
# Usage: BLOSSOM_TEAM_ID=ABCDE12345 ./ios/scripts/archive.sh [build-number]
set -euo pipefail
cd "$(dirname "$0")/.."
: "${BLOSSOM_TEAM_ID:?set BLOSSOM_TEAM_ID to your Apple Developer Team ID}"
BUILD="${1:-$(date +%Y%m%d%H%M)}"
xcodegen generate
mkdir -p build
cat > build/ExportOptions.plist <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>method</key><string>app-store-connect</string>
<key>teamID</key><string>${BLOSSOM_TEAM_ID}</string>
<key>destination</key><string>upload</string>
</dict></plist>
PLIST
xcodebuild archive -project Blossom.xcodeproj -scheme Blossom -configuration Release \
  -destination 'generic/platform=iOS' -archivePath build/Blossom.xcarchive \
  CURRENT_PROJECT_VERSION="$BUILD" DEVELOPMENT_TEAM="$BLOSSOM_TEAM_ID" -allowProvisioningUpdates
xcodebuild -exportArchive -archivePath build/Blossom.xcarchive \
  -exportOptionsPlist build/ExportOptions.plist -allowProvisioningUpdates
