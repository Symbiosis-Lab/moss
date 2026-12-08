// @vitest-environment node
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { OUT, panelDropSource } from '../../../scripts/build-panel-drop.mjs';

describe('the script Rust draws the panel drop with', () => {
  it('is built from panel-drop-page.ts as it is now (pnpm run build:panel-drop)', () => {
    expect(readFileSync(OUT, 'utf8') === panelDropSource()).toBe(true);
  });
});
