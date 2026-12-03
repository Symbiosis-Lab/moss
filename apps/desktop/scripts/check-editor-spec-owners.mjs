#!/usr/bin/env node
/**
 * Every spec under tests/render-gates/editor/ is selected by exactly one
 * Playwright config. The configs there select by hand-kept `testMatch` lists,
 * so a new spec that none lists never runs and nothing says so, and one that
 * two list runs twice. Reads each config's `testMatch` regex literal; a config
 * there without one selects the whole folder. Run by `render-gates.sh --check`.
 */
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const specDir = "tests/render-gates/editor";

const configs = readdirSync(join(root, "playwright"))
  .filter((f) => f.endsWith(".config.ts") && !f.startsWith("vite."))
  .map((f) => ({ name: f, text: readFileSync(join(root, "playwright", f), "utf8") }))
  .filter(({ text }) => /testDir:\s*['"]\.\.\/tests\/render-gates\/editor['"]/.test(text))
  .map(({ name, text }) => {
    const literal = /testMatch:\s*(\/.+\/[a-z]*),/.exec(text)?.[1];
    return { name, match: literal ? new Function(`return ${literal}`)() : /\.spec\.ts$/ };
  });

let failed = false;
for (const spec of readdirSync(join(root, specDir)).filter((f) => f.endsWith(".spec.ts"))) {
  const owners = configs.filter(({ match }) => match.test(`${root}/${specDir}/${spec}`)).map((c) => c.name);
  if (owners.length !== 1) {
    failed = true;
    console.error(`check: ${specDir}/${spec} is selected by ${owners.length} configs${owners.length ? ` (${owners.join(", ")})` : ""}; it needs exactly one`);
  }
}
if (failed) process.exit(1);
console.log(`check: every spec under ${specDir} is selected by exactly one config`);
