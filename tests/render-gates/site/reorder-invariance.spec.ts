/**
 * Moving a section keeps every block's look, under moss's own stylesheets.
 * The page title above an opening band is the named exception: it hides
 * while the band is the first block, so moving the band changes it.
 */
import { test, expect } from '../../support/browser-test';
import { reorderDiffs } from '../helpers/reorder-probe';

for (const width of [1280, 820, 375]) {
  test(`moving a section changes no block's look at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/blocks/');
    expect(await reorderDiffs(page)).toEqual([]);
  });
}

test("moving a footer block changes no block's look", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto('/blocks/');
  expect(await reorderDiffs(page, 'footer.container')).toEqual([]);
});

test('the title above an opening band shows once the band moves', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto('/band/');
  const title = (await reorderDiffs(page)).filter((d) => d.block.startsWith('h1 "Band"') && d.moved.endsWith('last'));
  expect(title.map((d) => d.property)).toContain('position');
});
