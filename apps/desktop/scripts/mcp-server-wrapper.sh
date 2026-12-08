#!/bin/bash
set -e

# mcp-server-wrapper.sh — Launches the TypeScript MCP server for moss.
#
# The TS server is a stdio MCP server (Claude ↔ stdin/stdout) that connects
# to the Rust mcp-bridge plugin via WebSocket.
#
# Routing:
#   - Reads per-worktree state file /tmp/moss-claude-<cwd-hash>.json written
#     by scripts/moss-claude.sh. The state file binds this worktree to its
#     moss instance's MCP port.
#   - If no state file exists (or the PID died), auto-starts moss-claude.sh.
#   - Exports MCP_BRIDGE_PORT so the TS server targets the right moss
#     instead of scanning from 9223 (which might be a human's `pnpm run dev`).

# Forward logging configuration
export MOSS_LOG_LEVEL="${MOSS_LOG_LEVEL:-info}"

# --- Resolve paths ---
# MOSS_DIR is the script's parent's parent (works in main checkout and worktrees).
# REPO_ROOT (parent of the moss main checkout) is derived from git's common-dir
# so it stays correct from inside a worktree, where `../..` would point at
# the `.worktrees/` folder instead.
MOSS_DIR="$(cd "$(dirname "$0")/.." && pwd)"
# `git rev-parse --git-common-dir` returns a relative path (".git") in the main
# checkout and an absolute path in a worktree. cd into MOSS_DIR first, then cd
# into common-dir/.. — this resolves correctly in both cases without relying on
# the working directory of the consumer.
MOSS_MAIN_DIR="$(cd "$MOSS_DIR" && cd "$(git rev-parse --git-common-dir 2>/dev/null || echo .)/.." 2>/dev/null && pwd || echo "$MOSS_DIR")"
REPO_ROOT="$(cd "$MOSS_MAIN_DIR/.." && pwd)"
MOSS_CLAUDE_SCRIPT="$MOSS_DIR/scripts/moss-claude.sh"
SERVER="$REPO_ROOT/mcp-server-tauri/packages/mcp-server/dist/index.js"

CWD_HASH=$(printf '%s' "$MOSS_DIR" | shasum | cut -c1-12)
STATE_FILE="/tmp/moss-claude-$CWD_HASH.json"

read_json_field() {
    local file=$1 field=$2
    F="$file" K="$field" node -e '
        try {
            const s = JSON.parse(require("fs").readFileSync(process.env.F, "utf8"));
            const v = s[process.env.K];
            if (v === undefined || v === null) process.exit(1);
            console.log(v);
        } catch (e) { process.exit(1); }
    ' 2>/dev/null
}

state_alive() {
    [ -f "$STATE_FILE" ] || return 1
    local pid
    pid=$(read_json_field "$STATE_FILE" pid) || return 1
    kill -0 "$pid" 2>/dev/null
}

# --- Ensure a moss instance for this worktree exists ---
if ! state_alive; then
    [ -f "$MOSS_CLAUDE_SCRIPT" ] || {
        echo "Error: moss-claude.sh not found at $MOSS_CLAUDE_SCRIPT" >&2
        exit 1
    }

    FOLDER="${MOSS_TEST_FOLDER:-$MOSS_DIR/tests/fixtures/basic-site}"
    echo "Starting moss for Claude session (folder: $FOLDER)" >&2

    if ! "$MOSS_CLAUDE_SCRIPT" "$FOLDER" >/dev/null; then
        echo "Error: moss-claude.sh failed. Check /tmp/moss-claude-$CWD_HASH.log" >&2
        exit 1
    fi
fi

MCP_PORT=$(read_json_field "$STATE_FILE" mcp_port) || {
    echo "Error: state file $STATE_FILE missing mcp_port" >&2
    exit 1
}
echo "Connecting MCP server to port $MCP_PORT (worktree: $MOSS_DIR)" >&2

# --- Launch MCP server ---
if [ ! -f "$SERVER" ]; then
    echo "Error: MCP server not built at $SERVER" >&2
    echo "  Build it: cd $REPO_ROOT/mcp-server-tauri/packages/mcp-server && npx tsc && cp -r src/driver/scripts/*.js dist/driver/scripts/" >&2
    exit 1
fi

# MCP_BRIDGE_PORT pins the TS server to the moss we resolved above.
# MCP_BRIDGE_CWD is belt-and-suspenders for the CWD-routing fallback inside
# session-manager.ts if multiple sessions ever land in activeSessions.
exec env MCP_BRIDGE_PORT="$MCP_PORT" MCP_BRIDGE_CWD="$MOSS_DIR" node "$SERVER" "$@"
