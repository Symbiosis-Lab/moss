import { test, expect } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';

/**
 * RENDER GATE: a margin tile shows its picture in the first screenful with no
 * further editor update (no caret move, scroll or typing), on a fresh mount
 * and after the page is switched away from and back.
 *
 * Contract: the probe looks for new tiles after CodeMirror has drawn the
 * transaction that brings them in, so a tile on screen is asked for once and
 * shows its picture; a plugin's own update runs before that drawing and sees
 * only the previous one.
 *
 *   npx playwright test --config=playwright/hung-markers.config.ts margin-tiles
 */

const pictures = (prefix: string) => [1, 2, 3, 4, 5].map((n) => `${prefix}${n}.png`);
const docOf = (names: string[]) => names.map((n, i) => `Line ${i}\n\n![[${n}]]\n`).join('\n');

test.describe('margin tile pictures', () => {
  test('the first screenful shows its pictures without any editor update, asking only for them', async ({ page }) => {
    const asked: string[] = [];
    page.on('request', (r) => { const p = new URL(r.url()).pathname; if (p.startsWith('/__moss/source/')) asked.push(p); });
    await mountCaretMotion(page, docOf(pictures('a')));
    await expect.poll(() => page.locator('.cm-tile[data-tile-img]').count(), { timeout: 5000 }).toBe(5);
    for (const box of await page.locator('.cm-tile').evaluateAll((els) => els.map((e) => e.getBoundingClientRect().toJSON()))) {
      expect(Math.round(box.width)).toBe(24);
      expect(Math.round(box.height)).toBe(24);
    }
    // The harness serves no cache headers, so chromium fetches a loaded picture once more for the tile's background.
    expect([...new Set(asked)].sort()).toEqual(pictures('a').map((n) => '/__moss/source/' + n));
    expect(asked.length).toBeLessThanOrEqual(2 * 5);
  });

  test('another page, and back, shows its pictures without any editor update', async ({ page }) => {
    await mountCaretMotion(page, docOf(pictures('a')));
    await expect.poll(() => page.locator('.cm-tile[data-tile-img]').count(), { timeout: 5000 }).toBe(5);
    for (const doc of [docOf(pictures('b')), docOf(pictures('a'))]) {
      await page.evaluate((d) => { window.__editor.destroy(); window.mountEditor(d); }, doc);
      await expect.poll(() => page.locator('.cm-tile[data-tile-img]').count(), { timeout: 5000 }).toBe(5);
    }
  });
});
