#!/usr/bin/env bash
# Puts the manifest whose turn it is into latest.json of the Latest release.
#
# At rest latest.json is 0.15.37's, which updates apps up to 0.15.32. For two
# days in every nine it is 0.15.36's, which updates apps left on 0.15.35. An app
# checks daily and on launch, so one opened in those days catches it. After
# END_DAY the file rests for good. The turn follows from the date alone: a
# missed or failed run is made good by the next one. Until UPDATE_TURNS is on,
# the file rests, and a run in those two days warns.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=${GITHUB_REPOSITORY:-Symbiosis-Lab/moss}
END_DAY=180

latest_tag() { gh release view -R "$repo" --json tagName --jq .tagName; }
latest=$(latest_tag)
if [ "$(printf '%s\n' 0.15.37 "${latest#v}" | sort -V | head -1)" != 0.15.37 ]; then
  echo "$latest is Latest: nothing to swap before 0.15.37"
  exit 0
fi
since=$(gh release view v0.15.37 -R "$repo" --json publishedAt --jq '.publishedAt | fromdate')
day=$(((${NOW:-$(date +%s)} - since) / 86400))
want=0.15.37
if ((day < END_DAY && day % 9 >= 7)); then
  if [ "${UPDATE_TURNS:-}" = on ]; then
    want=0.15.36
  else
    echo "::warning::day $day is a turn of 0.15.36, but the repository variable UPDATE_TURNS is not 'on': apps left on 0.15.35 cannot update"
  fi
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# A swap that broke off can leave the release without the file.
gh release download "$latest" -R "$repo" -p latest.json -D "$work/before" || true
have=$(jq -r .version "$work/before/latest.json" 2>/dev/null || true)
if [ "$have" = "$want" ]; then
  echo "day $day: latest.json of $latest is $want's already"
  exit 0
fi

put() {
  gh release upload "$latest" "$1/latest.json" -R "$repo" --clobber \
    && rm -rf "$work/after" \
    && gh release download "$latest" -R "$repo" -p latest.json -D "$work/after" \
    && cmp "$1/latest.json" "$work/after/latest.json"
}
mkdir "$work/new"
"$here/frozen-update-manifest.sh" "$want" "$work/new/latest.json"
if ! put "$work/new"; then
  echo "::error::latest.json of $latest did not become $want's; putting back what was there"
  if [ -n "$have" ]; then put "$work/before"; else put "$work/new"; fi
  exit 1
fi
[ "$(latest_tag)" = "$latest" ] || { echo "::error::another release became Latest meanwhile; run this again"; exit 1; }
echo "day $day: latest.json of $latest is now $want's"
