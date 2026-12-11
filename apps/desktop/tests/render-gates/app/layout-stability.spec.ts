import { test, expect, type Page } from '../../support/browser-test';
import { watchLayout, expectStill, itemAt, type Stability } from './harness/stability';

/**
 * The layout-stability watch, proved on lists built to break it, so the watch keeps a red case of
 * its own once every real surface is fixed. Each button names one way a list can betray the
 * pointer; pressing it updates the status line when the change is done.
 *
 *   npx playwright test -c playwright/layout-stability.config.ts
 */

const LIST = `
<ul id="list" style="display:flex;gap:8px;list-style:none;padding:0">
  ${['a', 'b', 'c', 'd'].map((k) => `<li data-k="${k}"><button style="width:80px;height:40px">${k}</button></li>`).join('')}
</ul>
<p id="status" role="status">idle</p>
<script>
  const list = document.getElementById('list');
  const done = () => (document.getElementById('status').textContent = 'done');
  const item = (k) => list.querySelector('[data-k="' + k + '"]');
  window.act = {
    inPlace: () => { item('c').querySelector('button').textContent = 'c ✓'; done(); },
    resort: () => { list.prepend(item('c')); done(); },
    redraw: () => { list.innerHTML = list.innerHTML; done(); },
    // The catalog's shape: the outcome shows, a held pose, then the re-sort.
    resortAfterHold: () => setTimeout(() => { list.prepend(item('c')); done(); }, 900),
    removeLast: () => { item('d').remove(); done(); },
    remove: () => { item('b').remove(); done(); },
    never: () => {},
  };
</script>`;

async function press(page: Page, act: string): Promise<{ s: Stability; under: string | null }> {
  await page.setContent(LIST);
  const c = page.locator('[data-k="c"] button');
  const b = (await c.boundingBox())!;
  const at = { x: b.x + b.width / 2, y: b.y + b.height / 2 };
  await c.focus();
  const watch = await watchLayout(page, { items: '[data-k]', key: 'data-k' });
  await page.evaluate((a) => (window as unknown as { act: Record<string, () => void> }).act[a](), act);
  const s = await watch.settle({ until: async () => (await page.locator('#status').textContent()) === 'done', timeoutMs: 3000 });
  return { s, under: await itemAt(page, at, '[data-k]', 'data-k') };
}

test('an item updated in place passes', async ({ page }) => {
  const { s, under } = await press(page, 'inPlace');
  expectStill(s, { resizes: ['c'] });
  expect(under).toBe('c');
});

for (const [act, why] of [
  ['resort', 'items that moved'],
  ['resortAfterHold', 'items that moved'],
  ['redraw', 'drawn again'],
  ['removeLast', 'vanished'],
] as const) test(`a list that does "${act}" fails, naming "${why}"`, async ({ page }) => {
  const { s } = await press(page, act);
  expect(() => expectStill(s, { resizes: ['c'] })).toThrow(why);
});

test('a re-sort leaves another item under the pressed point', async ({ page }) => {
  expect((await press(page, 'resort')).under).not.toBe('c');
});

test('a redraw is caught by focus too: it leaves the item it was on', async ({ page }) => {
  const { s } = await press(page, 'redraw');
  expect(s.focus).toEqual({ before: 'c', after: null });
});

// A removed row keeps its place in its removed state until the pointer leaves, so the next row's
// control never slides under a pointer that is still there.
test('a removal the change declares is allowed, and the items after it may not close the gap', async ({ page }) => {
  const { s } = await press(page, 'remove');
  expect(() => expectStill(s, { vanishes: ['b'] })).toThrow('items that moved');
});

test('focus on a removed item has to land where the test says', async ({ page }) => {
  await page.setContent(LIST);
  await page.locator('[data-k="d"] button').focus();
  const watch = await watchLayout(page, { items: '[data-k]', key: 'data-k' });
  await page.evaluate(() => (window as unknown as { act: Record<string, () => void> }).act.removeLast());
  const s = await watch.settle({ until: async () => (await page.locator('#status').textContent()) === 'done' });
  expect(() => expectStill(s, { vanishes: ['d'] })).toThrow('focusTo');
  expect(() => expectStill(s, { vanishes: ['d'], focusTo: 'c' })).toThrow('focus did not move');
});

test('a done signal that never holds fails the watch instead of passing it', async ({ page }) => {
  await expect(press(page, 'never')).rejects.toThrow('done signal never held');
});
