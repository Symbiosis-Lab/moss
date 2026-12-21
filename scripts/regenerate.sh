#!/usr/bin/env bash
# Rewrite every checked-in file that a command can write, in the order one feeds
# the next. On a clean tree whose files are current it changes nothing, so after
# a rebase the diff it leaves is what the branch itself changes: read it.
#
#   bash scripts/regenerate.sh
#
# The size limits in ratchet-baseline.open.json are not here: each is a reviewed
# decision (scripts/ratchet.mjs accept, tighten). Nor are pictures and films.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

# golden <count> <cargo test arguments>: run the tests that write a golden. A
# renamed test matches no filter and cargo still exits 0, so the count is held.
golden() {
  local want=$1 log passed
  shift
  log=$(mktemp)
  cargo test "$@" 2>&1 | tee "$log"
  passed=$(awk '/^test result: ok/ { n += $4 } END { print n + 0 }' "$log")
  rm -f "$log"
  [ "$passed" -eq "$want" ] || { echo "regenerate: $passed tests ran, not $want: cargo test $*" >&2; exit 1; }
}

step "Rust tables that TypeScript and the reference pages read"
# The app crate does not compile without its frontend folder; any build of it will do.
[ -d apps/desktop/dist ] || pnpm run frontend:build
cargo run --quiet -p moss-desktop --bin generate-artifacts --features dev-tools -- --all
UPDATE_ENGINE_CONTRACT=1 golden 2 -p moss-build --lib -- \
  the_contract_matches_the_command_table the_built_in_schema_the_ui_carries_is_current

step "Bundles built from TypeScript"
for package in moss-api moss-syntax moss-watercolor moss-blueprint-grid; do
  pnpm --filter "@symbiosis-lab/$package" run build
done
node scripts/build-backend-scripts.mjs
node scripts/build-site-watercolor.mjs

step "Stylesheet copies and the layer audit"
UPDATE_PAGE_CSS=1 golden 1 -p moss-build --lib -- the_bindings_page_css_matches_the_standalone_stylesheet
(cd apps/desktop && node scripts/layer-audit.mjs --write)

step "Goldens the render gates read"
SNAPSHOTS=overwrite golden 2 -p moss-core --lib -- \
  screen_page_render_gate_golden_matches vertical_sizes_render_gate_golden_matches_the_synthesizer
SNAPSHOTS=overwrite DEPLOY_ONLY_FIXTURES=overwrite golden 2 -p moss-build --lib -- \
  the_model_rows_the_render_gate_holds_the_stylesheet_to_are_current deploy_only_fixture_matches_the_real_emitter
SERVED_PATHS=overwrite golden 1 -p moss-build --test it -- a_site_with_every_generator_on_serves_the_listed_paths
SNAPSHOTS=overwrite golden 1 -p moss-cli --test it -- picture_viewer_test::fixtures_match_the_build

step "Expected pages of the snapshot sites"
SNAPSHOTS=overwrite cargo test -p moss-build --test snapshot_tests -- --test-threads=1
SNAPSHOTS=overwrite cargo test -p moss-desktop --test it snapshot_tests:: -- --test-threads=1

step "Documents"
bash scripts/build-moss-cli.sh
MOSS_BIN="${CARGO_TARGET_DIR:-target}/debug/moss-cli" node scripts/sync-reference.mjs --write
node scripts/sync-docs-states.mjs
node scripts/gen-architecture-diagrams.mjs
node scripts/ratchet.mjs docs

step "Changed files"
git status --short
