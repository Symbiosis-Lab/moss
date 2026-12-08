import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { UI_STRINGS } from "@symbiosis-lab/moss-ui/ui/i18n/ui-strings";

const ROOT = resolve(__dirname, "../..");
const PAGES = [
  "app/index.html",
  "node_modules/@symbiosis-lab/moss-ui/src/browser/shell.html",
];

/** `t()` falls back to the key, so a stale key in markup is shown to the reader and no compiler sees it. */
describe.each(PAGES)("data-i18n keys in %s", (page) => {
  const html = readFileSync(resolve(ROOT, page), "utf8");
  const keys = [...html.matchAll(/data-i18n(?:-[a-z]+)?="([^"]+)"/g)].map((m) => m[1]);

  it("names at least one key", () => {
    expect(keys.length).toBeGreaterThan(0);
  });

  it.each([...new Set(keys)])("%s is in the string table", (key) => {
    expect(UI_STRINGS.en).toHaveProperty([key]);
  });
});

/** An icon button shows no words, so hovering it must name what it does, in the reader's language. */
describe("icon buttons in app/index.html", () => {
  const html = readFileSync(resolve(ROOT, "app/index.html"), "utf8");
  const buttons = [...html.matchAll(/<button\b[^>]*\bmoss-icon-button\b[^>]*>/g)].map((m) => m[0]);

  it("finds the toolbar's icon buttons", () => {
    expect(buttons.some((b) => b.includes("moss-device-toggle"))).toBe(true);
  });

  it.each(buttons.map((b) => [b.match(/data-i18n-aria="([^"]+)"/)?.[1] ?? b, b]))(
    "%s has a translated tooltip",
    (_, button) => {
      expect(button).toMatch(/\bdata-tooltip="[^"]+"/);
      expect(button.match(/data-i18n-tooltip="([^"]+)"/)?.[1]).toBe(button.match(/data-i18n-aria="([^"]+)"/)?.[1]);
    },
  );
});
