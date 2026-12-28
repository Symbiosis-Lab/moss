#!/usr/bin/env bash
# Signs, notarizes and packages a macOS test build.
#
#   scripts/sign-test-build.sh <app> <dmg to write>
#
# APPLE_SIGNING_IDENTITY names a Developer ID certificate in the keychain;
# APPLE_ID, APPLE_PASSWORD and APPLE_TEAM_ID sign in to Apple's notary service.
# It fails unless Gatekeeper accepts the app, as it would on a Mac that
# downloaded the disk image.
set -euo pipefail

APP=$1 DMG=$2
ENTITLEMENTS="$(dirname "$0")/../crates/moss-desktop/entitlements.plist"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

notarize() {
  xcrun notarytool submit "$1" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" \
    --team-id "$APPLE_TEAM_ID" --wait --timeout 30m
}

codesign --force --sign "$APPLE_SIGNING_IDENTITY" --options runtime \
  --entitlements "$ENTITLEMENTS" --timestamp "$APP"
codesign --verify --deep --strict "$APP"

ditto -c -k --keepParent "$APP" "$WORK/app.zip"
notarize "$WORK/app.zip"
# Stapled before it is packaged, so the app copied out of the disk image
# carries its ticket and opens without a network lookup.
xcrun stapler staple "$APP"
spctl --assess --type execute --verbose=2 "$APP"

mkdir "$WORK/image"
ditto "$APP" "$WORK/image/$(basename "$APP")"
ln -s /Applications "$WORK/image/Applications"
# hdiutil's own size estimate can come out too small.
SIZE_MB=$(($(du -sm "$WORK/image" | cut -f1) * 2 + 50))
hdiutil create -quiet -size "${SIZE_MB}m" -volname "$(basename "$APP" .app)" \
  -srcfolder "$WORK/image" -format UDZO "$DMG"
codesign --sign "$APPLE_SIGNING_IDENTITY" --timestamp "$DMG"
notarize "$DMG"
xcrun stapler staple "$DMG"
