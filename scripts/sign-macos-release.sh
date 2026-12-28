#!/usr/bin/env bash
# Tauri patches the executable in place. Keep the optimized build outside
# each bundle attempt so a timestamp failure never sends us back to Cargo.
set -euo pipefail

target=universal-apple-darwin
output=target/$target/release-optimized
case "$1" in
  bundle)
    tauri build --no-bundle --no-sign --target "$target" -- --profile release-optimized
    source=$output/moss
    destination=$output/bundle
    ;;
  sign|dmg)
    source=$2
    destination=$2
    ;;
  *) exit 2 ;;
esac

check_timestamp() {
  local info
  info=$(codesign --display --verbose=4 "$@" "$signed" 2>&1) || return 1
  grep -q '^Timestamp=.' <<<"$info" || { echo "::error::No secure timestamp on $signed $*"; exit 1; }
}

for delay in 0 30 120; do
  if (( delay )); then
    echo "::warning::Missing secure timestamp for $source. Retrying in ${delay}s."
    sleep "$delay"
  fi
  stage=$(mktemp -d "$RUNNER_TEMP/moss-sign.XXXXXX")
  if [[ $1 == bundle ]]; then
    # Standalone bundle reads the release profile, even for a custom build.
    dir=$stage/$target/release
    mkdir -p "$dir"
    cp "$source" "$dir/moss"
    export CARGO_TARGET_DIR=$stage
    command=(tauri bundle --target "$target")
    if [[ -n ${MOSS_MAC_PACK_DIR:-} ]]; then
      resources=$(jq -nc --arg dir "$MOSS_MAC_PACK_DIR" '{bundle:{resources:{($dir):"packs/"}}}')
      command+=(--config "$resources")
    fi
    if [[ $CODE_SIGNING_ENABLED == false ]]; then command+=(--no-sign); fi
    product=$dir/bundle
    signed=$product/macos/moss.app
  else
    product=$stage/$(basename "$source")
    ditto "$source" "$product"
    command=(codesign --force --sign "$APPLE_SIGNING_IDENTITY" --timestamp)
    if [[ $1 == dmg ]]; then
      command+=(--identifier host.moss.publisher.dmg)
    else
      command+=(--options runtime --entitlements "$APP/entitlements.plist")
    fi
    command+=("$product")
    signed=$product
  fi

  if "${command[@]}" >"$stage/log" 2>&1; then
    cat "$stage/log"
    if [[ $CODE_SIGNING_ENABLED == true ]]; then
      codesign --verify --deep --strict "$signed"
      if [[ $1 == dmg ]]; then
        check_timestamp
      else
        binary=$signed
        if [[ -d $signed ]]; then binary=$signed/Contents/MacOS/moss; fi
        arches=$(lipo -archs "$binary")
        [[ -n $arches ]] || exit 1
        for arch in $arches; do check_timestamp --arch "$arch"; done
      fi
    fi
    if [[ -e $destination ]]; then mv "$destination" "$stage/previous"; fi
    mv "$product" "$destination"
    exit 0
  else
    status=$?
    cat "$stage/log" >&2
    if [[ $CODE_SIGNING_ENABLED != true ]] ||
       ! grep -Fq 'A timestamp was expected but was not found.' "$stage/log"; then
      exit "$status"
    fi
  fi
done
exit "$status"
