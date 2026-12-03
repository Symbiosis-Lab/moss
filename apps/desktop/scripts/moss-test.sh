#!/bin/bash
# moss-test.sh — Single-command startup for AI-assisted testing of moss
#
# Starts Vite frontend, builds moss with MCP, launches the preview,
# and waits for all services to be healthy before outputting connection info.
#
# Usage: ./scripts/moss-test.sh [folder-path]
#   folder-path: Path to site folder. Defaults to tests/fixtures/basic-site
#
# Output: JSON with connection details on stdout (logs go to stderr)
# {
#   "socket": "/tmp/moss-mcp-<hash>.sock",
#   "vite_port": 1420,
#   "preview_url": "http://localhost:8080",
#   "vite_pid": 12345,
#   "moss_pid": 12346,
#   "folder": "/path/to/site"
# }

set -euo pipefail

FOLDER="${1:-$(cd "$(dirname "$0")/.." && pwd)/tests/fixtures/basic-site}"

# Resolve script directory to find project root (supports worktrees)
find_git_root() {
    local dir="$1"
    while [ "$dir" != "/" ]; do
        if [ -f "$dir/.git" ] || [ -d "$dir/.git" ]; then
            echo "$dir"
            return 0
        fi
        dir="$(dirname "$dir")"
    done
    return 1
}

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
MOSS_DIR=$(find_git_root "$SCRIPT_DIR")

if [ -z "$MOSS_DIR" ]; then
    echo "Error: Could not find git root from $SCRIPT_DIR" >&2
    exit 1
fi

log() { echo "[moss-test] $*" >&2; }
die() { echo "[moss-test] ERROR: $*" >&2; exit 1; }

# Cleanup on failure — kill any processes we started
VITE_PID=""
MOSS_PID=""
cleanup_on_exit() {
    local exit_code=$?
    if [ $exit_code -ne 0 ]; then
        log "Startup failed (exit $exit_code), cleaning up..."
        [ -n "$VITE_PID" ] && kill "$VITE_PID" 2>/dev/null || true
        [ -n "$MOSS_PID" ] && kill "$MOSS_PID" 2>/dev/null || true
    fi
}
trap cleanup_on_exit EXIT

# Validate folder exists
[ -d "$FOLDER" ] || die "Folder does not exist: $FOLDER"

# --- 1. MCP bridge port ---
MCP_PORT=9223  # Must match WEBSOCKET_PORT in mcp-server-tauri (default: 9223)
log "MCP bridge port: $MCP_PORT"

# --- 2. Vite port (must be 1420 — baked into devUrl in tauri.conf.json) ---
# We build moss WITHOUT --features custom-protocol so the binary loads from
# Vite via devUrl. devUrl is baked at compile time, so Vite has to be on 1420.
VITE_PORT=1420
if lsof -ti:"$VITE_PORT" >/dev/null 2>&1; then
    die "Port 1420 is in use (probably another moss worktree). Stop it first — devUrl in tauri.conf.json is baked to 1420, so the binary must connect there."
fi
export VITE_PORT
log "Vite port: $VITE_PORT"

# --- 3. Start Vite frontend ---
cd "$MOSS_DIR"
VITE_PORT=$VITE_PORT npm run frontend:dev > /tmp/moss-vite.log 2>&1 &
VITE_PID=$!
log "Vite started (PID $VITE_PID)"

# --- 4. Build with MCP feature (if binary is stale) ---
BINARY="$MOSS_DIR/target/debug/moss"
CARGO_TOML="$MOSS_DIR/crates/moss-desktop/Cargo.toml"
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"

if [ ! -f "$BINARY" ] || [ "$CARGO_TOML" -nt "$BINARY" ]; then
    log "Building moss with MCP feature..."
    # Note: NO custom-protocol feature — that flag forces Tauri prod mode and
    # serves embedded dist via tauri:// scheme, defeating Vite/HMR. Without it,
    # the binary loads from devUrl (http://localhost:1420) and CSS edits hot-reload.
    # CARGO_INCREMENTAL=0: this launcher build doesn't need the incremental cache
    # (it rebuilds only when Cargo.toml changes) and it bloats target/ by tens of GB.
    cd "$MOSS_DIR/crates/moss-desktop" && CARGO_INCREMENTAL=0 "$CARGO" build --features mcp 2>&1 | tail -3 >&2
    cd "$MOSS_DIR"
    log "Build complete"
else
    log "Binary up to date, skipping build"
fi

# --- 5. Wait for Vite to be ready ---
log "Waiting for Vite..."
for i in $(seq 1 30); do
    if curl -sf "http://localhost:$VITE_PORT" >/dev/null 2>&1; then
        log "Vite ready"
        break
    fi
    [ "$i" -eq 30 ] && die "Vite failed to start within 30s (check /tmp/moss-vite.log)"
    sleep 1
done

# --- 6. Start moss ---
VITE_PORT=$VITE_PORT MOSS_NO_FOCUS=1 \
    "$BINARY" preview "$FOLDER" > /tmp/moss-app.log 2>&1 &
MOSS_PID=$!
log "moss started (PID $MOSS_PID)"

# --- 7. Wait for MCP WebSocket bridge ---
log "Waiting for MCP bridge on port $MCP_PORT..."
for i in $(seq 1 30); do
    if lsof -i :"$MCP_PORT" -sTCP:LISTEN >/dev/null 2>&1; then
        log "MCP bridge ready"
        break
    fi
    # Check if moss is still running
    if ! kill -0 "$MOSS_PID" 2>/dev/null; then
        die "moss process exited unexpectedly (check /tmp/moss-app.log)"
    fi
    [ "$i" -eq 30 ] && die "MCP bridge not listening within 30s (check /tmp/moss-app.log)"
    sleep 1
done

# --- 8. Wait for preview server (localhost:8080) ---
log "Waiting for preview server..."
PREVIEW_PORT=""
for i in $(seq 1 60); do
    # Try common preview ports
    for port in 8080 8081 8082; do
        if curl -sf "http://localhost:$port" >/dev/null 2>&1; then
            PREVIEW_PORT=$port
            break 2
        fi
    done
    # Check if moss is still running
    if ! kill -0 "$MOSS_PID" 2>/dev/null; then
        die "moss process exited during compilation (check /tmp/moss-app.log)"
    fi
    [ "$i" -eq 60 ] && die "Preview server not responding within 60s (check /tmp/moss-app.log)"
    sleep 1
done
log "Preview server ready on port $PREVIEW_PORT"

# --- 9. Output connection info as JSON ---
cat <<EOF
{
  "mcp_port": $MCP_PORT,
  "vite_port": $VITE_PORT,
  "preview_url": "http://localhost:$PREVIEW_PORT",
  "preview_port": $PREVIEW_PORT,
  "vite_pid": $VITE_PID,
  "moss_pid": $MOSS_PID,
  "folder": "$FOLDER"
}
EOF
