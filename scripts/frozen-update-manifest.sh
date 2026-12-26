#!/usr/bin/env bash
# Fetches one of the two manifests latest.json can hold and checks it.
#
#   frozen-update-manifest.sh <0.15.36|0.15.37> <out>
#
# Apps up to 0.15.35 ask for latest.json. Those up to 0.15.32 trust one key and
# 0.15.35 another, and a manifest holds one signature per platform: 0.15.37's
# is signed for the first group, 0.15.36's for the second. Both are accepted
# only at that exact version, naming that release's six files, every signature
# verified against the key pinned beside this script. Needs gh and minisign.
set -euo pipefail

version=$1 out=$2
here=$(cd "$(dirname "$0")" && pwd)
repo=${GITHUB_REPOSITORY:-Symbiosis-Lab/moss}
case $version in
  0.15.36) asset=latest-v2.json key=from-0.15.35.pub ;;
  # The release's own latest.json is the file that gets swapped.
  0.15.37) asset=latest-0.15.37.json key=up-to-0.15.32.pub ;;
  *) echo "no frozen manifest for $version" >&2; exit 2 ;;
esac

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# gh finds a draft too, and nobody can download the files a draft's manifest names.
[ "$(gh release view "v$version" -R "$repo" --json isDraft --jq .isDraft)" = false ] \
  || { echo "::error::v$version is not published, so its manifest cannot be used" >&2; exit 1; }
gh release download "v$version" -R "$repo" -p "$asset" -D "$work"
manifest=$work/$asset
files='{"darwin-aarch64": "update-mac-apple-silicon.app.tar.gz", "darwin-universal": "update-mac.app.tar.gz",
  "darwin-x86_64": "update-mac-intel.app.tar.gz", "linux-x86_64-appimage": "moss-linux.AppImage",
  "linux-x86_64-deb": "moss-linux.deb", "windows-x86_64-nsis": "moss-windows-setup.exe"}'
base=https://github.com/$repo/releases/download/v$version/
jq -e --arg v "$version" --arg base "$base" --argjson files "$files" \
  '.version == $v and (.platforms | map_values(.url)) == ($files | map_values($base + .))' "$manifest" >/dev/null \
  || { echo "::error::$asset of v$version is not $version with its six files" >&2; exit 1; }

patterns=()
while read -r name; do patterns+=(-p "$name"); done < <(jq -r '.[]' <<<"$files")
gh release download "v$version" -R "$repo" "${patterns[@]}" -D "$work/files"
"$here/verify-update-manifest.sh" "$manifest" "$work/files" "$(cat "$here/updater-keys/$key")" 0.15.35
cp "$manifest" "$out"
