/**
 * Every `--moss-*` custom property moss reads must be one moss also declares.
 *
 * CSS fails silently here in a way that is very hard to see by eye. If
 * `var(--typo)` names a property nobody declared, and there is no fallback,
 * the *whole declaration* is invalid at computed-value time — the browser
 * throws away `background: color-mix(…)` entirely and paints nothing. No
 * console warning, no red test, no visual error state. Just an element that
 * quietly isn't there.
 *
 * A render gate whose own fixture declares the token cannot catch this.
 *
 * The rule this test enforces: a BARE `var(--moss-x)` — no fallback — must
 * name a property declared in a stylesheet or in the design-token source.
 * `var(--moss-x, <fallback>)` is always fine: that is the documented idiom
 * for a property set at runtime by Rust or by JS (`--moss-cover-color`,
 * `--moss-grid-ratio`, `--moss-page-color`), and the fallback is what makes
 * it safe.
 *
 * Limitation: declarations are pooled repo-wide, not per webview. A property
 * declared only in the app shell (styles/shared/tokens.css) and read only in
 * the editor webview (styles/editor-tokens.css) would pass here and still
 * paint nothing. Catching that needs a real engine — which is what the
 * computed-style assertions in the render gates are for.
 */

import { crateDir, packageDir } from "../../../../scripts/asset-aliases.mjs";
import { describe, test, expect } from "vitest";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, resolve, join, extname, relative } from "node:path";

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


const __dirname = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(__dirname, "..", "..");

/** Trees that ship: the app + editor webviews, the shared UI, the site CSS, the token source. */
const ROOTS = [
  resolve(REPO, "app"),
  resolve(REPO, "design-system"),
  resolve(REPO, "site"),
  UI,
  resolve(REPO, "../../crates/moss-desktop/src/assets"),
  join(crateDir("moss-build"), "src/assets"),
  join(crateDir("moss-core"), "src/contract"),
];
const EXT = new Set([".css", ".ts", ".js", ".html", ".rs", ".json"]);
const SKIP_DIR = new Set(["node_modules", "dist", "target", ".git"]);

/**
 * Files that may USE a token without declaring it, and are not scanned for
 * violations — they still contribute declarations.
 *
 * Tests build their own fixtures and legitimately name properties that only
 * exist inside those fixtures; a test asserting on a token string is not a
 * consumer. Doc comments in Rust show example syntax, not real properties.
 */
const EXEMPT_USE = [
  /__tests__\//,
  /\/tests\//,
  /\.test\.ts$/,
  /\.spec\.ts$/,
  /custom_props\.rs$/, // doc-comment examples (--moss-foo)
];

/**
 * A property whose value is set at runtime on the element itself (by the Rust
 * emitter or by JS), where the rule reading it is gated on the same hook that
 * sets it, can be read bare — the selector is the guarantee. Declare it once
 * per file, naming the property and what sets it:
 *
 *   /* allow:runtime-token --moss-cover-color set inline by grid_cells.rs *​/
 *
 * The exemption then covers every bare read of that property in that file.
 */
const ALLOW_MARKER = /allow:runtime-token\s+(--moss-[a-zA-Z0-9-]+)\s+\S/g;

/**
 * Blank out comment bodies while preserving line numbers, so prose that
 * *names* a dead property (like a note recording a dead-property bug) is not
 * read as a usage of it. Block comments cover CSS and JSDoc; whole-line `//`
 * and ` * ` continuations cover the rest. Trailing `//` is deliberately left
 * alone — stripping it would eat `https://` inside string literals.
 */
function stripComments(src: string): string {
  return src
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "))
    .split("\n")
    .map((line) => (/^\s*(\/\/|\*)/.test(line) ? "" : line))
    .join("\n");
}

function walk(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir)) {
    if (SKIP_DIR.has(entry)) continue;
    const p = join(dir, entry);
    if (statSync(p).isDirectory()) walk(p, out);
    else if (EXT.has(extname(p))) out.push(p);
  }
  return out;
}

const files = ROOTS.flatMap((r) => walk(r));

const declared = new Set<string>();
const bareUsages: { name: string; where: string }[] = [];

for (const file of files) {
  const rel = relative(REPO, file);
  const raw = readFileSync(file, "utf8");
  const src = stripComments(raw);
  const exemptUse = EXEMPT_USE.some((re) => re.test(rel));
  const allowed = new Set([...raw.matchAll(ALLOW_MARKER)].map((m) => m[1]));

  src.split("\n").forEach((line, i) => {
    // A declaration: `--moss-foo: value` — in a stylesheet, an inline style
    // string, or a JS setProperty call.
    for (const m of line.matchAll(/(--moss-[a-zA-Z0-9-]+)\s*:/g)) declared.add(m[1]);

    if (exemptUse) return;
    // A usage: `var(--moss-foo)` bare, or `var(--moss-foo, …)` with a fallback.
    for (const m of line.matchAll(/var\(\s*(--moss-[a-zA-Z0-9-]+)\s*(,)?/g)) {
      if (!m[2] && !allowed.has(m[1])) bareUsages.push({ name: m[1], where: `${rel}:${i + 1}` });
    }
  });
}

// The design-token source is JSON, so its property names never appear in
// `--name:` form. Keys already carry the `moss-` prefix (`"moss-color-bg"`).
const tokensJson = JSON.parse(
  readFileSync(join(crateDir("moss-core"), "src/contract/tokens.json"), "utf8"),
);
(function collect(node: Record<string, unknown>) {
  for (const [key, value] of Object.entries(node)) {
    if (key.startsWith("$")) continue;
    if (value && typeof value === "object") {
      if ("$value" in (value as object)) declared.add(`--${key}`);
      else collect(value as Record<string, unknown>);
    }
  }
})(tokensJson);

describe("CSS custom properties", () => {
  test("scans a plausible amount of source", () => {
    // Guards the walker itself: a broken path would make every other
    // assertion here vacuously pass.
    expect(files.length).toBeGreaterThan(100);
    expect(declared.size).toBeGreaterThan(50);
    expect(bareUsages.length).toBeGreaterThan(100);
  });

  test("no bare var() names an undeclared property", () => {
    const dead = bareUsages.filter((u) => !declared.has(u.name));
    const report = dead.map((u) => `  ${u.where}  var(${u.name})`).join("\n");
    expect(
      dead,
      `Undeclared custom properties read without a fallback — these paint ` +
        `NOTHING, silently:\n${report}\n\n` +
        `Fix the name, declare the property, or give it a fallback if it is ` +
        `set at runtime.`,
    ).toEqual([]);
  });
});
