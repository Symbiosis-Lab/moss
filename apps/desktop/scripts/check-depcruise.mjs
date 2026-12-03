#!/usr/bin/env node
/**
 * Frontend dependency gate: dependency-cruiser + a shrink-only, fail-on-stale baseline.
 *
 * Rules live in .dependency-cruiser.cjs (THE frontend architecture doc).
 * Known debt lives in scripts/depcruise-baseline.json — one "rule: from -> to" line each.
 *
 * Semantics (both directions are red — the baseline can only ever SHRINK):
 *   - a violation NOT in the baseline  -> NEW    -> exit 1 (fix the import; never baseline new code)
 *   - a baseline entry no longer firing -> STALE -> exit 1 (debt was paid; run --update to shrink)
 *
 * Usage:
 *   node scripts/check-depcruise.mjs            # gate (CI + pre-commit)
 *   node scripts/check-depcruise.mjs --update   # rewrite baseline; refuses to grow it
 *
 * Env: DEPCRUISE_BIN — path to the depcruise CLI (default: <repo>/node_modules/.bin/depcruise).
 */
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const baselinePath = join(root, "scripts", "depcruise-baseline.json");
const bin = process.env.DEPCRUISE_BIN ?? join(root, "node_modules", ".bin", "depcruise");
const update = process.argv.includes("--update");

// What Node runs itself gets a cruise of its own: .dependency-cruiser.render-gates.cjs says why.
const CRUISES = [
  [["."], ".dependency-cruiser.cjs"],
  [["tests/render-gates", "playwright", "vite.config.js"], ".dependency-cruiser.render-gates.cjs"],
];

const violations = CRUISES.flatMap(([dirs, config]) => {
  let stdout;
  try {
    stdout = execFileSync(bin, [...dirs, "--config", config, "--output-type", "json"], {
      cwd: root,
      encoding: "utf8",
      maxBuffer: 256 * 1024 * 1024,
    });
  } catch (err) {
    // The json reporter exits 0 even with violations, so a throw means depcruise itself broke.
    process.stderr.write(String(err.stderr ?? err.message ?? err) + "\n");
    console.error("check-depcruise: could not run depcruise (pnpm install? DEPCRUISE_BIN?)");
    process.exit(1);
  }
  return JSON.parse(stdout).summary.violations;
});

const current = [
  ...new Set(violations.map((v) => `${v.rule.name}: ${v.from} -> ${v.to}`)),
].sort();

const baseline = existsSync(baselinePath)
  ? JSON.parse(readFileSync(baselinePath, "utf8")).violations
  : null;

if (update) {
  const grown = baseline ? current.filter((v) => !baseline.includes(v)) : [];
  if (grown.length > 0) {
    console.error("check-depcruise: REFUSING to grow the baseline (shrink-only). Fix these:");
    for (const v of grown) console.error("  " + v);
    process.exit(1);
  }
  writeFileSync(
    baselinePath,
    JSON.stringify(
      {
        "//": "Known frontend dependency violations (shrink-only; the todo list for the frontend restructure). Maintained ONLY via check-depcruise.mjs --update.",
        violations: current,
      },
      null,
      2,
    ) + "\n",
  );
  console.log(
    baseline
      ? `check-depcruise: baseline shrunk ${baseline.length} -> ${current.length}`
      : `check-depcruise: baseline bootstrapped with ${current.length} entries`,
  );
  process.exit(0);
}

const known = new Set(baseline ?? []);
const fresh = current.filter((v) => !known.has(v));
const stale = (baseline ?? []).filter((v) => !current.includes(v));

if (fresh.length > 0) {
  console.error(`check-depcruise: ${fresh.length} NEW dependency violation(s) — fix the import(s), do not baseline new code:`);
  for (const v of fresh) console.error("  " + v);
}
if (stale.length > 0) {
  console.error(`check-depcruise: ${stale.length} STALE baseline entr(y/ies) — debt was paid; shrink with: node scripts/check-depcruise.mjs --update`);
  for (const v of stale) console.error("  " + v);
}
if (fresh.length > 0 || stale.length > 0) process.exit(1);

console.log(`check-depcruise: OK — 0 new, 0 stale, ${current.length} baselined (restructure debt)`);
