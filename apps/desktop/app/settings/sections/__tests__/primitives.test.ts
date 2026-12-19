/**
 * primitives.test.ts
 *
 * Structural tests for design-system primitives that are verified by reading
 * the CSS source directly (jsdom does not compute CSS custom properties, so
 * getComputedStyle is not reliable for token-based values). Mirrors the
 * approach used by @symbiosis-lab/moss-ui/ui/styles/__tests__/pill-primitives.test.ts.
 */

import { packageDir } from "../../../../../../scripts/asset-aliases.mjs";
import { describe, it, expect } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


const css = fs.readFileSync(
  UI + "/styles/shared/primitives.css",
  'utf-8',
);

/**
 * Extract the body of the FIRST CSS rule matching `selector`.
 * Selector is matched literally (special chars escaped for the regex).
 */
function rule(selector: string): string {
  const escaped = selector.replace(/[-/.*+?^$()|[\]{}\\]/g, '\\$&');
  const re = new RegExp(`${escaped}\\s*\\{([^}]*)\\}`);
  const match = css.match(re);
  if (!match) throw new Error(`No CSS rule found for "${selector}"`);
  return match[1];
}

describe('primitives — .moss-link default underline', () => {
  it('.moss-link has text-decoration: underline (not none)', () => {
    const body = rule('.moss-link');
    expect(body).toMatch(/text-decoration\s*:\s*underline/);
    expect(body).not.toMatch(/text-decoration\s*:\s*none/);
  });
});

describe('primitives — .moss-field--inline gap', () => {
  it('.moss-field--inline has a non-zero gap token', () => {
    const body = rule('.moss-field--inline');
    // Should reference a spacing token (var(--moss-space-...)) or an explicit positive value
    expect(body).toMatch(/gap\s*:\s*(var\(--moss-space-[^)]+\)|\d+(\.\d+)?(px|rem|em))/);
  });
});

describe('primitives — .moss-field-caption top margin', () => {
  it('.moss-field-caption has a positive margin-top', () => {
    const body = rule('.moss-field-caption');
    // Accepts token form var(--moss-space-...) or explicit positive value
    expect(body).toMatch(/margin-top\s*:\s*(var\(--moss-space-[^)]+\)|\d+(\.\d+)?(px|rem|em))/);
  });
});
