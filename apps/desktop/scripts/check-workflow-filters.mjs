#!/usr/bin/env node
// check-workflow-filters.mjs — a downstream job's paths filter may not be wider
// than the filter of the job it needs.
//
// The failure this exists for:
//
//   render-gates    if: needs.build-app.result == 'success' && render_gates_changed
//   build-app       if: e2e_changed
//   e2e-linux       treats a `skipped` leg as a pass (correct — a path-filtered
//                   leg reports skipped, and a required check hangs on pending)
//
// With `tests/render-gates/**` in `render_gates` and not in `e2e`, a PR
// touching only a gate's own spec sets render_gates_changed=true, e2e_changed
// =false, skips build-app and render-gates, and merges green having run
// no gate at all. Every individual piece is deliberate; the hole is only
// visible when you read three of them together, which is what a script is for.
//
// The rule: if job B needs job A, and A is gated on filter `fa` while B is
// gated on filter `fb`, then every path in `fb` must be covered by `fa` —
// otherwise B has a trigger it can never act on.
//
// Deliberately not general: it reads the three `needs.<job>.result == 'success'`
// dependencies that exist in pr.yml today rather than parsing `if:` expressions.
// A fourth would need a line here, and that is the right amount of friction.
//
// Usage: node scripts/check-workflow-filters.mjs   (exit 0 green / 1 red)

import { readFileSync } from "node:fs";

const WORKFLOW = ".github/workflows/pr.yml";

// job -> the detect-changes output it is gated on. The `needs` edges are read
// from the file; this table is only the filter each job consumes.
const GATED_ON = {
  "build-app": "e2e",
  "e2e-cli": "e2e",
  "render-gates": "render_gates",
  "render-gates-nobuild": "render_gates",
};

/** Parse the `filters: |` block of the paths-filter step into {name: [glob]}. */
function readFilters(text) {
  const lines = text.split("\n");
  const start = lines.findIndex((l) => /^\s*filters:\s*\|\s*$/.test(l));
  if (start === -1) throw new Error(`no \`filters: |\` block in ${WORKFLOW}`);
  const indent = lines[start].match(/^(\s*)/)[1].length;

  const filters = {};
  let current = null;
  for (const line of lines.slice(start + 1)) {
    if (line.trim() === "" || line.trim().startsWith("#")) continue;
    const lead = line.match(/^(\s*)/)[1].length;
    if (lead <= indent) break; // block ended
    // `[0-9]` is load-bearing: without it `e2e` does not match, every
    // comparison against it is skipped, and this script passes vacuously.
    const name = line.match(/^\s*([a-z0-9_]+):\s*$/);
    if (name) {
      current = name[1];
      filters[current] = [];
      continue;
    }
    const glob = line.match(/^\s*-\s*'([^']+)'\s*$/);
    if (glob && current) filters[current].push(glob[1]);
  }
  return filters;
}

/** Does `wide` (one glob) admit everything `narrow` (one glob) admits? */
function covers(wide, narrow) {
  if (wide === narrow) return true;
  if (wide.endsWith("/**")) return narrow.startsWith(wide.slice(0, -2));
  return false;
}

/**
 * `needs: [a, b]` / `needs: a` for one job key.
 *
 * Line-based, because a job's body ends at the next line indented by exactly
 * two spaces — and a substring search for `"\n  "` matches every indented line
 * inside the body instead, which made this return `[]` for every job and the
 * whole script pass vacuously.
 */
function readNeeds(text, job) {
  const lines = text.split("\n");
  const at = lines.findIndex((l) => l === `  ${job}:`);
  if (at === -1) throw new Error(`job \`${job}\` not found in ${WORKFLOW}`);
  for (const line of lines.slice(at + 1)) {
    if (/^  \S/.test(line)) break; // next job key
    const m = line.match(/^\s*needs:\s*(.+)$/);
    if (!m) continue;
    return m[1]
      .replace(/[[\]]/g, "")
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
  }
  return [];
}

const text = readFileSync(WORKFLOW, "utf8");
const filters = readFilters(text);
const problems = [];

for (const [job, ownFilter] of Object.entries(GATED_ON)) {
  for (const dep of readNeeds(text, job)) {
    const depFilter = GATED_ON[dep];
    if (!depFilter || depFilter === ownFilter) continue;
    const wide = filters[depFilter];
    const narrow = filters[ownFilter];
    if (!wide || !narrow) {
      problems.push(`RED ${job}: filter \`${ownFilter}\` or \`${depFilter}\` is not in ${WORKFLOW}`);
      continue;
    }
    for (const path of narrow) {
      if (!wide.some((w) => covers(w, path))) {
        problems.push(
          `RED ${job} triggers on '${path}' but its dependency \`${dep}\` does not — ` +
            `\`${dep}\` skips, so ${job} skips, and the aggregator reads skipped as pass. ` +
            `Add '${path}' to the \`${depFilter}\` filter.`
        );
      }
    }
  }
}

const counts = Object.entries(filters)
  .map(([k, v]) => `${k}:${v.length}`)
  .join(" ");
if (problems.length) {
  for (const p of problems) console.log(p);
  console.log(`check-workflow-filters: FAIL — ${problems.length} filter(s) wider than their dependency`);
  process.exit(1);
}
console.log(`check-workflow-filters: OK — every gated job's paths are a subset of its dependency's (${counts})`);
