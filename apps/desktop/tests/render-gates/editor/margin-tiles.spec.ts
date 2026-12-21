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

  test('a picture line drawn just below the edge shows its picture when one scroll brings it in', async ({ page }) => {
    const text = Array.from({ length: 12 }, (_, i) => `Line ${i}\n`).join('\n');
    await mountCaretMotion(page, `${text}\n${docOf(['a1.png'])}`);
    const scroller = page.locator('.cm-scroller');
    const tile = page.locator('.cm-tile');
    // The setup: the references have answered, so the tile is drawn and knows its picture, and it stands just below the visible edge, unasked for.
    await expect(tile).toHaveAttribute('data-thumb', /a1\.png$/);
    const drawn = () => page.locator('.cm-line').allTextContents();
    const before = { lines: await drawn(), tileTop: (await tile.boundingBox())!.y, edge: (await scroller.boundingBox())!.y + (await scroller.evaluate((el) => el.clientHeight)) };
    expect(before.tileTop, 'the tile is below the visible edge').toBeGreaterThan(before.edge);
    expect(before.tileTop - before.edge, 'and only just').toBeLessThan(150);
    await expect(tile).not.toHaveAttribute('data-tile-img');
    await page.waitForTimeout(500);
    await expect(tile).not.toHaveAttribute('data-tile-img');
    // One scroll, small enough to draw no new line.
    await scroller.evaluate((el, by) => { el.scrollTop = by; }, before.tileTop - before.edge + 60);
    expect(await drawn(), 'the scroll drew no line').toEqual(before.lines);
    await expect(tile).toHaveAttribute('data-tile-img', '');
  });
});
