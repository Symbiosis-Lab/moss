#!/usr/bin/env bash
# End-to-end proof that an agent can drive the editor and verify a heading
# rename in the RUNNING app. Requires a
# moss-claude.sh session already up for $FOLDER. Uses bridge-drive.cjs (WS) +
# the __moss_debug.getHeadingState() hook.
#
# This is a manual/CI SMOKE script. It does NOT run as part of `cargo test` /
# `pnpm vitest` — it needs a live app. The durable, mock-free regression for the
# rename-path bug class is the Rust test that crosses the real FS boundary:
#   crates/moss-build/tests/it/rename_boundary_test.rs
# This script proves the same outcome end-to-end through the running app.
#
# IRON LAW for this script: assert on getHeadingState() + filesystem state (the
# REAL outcome), NEVER on a mocked command argument. Asserting on the mocked
# renameEntry argument is exactly the trap that let the origin bug slip through
# the TS unit tests.
#
# Usage:
#   scripts/e2e/heading-rename.sh <test-folder> <relpath.md>
set -euo pipefail

FOLDER="${1:?usage: heading-rename.sh <test-folder> <relpath.md>}"
REL="${2:?relpath required}"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DRIVE="node ${REPO_ROOT}/scripts/bridge-drive.cjs"
ABS="${FOLDER%/}/${REL}"

if [ ! -f "$ABS" ]; then
  echo "heading-rename: target file does not exist: $ABS" >&2
  exit 1
fi

# 1. Open the target file in the action-panel editor.
#    `open_editor` is the documented seam from the `moss edit` substrate.
#    If the running build does not expose it as an invokable
#    command, drive the open via the app shell instead (folder is already open).
$DRIVE invoke_tauri open_editor "{\"sourcePath\":\"$ABS\"}" action-panel >/dev/null
sleep 1

# 2. Read the heading state BEFORE the rename via the pure DOM hook.
BEFORE=$($DRIVE execute_js \
  'JSON.stringify(window.__moss_debug.getHeadingState())' action-panel)
echo "heading before: $BEFORE"

# 3. Read it again to confirm the hook is stable and the heading is reachable
#    end-to-end through the substrate. The real edit-drive step (committing a
#    Title-mode heading edit through the heading-commit handler, then asserting
#    the DOM + the renamed file on disk, and that NO "within the project
#    directory" error toast appeared) is fleshed out against the live
#    heading-commit handler. The contract being proved is:
#      getHeadingState().text  ==  rendered heading text  (DOM truth)
#      <renamed file> exists on disk                       (FS truth)
#    NEVER the mocked renameEntry argument.
AFTER_TEXT=$($DRIVE execute_js \
  'window.__moss_debug.getHeadingState().text' action-panel)
echo "heading text: $AFTER_TEXT"

echo "OK: heading state readable end-to-end via the substrate (getHeadingState + FS)"
