import { test, expect, type Page } from '../../support/browser-test';
import { mountEditorChrome } from './harness/mount';

/**
 * RENDER GATE — the Browse strip on the asset completion tooltip.
 *
 * moss adds a node to DOM it does not own. `.cm-tooltip-autocomplete` belongs
 * to @codemirror/autocomplete, which has no header API and no contract about
 * what a child of the tooltip may do to it. So every question worth asking
 * here is a layout question about someone else's box:
 *
 *   - does the strip scroll away with the option list (it must not — it is a
 *     header, and a control that scrolls out from under the cursor is worse
 *     than no control),
 *   - does it force the tooltip wider than the rows it sits above,
 *   - is it clipped by the tooltip's own `overflow`,
 *   - and does WebKit place it where Chromium does.
 *
 * None of that is answerable in jsdom: it reports zero rects, implements no
 * scrolling, and has no cascade. WebKit is not optional — moss ships on
 * WKWebView.
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts
 */

const strip = '.cm-asset-browse-strip';
const tooltip = '.cm-tooltip-autocomplete';

async function openCompletion(page: Page): Promise<void> {
  await page.evaluate(() => window.__chrome.openAssetCompletion());
  await expect(page.locator(tooltip)).toBeVisible();
  await expect(page.locator(strip)).toHaveCount(1);
  // CM6 mounts a tooltip off-screen at -9999 and moves it on the next measure
  // pass, so "visible and present in the DOM" is one tick short of "positioned".
  // Reading a rect in that window returns the sentinel, which made the
  // scroll test flake on webkit: it compared -9999 against a real number.
  // Wait for a rect that is actually on the page before measuring anything.
  await page.waitForFunction(
    (sel) => {
      const el = document.querySelector(sel);
      return !!el && el.getBoundingClientRect().top > -1000;
    },
    tooltip,
  );
}

test.beforeEach(async ({ page }) => {
  await mountEditorChrome(page);
  await openCompletion(page);
});

test('the strip sits above the list, inside the tooltip, and is not clipped', async ({ page }) => {
  const g = await page.evaluate(() => {
    const t = document.querySelector('.cm-tooltip-autocomplete')!.getBoundingClientRect();
    const s = document.querySelector('.cm-asset-browse-strip')!.getBoundingClientRect();
    const list = document.querySelector('.cm-tooltip-autocomplete ul')!.getBoundingClientRect();
    return { t, s, list };
  });
  // A real box, not a collapsed one.
  expect(g.s.height).toBeGreaterThan(8);
  expect(g.s.width).toBeGreaterThan(40);
  // Above the list.
  expect(g.s.bottom).toBeLessThanOrEqual(g.list.top + 1);
  // Inside the tooltip on every edge — `overflow` on the tooltip would eat it.
  expect(g.s.top).toBeGreaterThanOrEqual(g.t.top - 1);
  expect(g.s.left).toBeGreaterThanOrEqual(g.t.left - 1);
  expect(g.s.right).toBeLessThanOrEqual(g.t.right + 1);
});

test('the strip does not scroll away when the option list is scrolled', async ({ page }) => {
  const before = await page.evaluate(
    () => document.querySelector('.cm-asset-browse-strip')!.getBoundingClientRect().top,
  );
  const scrolled = await page.evaluate(() => {
    const ul = document.querySelector('.cm-tooltip-autocomplete ul') as HTMLElement;
    ul.scrollTop = ul.scrollHeight;
    return ul.scrollTop;
  });
  // The premise: there really was something to scroll, or this proves nothing.
  expect(scrolled).toBeGreaterThan(20);
  const after = await page.evaluate(
    () => document.querySelector('.cm-asset-browse-strip')!.getBoundingClientRect().top,
  );
  expect(after).toBeCloseTo(before, 0);
});

test('the strip does not widen the tooltip past its rows', async ({ page }) => {
  // The strip carries a word ("Browse files…") that is glyph metrics, so its
  // width differs per engine and per locale. It may never be what decides how
  // wide the completion list is.
  // Asked directly rather than by comparing against a row: take the strip
  // away and see whether the tooltip narrows. If it does, the strip was
  // driving the width. Comparing widths to a row instead only ever measures
  // the two paddings against each other.
  const g = await page.evaluate(() => {
    const t = document.querySelector('.cm-tooltip-autocomplete') as HTMLElement;
    const withStrip = t.getBoundingClientRect().width;
    const strip = document.querySelector('.cm-asset-browse-strip')!;
    strip.remove();
    void t.offsetWidth; // force reflow
    const without = t.getBoundingClientRect().width;
    const btn = { w: 0 };
    return { withStrip, without, btn };
  });
  expect(g.withStrip).toBeCloseTo(g.without, 0);
});

test('the button shows its word, not just a glyph', async ({ page }) => {
  // The rule that put it there: both mounts are floating overlays, where
  // data-tooltip is forbidden, so the label has to be on screen. A gate,
  // not a unit test, because "on screen" means painted and non-zero.
  const label = page.locator(`${strip} .asset-browse-label`);
  await expect(label).toBeVisible();
  const box = await label.boundingBox();
  expect(box!.width).toBeGreaterThan(10);
});
