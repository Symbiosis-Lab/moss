#!/bin/bash
# moss-qa.sh — Self-contained QA launcher (no Vite, no HMR).
#
# QA of published-site rendering with a debug binary that behaves like a
# release build: builds the frontend into dist/, compiles moss with the
# custom-protocol feature (Tauri's `dev = !custom_protocol`), and launches
# the preview. The app shell is served over tauri:// from the bundled dist —
# a plain `cargo build` binary instead loads devUrl (http://localhost:1420)
# and shows a BLANK window when Vite isn't running.
#
# Relink cost: alternating qa/dev builds flips the cargo feature set, so each
# switch is a full relink of the moss binary (~35s warm). Accepted.
#
# Usage: scripts/moss-qa.sh <folder>     (or: npm run qa -- <folder>)

set -euo pipefail

FOLDER="${1:?Usage: moss-qa.sh <folder>}"
[ -d "$FOLDER" ] || { echo "Error: folder does not exist: $FOLDER" >&2; exit 1; }

# Resolve the moss checkout root worktree-safely (same walk as moss-test.sh —
# a worktree's .git is a FILE, so test both forms).
find_git_root() {
    local dir="$1"
    while [ "$dir" != "/" ]; do
        if [ -f "$dir/.git" ] || [ -d "$dir/.git" ]; then echo "$dir"; return 0; fi
        dir="$(dirname "$dir")"
    done
    return 1
}
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
MOSS_DIR="$(find_git_root "$SCRIPT_DIR")" || { echo "Error: no git root above $SCRIPT_DIR" >&2; exit 1; }

CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"

cd "$MOSS_DIR"
pnpm run frontend:build
# CARGO_INCREMENTAL=0: same rationale as moss-test.sh — this launcher build
# doesn't benefit from the incremental cache and it bloats target/.
(cd "$MOSS_DIR/crates/moss-desktop" && CARGO_INCREMENTAL=0 "$CARGO" build --features custom-protocol)
exec "$MOSS_DIR/target/debug/moss" preview "$FOLDER"
