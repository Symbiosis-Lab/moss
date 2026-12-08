#!/usr/bin/env bash
# pre-release-check.sh — every check a release needs, run on the Mac before a
# release branch is cut, so nothing is first found at the cut.
#
# It also covers WebKit for the app-UI render gates, which CI's Linux runner
# does not (RENDER_GATES_APP_UI_PROJECT narrows those to chromium there; see
# scripts/render-gates.sh). This script leaves it unset, so both engines run.
#
# Legs, each mirroring one pull-request CI job (no apt/xvfb bootstrap on a Mac
# with a display, and the binaries are built once and reused in-process):
#   engine-rust-tests    the engine crates' all-feature suite, from the repo root
#   engine-render-gates  the engine's site gates, in Chromium and WebKit
#   rust-tests           the app crate's suite and its generated-file checks
#   frontend-tests       typecheck and coverage
#   test-plugins         each plugin's typecheck, build and tests
#   e2e-cli              build moss + moss-cli, then the CLI e2e suite
#   render-gates         the app's render gates, both engines
#
# Usage:
#   bash scripts/pre-release-check.sh                # everything, in order
#   bash scripts/pre-release-check.sh --list          # print selected legs, exit
#   bash scripts/pre-release-check.sh --skip rust-tests --skip test-plugins
#   bash scripts/pre-release-check.sh --only render-gates
#
# Legs run in order and each continues past a FAILED leg (not past a failed
# step within a leg); exits 1 if any leg failed. Per-leg logs land under
# target/pre-release-check/<leg>.log at the repo root.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$(cd ../.. && pwd)
LOG_DIR="$ROOT/target/pre-release-check"
mkdir -p "$LOG_DIR"

# A leaked CI-style env would narrow the app-UI gates to one engine.
unset RENDER_GATES_APP_UI_PROJECT

# The same env CI's Rust jobs set; rust-cache folds it into its key, so this
# script reusing target/ must agree with them.
export CARGO_PROFILE_DEV_DEBUG=0

ALL_LEGS=(engine-rust-tests engine-render-gates rust-tests frontend-tests test-plugins e2e-cli render-gates)

# Linear search, no namerefs or associative arrays: this runs under macOS's bash 3.2.
contains() {
  local needle=$1
  shift
  local x
  for x in "$@"; do
    [ "$x" = "$needle" ] && return 0
  done
  return 1
}

# Builds target/release/moss and target/release/moss-cli once per run
# (e2e-cli and render-gates both need them). Cargo writes to CARGO_OUT, the
# caller's CARGO_TARGET_DIR when one is set.
CARGO_OUT="${CARGO_TARGET_DIR:-$ROOT/target}"
_BINARIES_BUILT=""
build_test_binaries() {
  [ -n "$_BINARIES_BUILT" ] && return 0

  echo "== Build app carrier comparator (target/release/moss) =="
  MOSS_SETA_URL=https://staging.mosspub.com \
    cargo build --locked -p moss-desktop --bin moss || return 1
  mkdir -p "$ROOT/target/release"
  cp "$CARGO_OUT/debug/moss" "$ROOT/target/release/moss"

  echo "== Build the CLI with the browser editor (target/release/moss-cli) =="
  (cd "$ROOT" && bash scripts/build-moss-cli.sh --locked --release) || return 1
  [ "$CARGO_OUT" = "$ROOT/target" ] || cp "$CARGO_OUT/release/moss-cli" "$ROOT/target/release/moss-cli"
  test -f "$ROOT/target/release/moss-cli" || { echo "moss-cli not found after build" >&2; return 1; }

  echo "== Build the preview server for browser checks =="
  pnpm run build:browser || return 1
  cargo build --locked -p moss-server || return 1

  _BINARIES_BUILT=1
}

# ---------------------------------------------------------------------------
# Legs. Each is `&&`-chained so it stops at its own first failing step; the
# leg runner below is what lets the script continue past a failed leg.

check_duplicate_deps() {
  local dups
  dups=$(cargo tree -d -p moss-desktop)
  if [ -n "$dups" ]; then
    echo "duplicate dependencies:"
    echo "$dups"
    if echo "$dups" | grep -E "^(hyper|tokio|reqwest) " | grep -v "(\*)"; then
      echo "critical duplicate detected — review before merging"
      return 1
    fi
  fi
  return 0
}

check_generated_artifacts() {
  cargo run --quiet -p moss-desktop --bin generate-artifacts --features dev-tools -- --all || return 1
  local stale
  stale=$(git -C "$ROOT" status --porcelain -- $(node -p "require('./scripts/generated-artifacts.json').join(' ')"))
  if [ -n "$stale" ]; then
    echo "generated artifacts are stale. Regenerate and commit:"
    echo "  cargo run -p moss-desktop --bin generate-artifacts --features dev-tools -- --all"
    echo "$stale"
    return 1
  fi
}

leg_engine-rust-tests() {
  (cd "$ROOT" && env -u MOSS_HOME -u TMPDIR \
    cargo test --workspace --exclude moss-desktop --exclude moss-server --all-features --no-fail-fast)
}

leg_engine-render-gates() {
  (cd "$ROOT" &&
    pnpm exec playwright install chromium webkit &&
    bash scripts/build-moss-cli.sh --locked &&
    bash scripts/render-gates.sh --check &&
    MOSS_BIN="$CARGO_OUT/debug/moss-cli" bash scripts/render-gates.sh)
}

leg_rust-tests() {
  node scripts/check-tauri-plugin-parity.mjs &&
  node scripts/check-crate-dag.mjs &&
  pnpm run frontend:build &&
  check_duplicate_deps &&
  cargo test -p moss-desktop --tests --all-features --no-fail-fast &&
  check_generated_artifacts
}

leg_frontend-tests() {
  pnpm run typecheck &&
  pnpm run coverage:ts
}

leg_test-plugins() {
  local dir name
  for dir in "$ROOT"/plugins/*/; do
    [ -f "${dir}package.json" ] || continue
    name=$(basename "$dir")
    echo "== plugin: $name =="
    ( cd "$dir" && npx tsc --noEmit && pnpm run build && pnpm run test:coverage ) || return 1
  done
}

leg_e2e-cli() {
  build_test_binaries &&
  MOSS_SETA_URL=https://staging.mosspub.com \
    npx vitest run --config tests/e2e/vitest.config.ts --coverage
}

leg_render-gates() {
  build_test_binaries &&
  bash scripts/render-gates.sh --check &&
  MOSS_BIN="$ROOT/target/release/moss" \
    MOSS_CLI_BIN="$ROOT/target/release/moss-cli" \
    MOSS_SERVER_BIN="$CARGO_OUT/debug/moss-server" \
    bash scripts/render-gates.sh
}

# case dispatch, not `"leg_$1"` as a command: a hyphenated function name is
# legal bash, but calling one by a built name is not worth the surprise.
run_one_leg() {
  local head version tree_state
  head=$(git rev-parse HEAD) || return 1
  version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml")
  if [ -n "$(git status --porcelain --untracked-files=normal)" ]; then
    tree_state=dirty
  else
    tree_state=clean
  fi
  printf 'provenance: leg=%s version=%s head=%s tree=%s\n' "$1" "$version" "$head" "$tree_state"

  case "$1" in
    engine-rust-tests) leg_engine-rust-tests ;;
    engine-render-gates) leg_engine-render-gates ;;
    rust-tests) leg_rust-tests ;;
    frontend-tests) leg_frontend-tests ;;
    test-plugins) leg_test-plugins ;;
    e2e-cli) leg_e2e-cli ;;
    render-gates) leg_render-gates ;;
    *) echo "unknown leg: $1" >&2; return 2 ;;
  esac
}

# ---------------------------------------------------------------------------
# Argument parsing: --skip <leg> (repeatable), --only <leg> (repeatable),
# --list.
SKIP_LEGS=()
ONLY_LEGS=()
DO_LIST=false
while [ $# -gt 0 ]; do
  case "$1" in
    --skip)
      [ $# -ge 2 ] || { echo "--skip needs a leg name" >&2; exit 2; }
      SKIP_LEGS+=("$2"); shift 2 ;;
    --only)
      [ $# -ge 2 ] || { echo "--only needs a leg name" >&2; exit 2; }
      ONLY_LEGS+=("$2"); shift 2 ;;
    --list)
      DO_LIST=true; shift ;;
    -h|--help)
      echo "Usage: $0 [--skip <leg>]... [--only <leg>]... [--list]"
      echo "Legs: ${ALL_LEGS[*]}"
      exit 0 ;;
    *)
      echo "unknown argument: $1 (want --skip/--only/--list/--help)" >&2
      exit 2 ;;
  esac
done

for leg in ${SKIP_LEGS[@]+"${SKIP_LEGS[@]}"} ${ONLY_LEGS[@]+"${ONLY_LEGS[@]}"}; do
  contains "$leg" "${ALL_LEGS[@]}" || {
    echo "unknown leg: $leg (want one of: ${ALL_LEGS[*]})" >&2
    exit 2
  }
done

SELECTED=()
for leg in "${ALL_LEGS[@]}"; do
  if [ ${#ONLY_LEGS[@]} -gt 0 ]; then
    contains "$leg" ${ONLY_LEGS[@]+"${ONLY_LEGS[@]}"} && SELECTED+=("$leg")
  else
    contains "$leg" ${SKIP_LEGS[@]+"${SKIP_LEGS[@]}"} || SELECTED+=("$leg")
  fi
done

if [ "$DO_LIST" = true ]; then
  printf '%s\n' ${SELECTED[@]+"${SELECTED[@]}"}
  exit 0
fi

if [ ${#SELECTED[@]} -eq 0 ]; then
  echo "no legs selected" >&2
  exit 1
fi

# ---------------------------------------------------------------------------
# Run legs in order, each continuing past a failed leg. Parallel indexed
# arrays for results: no associative arrays under bash 3.2.
RESULT_STATUS=()
RESULT_DUR=()
OVERALL=0
SCRIPT_START=$(date +%s)

for leg in "${SELECTED[@]}"; do
  logfile="$LOG_DIR/$leg.log"
  : > "$logfile"
  start=$(date +%s)
  if run_one_leg "$leg" >>"$logfile" 2>&1; then
    st=PASS
  else
    st=FAIL
    OVERALL=1
  fi
  end=$(date +%s)
  dur=$((end - start))
  RESULT_STATUS+=("$st")
  RESULT_DUR+=("$dur")
  printf '%s %-20s %02d:%02d  (log: %s)\n' "$st" "$leg" "$((dur / 60))" "$((dur % 60))" "$logfile"
done

SCRIPT_END=$(date +%s)
TOTAL=$((SCRIPT_END - SCRIPT_START))

echo
echo "leg                  status  time"
for i in "${!SELECTED[@]}"; do
  printf '%-21s %-6s %02d:%02d\n' "${SELECTED[$i]}" "${RESULT_STATUS[$i]}" "$((RESULT_DUR[$i] / 60))" "$((RESULT_DUR[$i] % 60))"
done
printf 'total: %02d:%02d\n' "$((TOTAL / 60))" "$((TOTAL % 60))"

exit $OVERALL
