#!/usr/bin/env bash
# Publishes each package directory given, in order, unless npm already has that
# version, and stops at the first failure. So a run that failed part-way can be
# run again. The directories are arguments, not stdin: npm asks a person for
# their one-time code there. It asks npm for this version; platform-packages.js
# asks only whether the name exists, to leave out a package not yet created.

set -euo pipefail

for dir in "$@"; do
  spec=$(node -p "const p = require('$dir/package.json'); p.name + '@' + p.version")
  if npm view "$spec" version > /dev/null 2>&1; then
    echo "$spec is already on npm"
  else
    (cd "$dir" && npm publish --access public)
  fi
done
