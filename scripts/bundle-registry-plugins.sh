#!/usr/bin/env bash
# Bundles registry plugins at exact commits, released or not, into this
# checkout, so a test build carries plugin work that has no release yet.
#
#   scripts/bundle-registry-plugins.sh <moss-registry clone> <id>@<commit> ...
#
# It fills bundled-plugins/<id> and pins that same version in
# build-config.toml, so the app's build.rs finds the pinned version in place
# and downloads nothing. The edit to build-config.toml is not for committing.
set -euo pipefail

REGISTRY=$(cd "$1" && pwd)
shift
cd "$(dirname "$0")/.."

for spec in "$@"; do
  [[ $spec =~ ^([a-z0-9-]+)@([0-9a-f]{40})$ ]] || { echo "not <id>@<full commit>: $spec" >&2; exit 2; }
  id=${BASH_REMATCH[1]} commit=${BASH_REMATCH[2]}
  if grep -qF "[bundled.plugins.$id]" build-config.toml; then
    echo "$id is already pinned in build-config.toml" >&2
    exit 2
  fi

  git -C "$REGISTRY" checkout --quiet --detach "$commit"
  plugin="$REGISTRY/plugins/$id"
  case $(node "$REGISTRY/.github/scripts/plugin-kind.mjs" "$plugin") in
    declared) built="$plugin/assets" ;;
    js)
      (cd "$plugin" && npm ci --ignore-scripts --no-audit --no-fund && npm run build)
      built="$plugin/dist"
      ;;
    *) echo "$id is a native plugin, which this script does not bundle" >&2; exit 2 ;;
  esac

  version=$(jq -er .version "$built/manifest.json")
  rm -rf "bundled-plugins/$id"
  mkdir -p "bundled-plugins/$id"
  cp -R "$built/." "bundled-plugins/$id/"
  cat >> build-config.toml <<TOML

[bundled.plugins.$id]
type = "javascript"
github = "Symbiosis-Lab/moss-registry"
tag = "$id-v$version"
artifact = "$id-{version}.zip"
sha256 = "built from $commit"
TOML
  echo "bundled $id $version from $commit"
done
