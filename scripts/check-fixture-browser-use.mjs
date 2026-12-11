#!/usr/bin/env node
// A render-gate spec never calls `browser.newContext(` or `browser.newPage(`.
// The shared fixture (tests/support/browser-test.ts) replaces the worker's
// browser once it has loaded about 100 pages, so a `browser` held by a spec can
// be a closed one, and a context opened that way is not counted toward the
// replacement. Specs call `holder.newContext(options)` instead.
//
//   node scripts/check-fixture-browser-use.mjs [root]
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const DIRS = ["tests/render-gates", "apps/desktop/tests/render-gates"];
const DIRECT = /\bbrowser\.(newContext|newPage)\s*\(/;

function* tsFiles(dir) {
  let entries;
  try { entries = readdirSync(dir, { withFileTypes: true }); } catch { return; }
  for (const e of entries) {
    const p = join(dir, e.name);
    if (e.isDirectory()) yield* tsFiles(p);
    else if (e.name.endsWith(".ts")) yield p;
  }
}

export function check(root) {
  const hits = [];
  for (const dir of DIRS) {
    for (const file of tsFiles(join(root, dir))) {
      readFileSync(file, "utf8").split("\n").forEach((text, i) => {
        if (DIRECT.test(text)) hits.push(`${relative(root, file)}:${i + 1}: ${text.trim()}`);
      });
    }
  }
  return hits;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const root = process.argv[2] ?? join(fileURLToPath(import.meta.url), "..", "..");
  const hits = check(root);
  if (hits.length) {
    console.error(hits.join("\n"));
    console.error(`\n${hits.length} direct browser.newContext/newPage call(s). Use holder.newContext(options) from tests/support/browser-test.ts.`);
    process.exit(1);
  }
}
