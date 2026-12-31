/**
 * Moving a section keeps every block's look, under moss's own stylesheets.
 * The page title above an opening band is the named exception: it hides
 * while the band is the first block, so moving the band changes it. In a
 * footer, moss's mark joins the line of the block before it, so a move that
 * changes that block changes the two blocks and the mark.
 */
import type { Page } from '@playwright/test';
import { test, expect } from '../../support/browser-test';
import { reorderDiffs } from '../helpers/reorder-probe';

for (const width of [1280, 820, 375]) {
  test(`moving a section changes no block's look at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/blocks/');
    expect(await reorderDiffs(page)).toEqual([]);
  });
}

// The fixture's footer is one paragraph; a second gives a move something to change.
async function footerOfTwo(page: Page) {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto('/blocks/');
  await page.evaluate(() => {
    const p = document.createElement('p');
    p.textContent = 'A second footer paragraph.';
    document.querySelector('footer.container > p')!.before(p);
  });
  return reorderDiffs(page, 'footer.container');
}

test("moving a footer block changes no block's look but the mark's line", async ({ page }) => {
  expect((await footerOfTwo(page)).filter((d) => !d.join)).toEqual([]);
});

test('the mark leaves the paragraph moved away and joins the new last one', async ({ page }) => {
  const away = (await footerOfTwo(page)).filter((d) => d.moved.startsWith('Written by') && d.moved.endsWith(' first'));
  expect(away.some((d) => d.join === 'left' && d.block.startsWith('p "Written by'))).toBe(true);
  expect(away.some((d) => d.join === 'joined' && d.block.startsWith('p "A second footer paragraph.'))).toBe(true);
});

test('the title above an opening band shows once the band moves', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto('/band/');
  const title = (await reorderDiffs(page)).filter((d) => d.block.startsWith('h1 "Band"') && d.moved.endsWith('last'));
  expect(title.map((d) => d.property)).toContain('position');
});
