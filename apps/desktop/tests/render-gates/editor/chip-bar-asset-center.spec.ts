/**
 * Vertical-centering regression guard for the frontmatter chip-bar asset
 * thumbnail.
 *
 * THE INVARIANT
 * ─────────────
 * The asset widget (`.chip-bar-asset`, an inline-flex box) sits as inline
 * content inside `.chip-value` (an inline-block). With the default
 * `vertical-align: baseline`, the 28px thumbnail's bottom aligns to the text
 * baseline, and the `line-height: 20px` inherited from `.chip` reserves the
 * font's descender space *below* the thumbnail — pushing it ~3.5px above the
 * chip's vertical center (its top even pokes above the chip's top edge). The
 * image's own artwork is irrelevant: a
 * plain swatch reproduces it. `.chip-bar-asset { vertical-align:
 * middle }` centers the inline box in the line.
 *
 * WHAT IS CHECKED
 * ───────────────
 * The `img.asset-thumb` vertical center equals the `.chip` vertical center
 * (within 1px), with symmetric top/bottom clearance. jsdom can't model line
 * boxes, so this runs in a real engine — Chromium AND WebKit (moss ships on
 * WKWebView).
 *
 * Run via: pnpm run test:chip-bar-layout
 * Config:  playwright/chip-bar.config.ts  (Chromium + WebKit)
 */
import { test, expect } from '../../support/browser-test';

const URL = '/playwright/fixtures/chip-bar-asset/live-css.html';

test('asset thumbnail is vertically centered in the chip', async ({ page }) => {
  await page.goto(URL);
  await page.waitForSelector('#asset-chip .asset-thumb');
  // Wait for the data-URI image to finish loading so its box has real height.
  await page.evaluate(() => {
    const img = document.querySelector('#asset-chip .asset-thumb') as HTMLImageElement;
    return img.complete ? null : new Promise(r => { img.onload = r; img.onerror = r; });
  });

  const m = await page.evaluate(() => {
    const chip = document.getElementById('asset-chip')!;
    const img = chip.querySelector('.asset-thumb') as HTMLElement;
    const cr = chip.getBoundingClientRect();
    const ir = img.getBoundingClientRect();
    return {
      chipCenter: cr.top + cr.height / 2,
      imgCenter: ir.top + ir.height / 2,
      imgHeight: ir.height,
      topClear: ir.top - cr.top,
      bottomClear: cr.bottom - ir.bottom,
    };
  });

  // Sanity: the thumbnail actually rendered at ~28px (not collapsed).
  expect(m.imgHeight).toBeGreaterThan(20);

  // Core invariant: image center == chip center (the bug offsets it ~3.5px up).
  expect(Math.abs(m.imgCenter - m.chipCenter)).toBeLessThanOrEqual(1.0);

  // And the clearance is symmetric — no descender gap below / poke-out above.
  expect(Math.abs(m.topClear - m.bottomClear)).toBeLessThanOrEqual(1.0);
  expect(m.topClear).toBeGreaterThanOrEqual(0); // thumbnail never pokes above the chip top
});
