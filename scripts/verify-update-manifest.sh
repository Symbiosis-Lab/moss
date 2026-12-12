#!/usr/bin/env bash
# Check a release's updater manifest the way installed apps will.
#
#   verify-update-manifest.sh <latest.json> <files-dir> <pubkey-b64> <last-version>
#
# <pubkey-b64> is a `plugins.updater.pubkey` value from tauri.conf.json: the key
# installed apps trust, which is not necessarily the one the release was built with.
#
# Fails when a platform's signature does not verify against the key (minisign
# checks the key id, the signature and the signed trusted comment), when that
# comment does not name the manifest's version (apps that require a signed
# version refuse it), when a URL names a file not in <files-dir>, or when the
# version is not higher than <last-version>.
set -euo pipefail

if [[ $# -ne 4 ]]; then
  echo "usage: $0 <latest.json> <files-dir> <pubkey-b64> <last-version>" >&2
  exit 2
fi
manifest=$1 files=$2 pubkey_b64=$3 last=$4
command -v minisign >/dev/null || { echo "minisign is not installed" >&2; exit 2; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failures=0
fail() { echo "FAIL: $*" >&2; failures=$((failures + 1)); }

# The pubkey value is base64 of a minisign public key file; its second line is the key.
pubkey=$(printf '%s' "$pubkey_b64" | base64 -d | sed -n 2p)

# Is $1 a higher semver than $2? Pre-releases sort below their release.
version_gt() {
  python3 -I - "$1" "$2" <<'PY'
import re, sys
def key(v):
    m = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+.*)?", v)
    if not m:
        sys.exit(f"not a version: {v}")
    pre = m.group(4)
    ids = [(0, int(p), "") if p.isdigit() else (1, 0, p) for p in pre.split(".")] if pre else []
    return tuple(map(int, m.group(1, 2, 3))), pre is None, ids
sys.exit(0 if key(sys.argv[1]) > key(sys.argv[2]) else 1)
PY
}

version=$(jq -er '.version' "$manifest")
version_gt "$version" "$last" || fail "version $version is not higher than the last published release $last"

platforms=$(jq -r '.platforms | keys[]' "$manifest")
[[ -n $platforms ]] || fail "no platforms in $manifest"

for p in $platforms; do
  url=$(jq -er --arg p "$p" '.platforms[$p].url' "$manifest")
  name=${url##*/}
  if [[ ! -f $files/$name ]]; then
    fail "$p: $name (from $url) is not among the staged files"
    continue
  fi
  sig=$work/$p.minisig
  jq -er --arg p "$p" '.platforms[$p].signature' "$manifest" | base64 -d >"$sig"
  if ! out=$(minisign -V -m "$files/$name" -x "$sig" -P "$pubkey" 2>&1); then
    fail "$p: $name: $out"
    continue
  fi
  # The trusted comment is tab-separated fields; one must be version:<version>.
  if ! grep -qxF "version:$version" < <(sed -n 3p "$sig" | tr '\t' '\n'); then
    fail "$p: $name's trusted comment does not name version $version"
    continue
  fi
  echo "ok: $p $name"
done

if ((failures)); then
  echo "$failures check(s) failed for $manifest" >&2
  exit 1
fi
echo "verified $manifest: version $version > $last, every platform signed with the trusted key"
