#!/bin/bash
# moss-claude.sh — Start a moss instance for an AI-assisted Claude session
# without colliding with a human's `pnpm run dev`.
#
# Design:
#   - Human's `pnpm run dev` owns the canonical ports (Vite 1420, preview 8080).
#   - This script seeds higher (Vite 1430+, MCP 9230+, preview 8090+) so a
#     human's session keeps working while a Claude session runs in parallel.
#   - Writes a per-worktree state file at /tmp/moss-claude-<cwd-hash>.json.
#     scripts/mcp-server-wrapper.sh reads this to route the MCP server to
#     the right moss instance.
#
# Why we bypass `tauri dev`:
#   tauri-cli v2 mangles the cargo-run arg order when binary args are passed
#   via `--` (binary args end up appearing as cargo flags). We sidestep it by
#   starting Vite directly + invoking the binary directly via `cargo run`,
#   with `TAURI_CONFIG` to override the baked devUrl at compile time.
#
# Usage:
#   ./scripts/moss-claude.sh [folder-path]
#
# Output (stdout): the absolute path to the state file.
# Logs go to /tmp/moss-claude-<hash>.log and stderr.

set -euo pipefail

FOLDER="${1:-$(cd "$(dirname "$0")/.." && pwd)/tests/fixtures/basic-site}"

# --- Resolve project root (supports worktrees) ---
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
[ -n "$MOSS_DIR" ] || { echo "Error: not in a git repo" >&2; exit 1; }

# State file keyed by worktree path so each Claude/worktree session is isolated.
CWD_HASH=$(printf '%s' "$MOSS_DIR/apps/desktop" | shasum | cut -c1-12)
STATE_FILE="/tmp/moss-claude-$CWD_HASH.json"
LOG_FILE="/tmp/moss-claude-$CWD_HASH.log"
VITE_LOG="/tmp/moss-claude-$CWD_HASH.vite.log"

log() { echo "[moss-claude] $*" >&2; }
die() { echo "[moss-claude] ERROR: $*" >&2; exit 1; }

# "-" launches with no folder, as a double-click on moss.app does: the
# launcher opens and no preview server starts.
NO_FOLDER=0
[ "$FOLDER" = "-" ] && NO_FOLDER=1
if [ "$NO_FOLDER" = 1 ]; then
    LAUNCH_ARGS=()
else
    [ -d "$FOLDER" ] || die "Folder does not exist: $FOLDER"
    LAUNCH_ARGS=(preview "$FOLDER")
fi

# --- Profile and identity ---
# MOSS_PROFILE=release builds an optimized binary. Default stays debug: it is
# what an agent driving the app interactively wants (fast to compile, and the
# app's own speed is irrelevant). Anything MEASURING the app must set release —
# a debug binary reports a 3s site build as 30s, which is a statement about
# rustc's optimizer, not about moss.
MOSS_PROFILE="${MOSS_PROFILE:-debug}"
case "$MOSS_PROFILE" in
    debug) PROFILE_FLAG="" ;;
    release) PROFILE_FLAG="--release" ;;
    *) die "MOSS_PROFILE must be 'debug' or 'release', got '$MOSS_PROFILE'" ;;
esac
BINARY="$MOSS_DIR/target/$MOSS_PROFILE/moss"
# MOSS_BUNDLED=1 serves the app's pages from inside the binary, as a shipped
# moss does, instead of from Vite. Use it to time a launch: Vite serves
# unbundled modules, so a page takes far longer to first paint from it.
FEATURES="mcp"
[ "${MOSS_BUNDLED:-0}" = "1" ] && FEATURES="mcp,custom-protocol"

# A release binary is single-instance, keyed by bundle identifier through
# /tmp/<identifier>_si.sock. Under the shipped identifier, a launch from here
# hands its `preview <folder>` to a running /Applications/moss.app, which
# switches the user's open site to ours, and then exits. The rebuild bench
# hit this. So a release build here bakes its own
# per-worktree identifier. Debug builds register no single-instance plugin
# and keep the shipped identifier (and its app-data dir).
OFFICIAL_IDENTIFIER="host.moss.publisher"
# Records which identifier this script baked into exactly which binary, so a
# MOSS_SKIP_BUILD launch can know it too; a binary built any other way does
# not match its stamp.
IDENTITY_FILE="$BINARY.identifier"
binary_stamp() { stat -c '%Y %s' "$1" 2>/dev/null || stat -f '%m %z' "$1"; }
IDENTIFIER=""
if [ "$MOSS_PROFILE" = release ]; then
    IDENTIFIER="${MOSS_IDENTIFIER:-$OFFICIAL_IDENTIFIER.wt$CWD_HASH}"
    [ "$IDENTIFIER" != "$OFFICIAL_IDENTIFIER" ] \
        || die "MOSS_IDENTIFIER=$OFFICIAL_IDENTIFIER is the shipped app's; a release launch under it messages /Applications/moss.app"
    if [ "${MOSS_SKIP_BUILD:-0}" = "1" ]; then
        REC_ID="" REC_STAMP=""
        read -r REC_ID REC_STAMP 2>/dev/null < "$IDENTITY_FILE" || true
        # Refused whether or not moss.app is running: under the shipped
        # identifier it either hands off to a running moss.app, or takes the
        # shipped socket so the user's next moss.app launch hands off to it.
        [ -f "$BINARY" ] && [ -n "$REC_ID" ] && [ "$REC_STAMP" = "$(binary_stamp "$BINARY")" ] \
            || die "REFUSING: MOSS_SKIP_BUILD=1 reuses $BINARY, which this script did not build, so its
bundle identifier is unknown and may be the shipped one. Rebuild once without MOSS_SKIP_BUILD
(that bakes $IDENTIFIER)."
        IDENTIFIER="$REC_ID"
    fi
fi

# --- Reuse existing session if alive ---
# Cross-check: recorded PID must be alive AND still own the recorded MCP port.
# Without the port check, a PID-reused-by-an-unrelated-process scenario blesses
# the wrong target (cheap on macOS where PIDs recycle faster than /tmp empties).
if [ "${MOSS_CLAUDE_DRY_RUN:-0}" != "1" ] && [ -f "$STATE_FILE" ]; then
    EXISTING_PID=$(F="$STATE_FILE" node -e 'console.log(JSON.parse(require("fs").readFileSync(process.env.F,"utf8")).pid)' 2>/dev/null || echo "")
    EXISTING_MCP=$(F="$STATE_FILE" node -e 'console.log(JSON.parse(require("fs").readFileSync(process.env.F,"utf8")).mcp_port)' 2>/dev/null || echo "")
    if [ -n "$EXISTING_PID" ] && kill -0 "$EXISTING_PID" 2>/dev/null \
        && [ -n "$EXISTING_MCP" ] \
        && lsof -a -p "$EXISTING_PID" -iTCP:"$EXISTING_MCP" -sTCP:LISTEN >/dev/null 2>&1; then
        log "Reusing existing session (PID $EXISTING_PID, MCP $EXISTING_MCP)"
        echo "$STATE_FILE"
        exit 0
    fi
    log "Stale or mismatched state file; recreating"
    rm -f "$STATE_FILE"
fi

# --- Allocate Vite port (seeded from 1430 so human's 1420 is untouched) ---
# Normally the first free port from 1430. MOSS_VITE_PORT pins it instead.
#
# Pinning matters because devUrl is baked into the binary by generate_context!
# at COMPILE time; nothing at launch can move it. So a binary reused via MOSS_SKIP_BUILD goes looking for the port it was
# built against, a fresh allocation today hands Vite a different one, and the
# app quietly loads its setup notice instead of the shell — no build is ever
# triggered and the preview server never opens. That failure reads as a hang,
# 90s from the launcher and nothing obviously wrong in the app log.
if [ -n "${MOSS_VITE_PORT:-}" ]; then
    VITE_PORT="$MOSS_VITE_PORT"
    log "Vite port pinned to $VITE_PORT by MOSS_VITE_PORT"
elif [ "${MOSS_SKIP_BUILD:-0}" = "1" ]; then
    die "MOSS_SKIP_BUILD=1 requires MOSS_VITE_PORT, set to the port the binary was BUILT against.
Without it this allocates a free port today while the binary still points at the one
it was compiled with, and moss loads a setup notice instead of the shell."
else
    VITE_PORT=$(cd "$MOSS_DIR/apps/desktop" && node -e '
import("port-authority").then(m => m.find(1430)).then(p => { console.log(p); process.exit(0); })
  .catch(e => { console.error(e); process.exit(1); });
')
fi
[ -n "$VITE_PORT" ] || die "Could not allocate Vite port"

TAURI_CONFIG_JSON=$(ID="$IDENTIFIER" PORT="$VITE_PORT" node -e '
  const c = { build: { devUrl: "http://localhost:" + process.env.PORT } };
  if (process.env.ID) c.identifier = process.env.ID;
  console.log(JSON.stringify(c));
')

# Prints what a launch would use, touching nothing. Check it before the first
# release launch on a machine where moss.app runs.
if [ "${MOSS_CLAUDE_DRY_RUN:-0}" = "1" ]; then
    SOCK=""
    [ -z "$IDENTIFIER" ] || SOCK="/tmp/$(printf '%s' "$IDENTIFIER" | tr '.-' '__')_si.sock"
    [ "$MOSS_PROFILE" = debug ] && SOCK="(none: debug builds are not single-instance)"
    ID="$IDENTIFIER" SOCK="$SOCK" P="$MOSS_PROFILE" TC="$TAURI_CONFIG_JSON" node -e '
      const e = process.env;
      console.log(JSON.stringify({ profile: e.P, identifier: e.ID || null, si_socket: e.SOCK || null, tauri_config: JSON.parse(e.TC) }));
    '
    exit 0
fi

# MCP and preview port bases — moss honors these env vars and scans up if taken.
MCP_BASE=9230
PREVIEW_BASE=8090
log "Ports: vite=$VITE_PORT, mcp_base=$MCP_BASE, preview_base=$PREVIEW_BASE"

# --- Helpers (defined before launch so the failure trap can use them) ---

# Collect ROOT + all descendants (recursive). Returns comma-separated PIDs.
collect_descendants() {
    local root=$1
    local all="$root"
    local frontier="$root"
    local depth=0
    while [ -n "$frontier" ] && [ $depth -lt 6 ]; do
        local next=""
        for pid in $frontier; do
            local kids
            kids=$(pgrep -P "$pid" 2>/dev/null | tr '\n' ' ')
            next="$next $kids"
        done
        frontier=$(echo "$next" | tr -s ' ')
        all="$all $frontier"
        depth=$((depth + 1))
    done
    echo "$all" | tr ' ' '\n' | grep -v '^$' | sort -u | tr '\n' ',' | sed 's/,$//'
}

# Wait for any descendant of $1 to own a TCP listener in [base, base+span).
wait_for_listen() {
    local target_pid=$1 base=$2 span=$3 deadline=$4
    local end=$((SECONDS + deadline))
    while [ $SECONDS -lt $end ]; do
        if ! kill -0 "$target_pid" 2>/dev/null; then
            return 1
        fi
        local pids
        pids=$(collect_descendants "$target_pid")
        if [ -n "$pids" ]; then
            local found
            found=$(lsof -a -p "$pids" -iTCP -sTCP:LISTEN -P -n 2>/dev/null \
                | awk -v base="$base" -v top="$((base + span))" '
                    NR > 1 {
                        n = split($9, a, ":")
                        port = a[n] + 0
                        if (port >= base && port < top) { print port; exit }
                    }
                ')
            if [ -n "$found" ]; then
                echo "$found"
                return 0
            fi
        fi
        sleep 1
    done
    return 1
}

kill_tree() {
    local root=$1
    [ -n "$root" ] || return 0
    kill -0 "$root" 2>/dev/null || return 0
    local pids
    pids=$(collect_descendants "$root")
    if [ -n "$pids" ]; then
        kill ${pids//,/ } 2>/dev/null || true
    fi
}

VITE_PID=""
MOSS_PID=""
cleanup_on_fail() {
    local exit_code=$?
    if [ $exit_code -ne 0 ]; then
        log "Failure (exit $exit_code) — killing moss + vite trees"
        kill_tree "$MOSS_PID"
        kill_tree "$VITE_PID"
    fi
}
trap cleanup_on_fail EXIT

# --- Start Vite (handles HMR for the webview) ---
log "Starting Vite on port $VITE_PORT ..."
cd "$MOSS_DIR/apps/desktop"
# Fresh-worktree guard: a new worktree has no node_modules/.bin/vite, so the
# first launch fails with "vite: command not found". Install on demand.
if [ ! -x "node_modules/.bin/vite" ]; then
    log "node_modules/.bin/vite missing — running pnpm install ..."
    pnpm install || die "pnpm install failed"
fi
VITE_PORT="$VITE_PORT" pnpm run frontend:dev > "$VITE_LOG" 2>&1 &
VITE_PID=$!

# Wait for Vite to bind. We poll the port directly instead of waiting on a PID,
# because pnpm spawns its child via a shim and the listener may live below it.
for i in $(seq 1 30); do
    if curl -sf "http://localhost:$VITE_PORT" >/dev/null 2>&1; then
        log "Vite ready (PID tree rooted at $VITE_PID)"
        break
    fi
    if ! kill -0 "$VITE_PID" 2>/dev/null; then
        die "Vite exited unexpectedly (check $VITE_LOG)"
    fi
    [ "$i" -eq 30 ] && die "Vite did not start within 30s (check $VITE_LOG)"
    sleep 1
done

# --- Build moss with devUrl override + features mcp ---
# TAURI_CONFIG is read by tauri-build at compile time and merged with
# tauri.conf.json. This re-bakes devUrl to our Vite port. Cargo's incremental
# build keeps the rebuild fast after the first compile.
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
# MOSS_SKIP_BUILD=1 launches whatever binary is already at target/$MOSS_PROFILE/,
# without asking cargo whether it matches the checkout. This exists for A/B
# measurement: to compare two commits you build each once, keep the binaries,
# and alternate legs — and a rebuild between legs would defeat the point by
# making "the same binary" untrue. Pair it with MOSS_VITE_PORT (see above);
# it refuses to run without one. It is never right for ordinary development:
# nothing checks that the binary corresponds to the source you are looking at.
if [ "${MOSS_SKIP_BUILD:-0}" = "1" ]; then
    log "MOSS_SKIP_BUILD=1 — using the existing $MOSS_PROFILE binary, NOT building"
    [ "${MOSS_BUNDLED:-0}" = "1" ] && log "MOSS_BUNDLED=1 has no effect here: the binary serves its pages the way it was built"
else
if [ "${MOSS_BUNDLED:-0}" = "1" ]; then
    log "MOSS_BUNDLED=1 — building the frontend into dist/ ..."
    pnpm run frontend:build >> "$LOG_FILE" 2>&1 || die "frontend build failed (check $LOG_FILE)"
fi
log "Building moss ($MOSS_PROFILE) with --features $FEATURES (devUrl=http://localhost:$VITE_PORT) ..."
# CARGO_INCREMENTAL=0: agent/worktree builds don't benefit from the incremental
# cache (each worktree builds once per session) and it bloats target/ by tens of GB.
CARGO_INCREMENTAL=0 TAURI_CONFIG="$TAURI_CONFIG_JSON" \
    "$CARGO" build --manifest-path ../../crates/moss-desktop/Cargo.toml --features "$FEATURES" $PROFILE_FLAG \
    >> "$LOG_FILE" 2>&1 \
    || die "cargo build failed (check $LOG_FILE)"
[ -z "$IDENTIFIER" ] || echo "$IDENTIFIER $(binary_stamp "$BINARY")" > "$IDENTITY_FILE"
fi

# --- Launch the moss binary directly ---
[ -x "$BINARY" ] || die "moss binary missing at $BINARY after build"
# Wall clock just before exec, so a launch can be timed from here, not only
# from moss's own main (scripts/startup-paint.mjs --t0-unix-ms).
LAUNCH_UNIX_MS=$(perl -MTime::HiRes=time -e 'printf "%d", time * 1000')
log "Launching moss binary: $BINARY ${LAUNCH_ARGS[*]:-} (identifier: ${IDENTIFIER:-shipped})"
MCP_BRIDGE_PORT="$MCP_BASE" \
MOSS_PREVIEW_PORT_BASE="$PREVIEW_BASE" \
VITE_PORT="$VITE_PORT" \
MOSS_NO_FOCUS=1 \
MOSS_LOG_SUFFIX="wt-$(basename "$MOSS_DIR")-$CWD_HASH" \
    "$BINARY" ${LAUNCH_ARGS[@]+"${LAUNCH_ARGS[@]}"} >> "$LOG_FILE" 2>&1 &
MOSS_PID=$!
log "moss started (PID $MOSS_PID)"

# --- Wait for MCP bridge and preview server ---
log "Waiting for MCP bridge in $MCP_BASE..$((MCP_BASE + 99)) ..."
MCP_PORT=$(wait_for_listen "$MOSS_PID" "$MCP_BASE" 100 60) \
    || die "MCP bridge did not start within 60s (check $LOG_FILE)"
log "MCP bridge ready on port $MCP_PORT"

PREVIEW_PORT=null
if [ "$NO_FOLDER" = 0 ]; then
    log "Waiting for preview server in $PREVIEW_BASE..$((PREVIEW_BASE + 99)) ..."
    PREVIEW_PORT=$(wait_for_listen "$MOSS_PID" "$PREVIEW_BASE" 100 90) \
        || die "Preview server did not start within 90s (check $LOG_FILE)"
    log "Preview server ready on port $PREVIEW_PORT"
fi

# --- Write state file ---
cat > "$STATE_FILE" <<EOF
{
  "cwd": "$MOSS_DIR",
  "pid": $MOSS_PID,
  "vite_pid": $VITE_PID,
  "vite_port": $VITE_PORT,
  "mcp_port": $MCP_PORT,
  "preview_port": $PREVIEW_PORT,
  "folder": "$FOLDER",
  "launch_unix_ms": $LAUNCH_UNIX_MS,
  "log_file": "$LOG_FILE",
  "vite_log": "$VITE_LOG"
}
EOF
log "State written: $STATE_FILE"

echo "$STATE_FILE"
