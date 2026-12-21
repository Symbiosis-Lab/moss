#!/usr/bin/env bash
# Preserve the Finder layout from the universal image. Each source directory
# already contains the exact app signed and stapled for the updater.
set -euo pipefail
images=("$DMG_DIR"/*.dmg)
[[ ${#images[@]} == 1 && -f ${images[0]} ]]
work=$(mktemp -d "$RUNNER_TEMP/installers.XXXXXX")
mkdir "$work/layout"
hdiutil attach "${images[0]}" -readonly -mountpoint "$work/layout" -nobrowse -noautoopen
trap 'hdiutil detach "$work/layout" -force >/dev/null 2>&1 || true' EXIT
for arch in arm64 x86_64; do
  root="$RUNNER_TEMP/thin-$arch"
  app="$root/moss.app"
  [[ $(lipo -archs "$app/Contents/MacOS/moss") == "$arch" ]]
  if [[ $CODE_SIGNING_ENABLED == true ]]; then
    codesign --verify --deep --strict "$app"
    xcrun stapler validate "$app"
  fi
  mkdir "$work/$arch"
  for item in .DS_Store .background .VolumeIcon.icns; do
    if [[ -e $work/layout/$item ]]; then
      ditto "$work/layout/$item" "$work/$arch/$item"
    fi
  done
  ln -s /Applications "$work/$arch/Applications"
  ditto "$app" "$work/$arch/moss.app"
  image="moss-$arch.dmg"
  hdiutil create -volname moss -fs HFS+ -format UDZO -imagekey zlib-level=9 -srcfolder "$work/$arch" "$image"
  if [[ $CODE_SIGNING_ENABLED == true ]]; then
    xcrun notarytool submit "$image" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" \
      --team-id "$APPLE_TEAM_ID" --wait --timeout 30m
    xcrun stapler staple "$image"
    xcrun stapler validate "$image"
  fi
done
