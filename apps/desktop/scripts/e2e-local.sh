#!/usr/bin/env bash
# Run the E2E suite locally on a Linux box, mirroring the E2E jobs in .github/workflows/pr.yml.
#
# This is the local half of the "iterate locally, CI confirms once" loop. The
# machine needs webkit2gtk, tauri-driver and xvfb. Keep the build/run steps here in sync with
# pr.yml: this script exists so the local recipe can't drift silently from CI.
#
# Usage:
#   scripts/e2e-local.sh                # build (staging URL baked in), then run
#   scripts/e2e-local.sh --skip-build   # reuse ../../target/release/moss
#   scripts/e2e-local.sh --spec tests/e2e/specs/<file>.ts   # one wdio spec
set -euo pipefail
cd "$(dirname "$0")/.."

source scripts/e2e-build-env.sh

SKIP_BUILD=false
SPEC=""
while [ $# -gt 0 ]; do
  case "$1" in
    --skip-build) SKIP_BUILD=true; shift ;;
    --spec) SPEC="$2"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

command -v xvfb-run >/dev/null || { echo "xvfb-run missing: install it (the xvfb package)" >&2; exit 1; }
command -v tauri-driver >/dev/null || { echo "tauri-driver missing — cargo binstall -y --force tauri-driver" >&2; exit 1; }

# ../../target must BE cargo's target directory, not merely a path next to it. The
# suite hardcodes it in tests/e2e/wdio.conf.ts, tests/e2e/tests/cli-hooks.test.ts
# and tests/e2e/step-definitions/search.steps.ts, and pr.yml uploads
# ../../target/release/moss as an artifact — so a redirect that leaves ../../target
# pointing somewhere else breaks the run even though the build succeeded. A
# SYMLINKED ../../target is fine (e.g. a per-worktree cache relocated to another
# volume); it still resolves to the directory cargo writes.
#
# What is not fine is an absolute `build.target-dir` in ~/.cargo/config.toml or a
# stray CARGO_TARGET_DIR: those always win, and cargo then never consults
# ../../target at all: the binary lands elsewhere while the suite looks through
# ../../target, finds nothing, and reads like a corrupted build cache. This check
# names the real cause up front, before paying for a release build.
cargo_bin=$(command -v cargo || echo "${CARGO_HOME:-$HOME/.cargo}/bin/cargo")
if [ -x "$cargo_bin" ]; then
  cargo_target=$("$cargo_bin" metadata --format-version 1 --no-deps --offline 2>/dev/null |
    node -pe 'JSON.parse(require("fs").readFileSync(0,"utf8")).target_directory' 2>/dev/null) || cargo_target=""
  if [ -n "$cargo_target" ] && [ "$(readlink -f "$cargo_target")" != "$(readlink -f ../../target)" ]; then
    echo "cargo builds into:  $(readlink -f "$cargo_target")" >&2
    echo "../../target resolves to: $(readlink -f ../../target)" >&2
    echo "These must be the same directory, or the suite cannot find the binary it just built." >&2
    echo "Check CARGO_TARGET_DIR and 'build.target-dir' in ~/.cargo/config.toml — an absolute" >&2
    echo "target-dir there overrides ../../target for every worktree on the machine. To keep" >&2
    echo "builds off the root disk, symlink each worktree's ../../target instead." >&2
    exit 1
  fi
fi

if [ "$SKIP_BUILD" = false ]; then
  # Same invocation as pr.yml: the bundler step may fail on Linux after the
  # binary is already built, so tolerate the exit code and check the binary.
  # A `generate-artifacts does not exist` error from the bundler is expected
  # here and is NOT the failure — the binary is already linked by that point.
  CI=true pnpm run build || true
fi
test -f ../../target/release/moss || {
  echo "../../target/release/moss not found — build failed before the binary step" >&2
  echo "(looked in $(readlink -f ../../target)/release/moss)" >&2
  exit 1
}

# @requires-stripe specs self-skip unless STRIPE_CONFIGURED=true (wdio.conf.ts);
# that's only set in CI from a GitHub secret, so they skip locally — CI covers them.
if [ -n "$SPEC" ]; then
  xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24" \
    npx tsx node_modules/@wdio/cli/bin/wdio.js run tests/e2e/wdio.conf.ts --spec "$SPEC"
else
  xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24" bash -c '
    npx vitest run --config tests/e2e/vitest.config.ts &&
    npx tsx node_modules/@wdio/cli/bin/wdio.js run tests/e2e/wdio.conf.ts
  '
fi
