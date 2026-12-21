/**
 * Tests for warm dark mode palette — CSS custom property values.
 *
 * The dark palette targets ~6.5-7.5:1 contrast (warm parchment-on-umber)
 * instead of the harsh 10:1 white-on-black that causes halation on CJK text.
 *
 * Token *definitions* are no longer in site.css — they are
 * emitted at build time from crates/moss-core/src/contract/tokens.json via
 * blocking.rs. This test now reads dark values directly from tokens.json.
 */

import { describe, test, expect } from "vitest";
import * as fs from "fs";
import * as path from "path";
import { crateDir } from "../../../../scripts/asset-aliases.mjs";

// --- token.json reader ---

const tokensJsonRaw = fs.readFileSync(
  path.join(crateDir("moss-core"), "src/contract/tokens.json"),
  "utf-8"
);
const tokensJson = JSON.parse(tokensJsonRaw);

function getTokenDarkValue(name: string): string | null {
  for (const groupKey of Object.keys(tokensJson)) {
    if (groupKey.startsWith("$")) continue;
    const group = tokensJson[groupKey];
    if (group[name]) {
      const v = group[name]["$value"];
      if (typeof v === "object" && v !== null && "dark" in v) {
        return v["dark"];
      }
    }
  }
  return null;
}

function getTokenLightValue(name: string): string | null {
  for (const groupKey of Object.keys(tokensJson)) {
    if (groupKey.startsWith("$")) continue;
    const group = tokensJson[groupKey];
    if (group[name]) {
      const v = group[name]["$value"];
      if (typeof v === "string") return v;
      if (typeof v === "object" && v !== null && "light" in v) {
        return v["light"];
      }
    }
  }
  return null;
}

// --- tests ---

describe("Dark mode palette — warm parchment tones", () => {
  // Token dark values read from tokens.json, their source of truth.
  // Plain hex values are tested exactly; color-mix() expressions are tested for the
  // component fragments (can't evaluate color-mix without a browser engine).
  const expectedDarkTokens: Record<string, string> = {
    "moss-color-bg": "#1c1914",
    "moss-color-text": "#d4cbba",
    "moss-color-muted": "#9a9080",
    "moss-color-surface": "#252017",
    // Renamed tokens:
    "moss-color-text-secondary": "#b0a696",   // was moss-text-secondary
    "moss-border-light": "#332e25",
    "moss-border-medium": "#443d32",
    "moss-code-background": "#221f1a",
    "moss-code-border": "#332e25",
    "moss-code-accent-secondary": "#b0a696",
    "moss-code-accent-tertiary": "#9a9080",
    "moss-code-accent-quaternary": "#92857a", // lifted from #887a6e (3.95:1) for WCAG 1.4.3
  };

  describe("tokens.json dark values", () => {
    for (const [token, expected] of Object.entries(expectedDarkTokens)) {
      test(`--${token} dark value is ${expected}`, () => {
        const value = getTokenDarkValue(token);
        expect(value).toBe(expected);
      });
    }

    // moss-color-accent-hover uses color-mix; check it references --moss-color-accent.
    test("--moss-color-accent-hover dark value is a color-mix from --moss-color-accent", () => {
      const dark = getTokenDarkValue("moss-color-accent-hover");
      expect(dark).not.toBeNull();
      expect(dark).toContain("color-mix");
      expect(dark).toContain("var(--moss-color-accent)");
    });

    // moss-code-accent-primary dark value is pinned to a legible green.
    // It was previously color-mix(accent 80%, white), but since
    // --moss-color-accent now carries its own lightened dark value, re-deriving
    // here would double-lighten the syntax green — so it is pinned instead.
    test("--moss-code-accent-primary dark value is a pinned legible green", () => {
      const dark = getTokenDarkValue("moss-code-accent-primary");
      expect(dark).not.toBeNull();
      expect(dark).toBe("#6a9a5a");
    });
  });

  test("light mode --moss-color-text is correct in tokens.json", () => {
    const value = getTokenLightValue("moss-color-text");
    expect(value).toBe("#2c2825");
  });
});
