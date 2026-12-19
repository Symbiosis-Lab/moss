#!/bin/bash
# moss-cleanup.sh — Safe cleanup of moss testing processes
#
# Kills moss preview, Vite dev servers, and cleans up MCP sockets.
# Explicitly skips VS Code and Electron processes.
#
# Usage: ./scripts/moss-cleanup.sh [--quiet]

set -euo pipefail

QUIET="${1:-}"

log() {
    [ "$QUIET" = "--quiet" ] || echo "$@"
}

# 1. Kill moss preview processes
MOSS_PIDS=$(pgrep -f "target/debug/moss" 2>/dev/null || true)
if [ -n "$MOSS_PIDS" ]; then
    log "Killing moss processes: $MOSS_PIDS"
    kill $MOSS_PIDS 2>/dev/null || true
    sleep 1
    for pid in $MOSS_PIDS; do
        if kill -0 "$pid" 2>/dev/null; then
            kill -9 "$pid" 2>/dev/null || true
        fi
    done
fi

# 2. Kill Vite processes on ports 1420-1439
for port in $(seq 1420 1439); do
    for pid in $(lsof -ti:"$port" 2>/dev/null || true); do
        CMD=$(ps -p "$pid" -o command= 2>/dev/null || true)
        if echo "$CMD" | grep -qiE "visual.?studio|code|electron"; then
            log "SKIP VS Code/Electron: $pid"
        elif echo "$CMD" | grep -qE "vite|node.*vite|npm.*frontend"; then
            log "Killing Vite on port $port: $pid"
            kill "$pid" 2>/dev/null || true
        else
            log "SKIP unknown on port $port ($pid): $CMD"
        fi
    done
done

# 3. Kill preview servers on ports 8080-8082
for port in 8080 8081 8082; do
    for pid in $(lsof -ti:"$port" 2>/dev/null || true); do
        CMD=$(ps -p "$pid" -o command= 2>/dev/null || true)
        if echo "$CMD" | grep -qiE "visual.?studio|code|electron"; then
            log "SKIP VS Code/Electron on port $port: $pid"
        elif echo "$CMD" | grep -qE "moss|target/debug"; then
            log "Killing preview server on port $port: $pid"
            kill "$pid" 2>/dev/null || true
        else
            log "SKIP unknown on port $port ($pid): $CMD"
        fi
    done
done

# 4. Clean up MCP sockets
rm -f /tmp/moss-mcp-*.sock 2>/dev/null || true

# 5. Verify
sleep 1
ERRORS=0

if pgrep -f "target/debug/moss" >/dev/null 2>&1; then
    log "WARNING: moss still running"
    ERRORS=$((ERRORS + 1))
else
    log "[OK] moss cleaned up"
fi

PORTS_IN_USE=""
for p in $(seq 1420 1439); do
    if lsof -ti:"$p" >/dev/null 2>&1; then
        PORTS_IN_USE="$PORTS_IN_USE $p"
    fi
done
if [ -n "$PORTS_IN_USE" ]; then
    log "WARNING: ports still in use:$PORTS_IN_USE"
    # Don't count as error — could be VS Code or other apps
else
    log "[OK] ports 1420-1439 free"
fi

SOCKETS=$(ls /tmp/moss-mcp-*.sock 2>/dev/null || true)
if [ -n "$SOCKETS" ]; then
    log "WARNING: sockets still exist: $SOCKETS"
    ERRORS=$((ERRORS + 1))
else
    log "[OK] sockets cleaned up"
fi

exit $ERRORS
