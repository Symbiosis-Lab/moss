import { test, expect } from '../../support/browser-test';
import { animationsDone } from '../../../../../tests/support/settled';
import { mountQuietChrome } from './harness/mount-quiet-chrome';

/**
 * RENDER GATE — quiet chrome.
 * Typing fades the editor band, path bar and file tree to opacity 0 without
 * moving any rect; pointer movement restores them; reduced motion is instant.
 *
 *   npx playwright test --config=playwright/quiet-chrome.config.ts
 */

const rects = (page: import('@playwright/test').Page) =>
  page.evaluate(() => {
    const r = (sel: string) => document.querySelector(sel)!.getBoundingClientRect();
    return { band: r('.editor-band'), bc: r('.nav-bc-strip'), tree: r('.nav-body') };
  });

test('typing fades all three containers to opacity 0 without moving their rects', async ({ page }) => {
  await mountQuietChrome(page);
  const before = await rects(page);
  await expect(page.locator('.editor-band')).toHaveCSS('opacity', '1');
  await page.evaluate(() => {
    (window as any).__quietChrome.view.dispatch({
      changes: { from: 0, insert: 'a' },
      userEvent: 'input.type',
    });
  });
  await animationsDone(page.locator('.editor-band'));
  await expect(page.locator('.editor-band')).toHaveCSS('opacity', '0');
  await expect(page.locator('.nav-bc-strip')).toHaveCSS('opacity', '0');
  await expect(page.locator('.nav-body')).toHaveCSS('opacity', '0');
  const after = await rects(page);
  expect(after.band).toEqual(before.band);
  expect(after.bc).toEqual(before.bc);
  expect(after.tree).toEqual(before.tree);
});

test('pointer movement restores the chrome', async ({ page }) => {
  await mountQuietChrome(page);
  await page.evaluate(() => {
    (window as any).__quietChrome.view.dispatch({
      changes: { from: 0, insert: 'a' },
      userEvent: 'input.type',
    });
  });
  await animationsDone(page.locator('.editor-band'));
  await expect(page.locator('.editor-band')).toHaveCSS('opacity', '0');
  await page.mouse.move(200, 200);
  await animationsDone(page.locator('.editor-band'));
  await expect(page.locator('.editor-band')).toHaveCSS('opacity', '1');
});

test('reduced motion fades instantly', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await mountQuietChrome(page);
  await page.evaluate(() => {
    (window as any).__quietChrome.view.dispatch({
      changes: { from: 0, insert: 'a' },
      userEvent: 'input.type',
    });
  });
  await expect(page.locator('.editor-band')).toHaveCSS('transition-duration', '0s');
});
