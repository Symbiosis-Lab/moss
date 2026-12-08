import { describe, test, expect } from "vitest";
import { readFileSync, readdirSync } from "node:fs";
import { resolve, join } from "node:path";

// The desktop half of moss-ui's moss-events guard, which walks only the
// package. A raw PublishVerdict subscription bypasses subscribePublishVerdict's
// folder/target filter, and a variable kind hides one from this scan; the one
// allowed caller lives in the package, so no desktop file is exempt.
const APP = resolve(__dirname, "..");

const DIRECT = [
  /onMossEvent\(\s*["']PublishVerdict["']/,
  /\bonMossEvent\s+as\s+\w+\b[\s\S]*\(\s*["']PublishVerdict["']/,
];
const RAW_CHANNEL = /\blisten\(\s*["']moss-event["']/;
const HAND_KIND_CHECK = /\.kind\s*===\s*["']PublishVerdict["']/;
const NON_LITERAL_KIND = /\bonMossEvent\(\s*[^"'\s).]/;

function walk(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "node_modules" || entry.name === "__tests__") continue;
    const full = join(dir, entry.name);
    if (entry.isDirectory()) walk(full, out);
    else if (entry.name.endsWith(".ts") && !entry.name.endsWith(".test.ts")) out.push(full);
  }
  return out;
}

const sources = walk(APP).map((file) => ({ file, text: readFileSync(file, "utf8") }));

describe("the desktop reaches PublishVerdict only through subscribePublishVerdict", () => {
  test("no desktop file subscribes to PublishVerdict directly", () => {
    const offenders = sources
      .filter(({ text }) => DIRECT.some((p) => p.test(text)) || (RAW_CHANNEL.test(text) && HAND_KIND_CHECK.test(text)))
      .map(({ file }) => file);
    expect(offenders).toEqual([]);
  });

  test("every desktop onMossEvent call names its kind literally", () => {
    expect(sources.filter(({ text }) => NON_LITERAL_KIND.test(text)).map(({ file }) => file)).toEqual([]);
  });
});
