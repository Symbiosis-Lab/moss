#!/usr/bin/env bash
# Puts the manifest whose turn it is into latest.json of the Latest release.
#
# For the 72 hours after 0.15.36 is published it is 0.15.36's, which updates
# apps on 0.15.35. Then it rests on 0.15.37's, which updates apps up to 0.15.32,
# and for two days in every nine is 0.15.36's again, for apps left on 0.15.35. An
# app checks daily and on launch, so one opened in those days catches it. After
# END_DAY the file rests for good. The file follows from the date alone: a
# missed or failed run is made good by the next one. UPDATE_TURNS switches only
# the two days in nine: until it is on, the file rests, and a run on them warns.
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
published() { gh release view "v$1" -R "$repo" --json publishedAt --jq '.publishedAt | fromdate'; }
now=${NOW:-$(date +%s)}
since=$(published 0.15.37)
first=$(published 0.15.36)
day=$(((now - since) / 86400))
want=0.15.37
if ((now - first < 72 * 3600)); then
  want=0.15.36
elif ((day < END_DAY && day % 9 >= 7)); then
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
