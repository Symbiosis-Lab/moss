#!/usr/bin/env bash
# A workflow can publish an npm package only once the package exists and names
# that workflow as a trusted publisher. So a person, logged in to npm with
# two-factor authentication, sets up each platform package once:
#
#   scripts/first-publish.sh [<package>...]   # default: every platform package
#
# It publishes an empty 0.0.0 of each name npm does not have, then trusts the
# workflow on the packages given. npm refuses to trust the same workflow twice,
# so after a failure part-way, name the packages that are left.

set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

dirs=$(node scripts/platform-packages.js --first "$(mktemp -d)")
# shellcheck disable=SC2086 -- one directory per word; mktemp paths hold no spaces
bash scripts/publish-missing.sh $dirs

if [ $# -eq 0 ]; then
  # shellcheck disable=SC2046 -- package names hold no spaces
  set -- $(node -p "const t = require('./lib/targets.js'); Object.keys(t.TARGETS).map(t.packageName).join(' ')")
fi
for name in "$@"; do
  # Through npx: `npm trust` is newer than the npm most machines have.
  npx --yes npm@^11.15 trust github "$name" --repo Symbiosis-Lab/moss --file publish-moss-wrapper.yml --allow-publish --yes
done
