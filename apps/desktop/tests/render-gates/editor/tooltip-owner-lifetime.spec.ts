import { test, expect } from '../../support/browser-test';
import { animationsDone } from '../../../../../tests/support/settled';
import { mountQuietChrome } from './harness/mount-quiet-chrome';

/**
 * RENDER GATE: a tooltip closes with the surface it was opened from.
 * Typing fades the editor's
 * chrome to opacity 0 with pointer-events none; a resting pointer then fires no
 * mouseout, and a removed trigger fires none either, so only a tooltip that
 * watches its trigger goes with it.
 *
 *   npx playwright test --config=playwright/quiet-chrome.config.ts
 */

type Page = import('@playwright/test').Page;
const tooltip = (page: Page) => page.locator('.moss-tooltip');

/** The bar settles under the caret after mount; hovering before then lands on the editor. */
async function hoverBarButton(page: Page) {
  await page.evaluate(() => new Promise<void>((done) => {
    let last = '', still = 0;
    const tick = () => {
      const r = document.querySelector('.insert-bar [data-tooltip]')!.getBoundingClientRect();
      const now = `${r.x},${r.y}`;
      still = now === last ? still + 1 : 0; last = now;
      if (still >= 10) done(); else requestAnimationFrame(tick);
    };
    tick();
  }));
  await page.hover('.insert-bar [data-tooltip]');
  await expect(tooltip(page)).toHaveClass(/visible/);
}

test('a tooltip on the bottom bar goes when typing fades the bar', async ({ page }) => {
  await mountQuietChrome(page);
  await hoverBarButton(page);
  await page.evaluate(() => (window as any).__quietChrome.view.focus());
  await page.keyboard.type('abc');
  await animationsDone(page.locator('.editor-band'));
  await expect(page.locator('.editor-band')).toHaveCSS('opacity', '0');
  await expect(tooltip(page)).not.toHaveClass(/visible/, { timeout: 500 });
});

test('a tooltip goes when its bar is removed under a resting pointer', async ({ page }) => {
  await mountQuietChrome(page);
  await hoverBarButton(page);
  await page.evaluate(() => document.querySelector('.insert-bar')!.remove());
  await expect(tooltip(page)).not.toHaveClass(/visible/, { timeout: 500 });
});
