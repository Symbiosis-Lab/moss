// The embed popover's Cmd-hover peek crossing from the line to the panel. jsdom has no pointer
// travel, so only a browser can say the pointer is never over neither for long enough to close it.
import { expect, test } from '../../support/browser-test';
import type { Page } from '@playwright/test';

const open = (page: Page) => page.locator('.moss-popover').count();

async function peek(page: Page) {
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
  const line = page.locator('.cm-line', { hasText: '![[logo.png]]' });
  const box = (await line.boundingBox())!;
  await page.keyboard.down('Meta');
  await page.mouse.move(box.x + 40, box.y + box.height / 2);
  await page.mouse.move(box.x + 44, box.y + box.height / 2);
  await expect(page.locator('.moss-popover[data-mode="peek"]')).toHaveCount(1);
  await page.keyboard.up('Meta');
  return box;
}

test('a peek takes no focus and stays on its line with Cmd released', async ({ page }) => {
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
  await page.locator('.cm-content').click();
  await peek(page);
  expect(await page.evaluate(() => document.activeElement?.closest('.moss-popover') ?? null)).toBeNull();
  await page.waitForTimeout(600);
  expect(await open(page)).toBe(1);
});

test('crossing from the line to the popover on a slow diagonal never closes it', async ({ page }) => {
  const line = await peek(page);
  const pop = (await page.locator('.moss-popover').boundingBox())!;
  const from = { x: line.x + 10, y: line.y + 2 };
  const to = { x: pop.x + pop.width - 20, y: pop.y + pop.height - 20 };
  const steps = 60;
  for (let i = 1; i <= steps; i++) {
    await page.mouse.move(from.x + ((to.x - from.x) * i) / steps, from.y + ((to.y - from.y) * i) / steps);
    await page.waitForTimeout(25);
    expect(await open(page), `step ${i}`).toBe(1);
  }
  await page.waitForTimeout(600);
  expect(await open(page)).toBe(1);
  await page.mouse.move(pop.x + pop.width + 200, pop.y + pop.height + 100, { steps: 5 });
  await expect(page.locator('.moss-popover')).toHaveCount(0);
});

test('Mod-Shift-y opens the popover of the embed at the caret, and Escape closes it', async ({ page }) => {
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
  await page.locator('.cm-line', { hasText: '![[paper.pdf]]' }).click();
  await page.keyboard.press('ControlOrMeta+Shift+y');
  await expect(page.locator('.moss-popover[data-mode="pinned"]')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(page.locator('.moss-popover')).toHaveCount(0);
  await expect(page.locator('.cm-content')).toBeFocused();
});

test('a page embed shows its own blocks as built, runs nothing, follows no link and redraws after a rebuild', async ({ page }) => {
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
  await page.locator('.cm-line', { hasText: '![[note]]' }).click();
  await page.keyboard.press('ControlOrMeta+Shift+y');
  let windows = 0;
  page.context().on('page', () => windows++);
  const shown = page.frameLocator('.moss-popover-page');
  await expect(shown.locator('body')).toContainText('Embedded note');
  await expect(shown.locator('body')).not.toContainText('Host only');
  expect(await shown.locator('section p').evaluate((el) => getComputedStyle(el).color), "the page's :root and ancestor rules apply").toBe('rgb(1, 2, 3)');
  expect((await page.locator('.moss-popover-page').boundingBox())!.height, 'the frame is as tall as what it shows').toBeGreaterThanOrEqual(120);
  await shown.locator('#run').click();
  await shown.locator('#go').click();
  await shown.locator('#self').click();
  await page.waitForTimeout(500);
  await expect(shown.locator('body'), 'no link was followed').toContainText('Embedded note');
  expect(windows, 'no window opened').toBe(0);
  expect(new URL(page.url()).pathname).toBe('/playwright/fixtures/embed-popover/harness.html');
  expect(await page.evaluate(() => (window as unknown as { __ran?: string }).__ran ?? null), 'no script, handler or javascript: link ran').toBeNull();
  await page.evaluate(() => (window as unknown as { __rebuild(t: string): void }).__rebuild('After the rebuild'));
  await expect(shown.locator('body')).toContainText('After the rebuild');
});
