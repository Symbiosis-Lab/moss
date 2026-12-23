#!/usr/bin/env bash
# Migrate a moss site's .moss/theme/style.css from v0 to v1 vocabulary.
# Usage: scripts/migrate-theme-v0-to-v1.sh <path-to-style.css>
# Edits in place; commit the result manually.
#
# Run it against a custom theme file to rewrite the v0 class
# names (e.g. .callout-note) to v1 attribute selectors (e.g.
# .callout[data-type="note"]).
#
# This is a best-effort regex rewrite. Multi-line selectors, comments, and
# compound selectors may need hand cleanup. A real CSS parser is out of
# scope for v1 — most theme files are small and single-line per selector.

set -euo pipefail

if [ $# -ne 1 ]; then
  echo "Usage: $0 <path-to-style.css>" >&2
  exit 1
fi

target="$1"
if [ ! -f "$target" ]; then
  echo "not found: $target" >&2
  exit 1
fi

# Prefer GNU sed (gsed on macOS via brew) for portable -i semantics.
# BSD sed also supports -i but requires an empty arg; we keep .bak either way.
SED="sed"
if command -v gsed >/dev/null 2>&1; then
  SED="gsed"
fi

# Each substitution uses a negative-class boundary (`[^a-zA-Z0-9_-]`) to
# avoid matching inside longer class names (e.g. `.moss-card-grid-foo`).
"$SED" -i.bak '
  s|\.moss-card-grid\([^a-zA-Z0-9_-]\)|.moss-cards[data-layout="grid"]\1|g
  s|\.moss-card-list\([^a-zA-Z0-9_-]\)|.moss-cards[data-layout="list"]\1|g
  s|\.moss-card-minimal\([^a-zA-Z0-9_-]\)|.moss-cards[data-layout="minimal"]\1|g
  s|\.callout-note\([^a-zA-Z0-9_-]\)|.callout[data-type="note"]\1|g
  s|\.callout-warning\([^a-zA-Z0-9_-]\)|.callout[data-type="warning"]\1|g
  s|\.callout-pending\([^a-zA-Z0-9_-]\)|.callout[data-type="pending"]\1|g
  s|\.moss-embed-audio\([^a-zA-Z0-9_-]\)|.moss-embed[data-type="audio"]\1|g
  s|\.moss-embed-video\([^a-zA-Z0-9_-]\)|.moss-embed[data-type="video"]\1|g
  s|\.moss-embed-pdf\([^a-zA-Z0-9_-]\)|.moss-embed[data-type="pdf"]\1|g
  s|\.moss-embed-notebook\([^a-zA-Z0-9_-]\)|.moss-embed[data-type="notebook"]\1|g
  s|\.moss-embed-table\([^a-zA-Z0-9_-]\)|.moss-embed[data-type="table"]\1|g
  s|\.moss-embed-iframe\([^a-zA-Z0-9_-]\)|.moss-embed[data-type="iframe"]\1|g
  s|\.moss-buttons\.inverted|.moss-buttons[data-style="inverted"]|g
  s|\.moss-btn-primary|.moss-btn[data-role="primary"]|g
  s|\.moss-btn-secondary|.moss-btn[data-role="secondary"]|g
  s|\.moss-grid-card\.link-card|.moss-grid-card[data-kind="link"]|g
  s|\.moss-grid-card\.friend-card|.moss-grid-card[data-kind="friend"]|g
  s|\.moss-grid-card\.no-cards|.moss-grid-card[data-kind="card"]|g
  s|\.moss-image--portrait|.moss-image[data-aspect="portrait"]|g
  s|\.moss-image--square|.moss-image[data-aspect="square"]|g
  s|\.moss-image--auto|.moss-image[data-aspect="auto"]|g
' "$target"

echo "Migrated: $target (backup at $target.bak)"
echo "Review the diff: diff $target.bak $target"
echo "Note: best-effort regex rewrite. Multi-line selectors, comments, and"
echo "compound selectors may need hand cleanup. CSS parser is out of scope for v1."
