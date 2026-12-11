/**
 * The page-open guard (tests/support/browser-test.ts) with stalls injected:
 * the worker's first browser opens no page at all, so it must be relaunched;
 * then a test's own page stalls once, so it is tried again in the same context.
 * Last, a browser that has loaded its budget of pages (two, here) is closed
 * and replaced before the next test.
 */
import { test, expect, injectStalls, wedgeNextBrowser, type Browser } from '../../support/browser-test';

test.describe.configure({ mode: 'serial' });
// Two navigations fill a browser, so every test after the first pair meets a relaunch.
test.use({ relaunchAfter: 2 });

test.beforeAll(() => wedgeNextBrowser());

test('a browser that opens no page is relaunched', async ({ page }) => {
  await page.setContent('<p>opened</p>');
  await expect(page.locator('p')).toHaveText('opened');
  injectStalls(1);
});

test('a page that stalls once is opened on the second try', async ({ page }) => {
  await page.setContent('<p>opened</p>');
  await expect(page.locator('p')).toHaveText('opened');
});

let first: Browser;
let relaunchesBefore: number;

test('a browser that has loaded its budget of pages is closed and replaced before the next test', async ({ page, holder }) => {
  first = holder.browser;
  relaunchesBefore = holder.relaunches;
  await page.goto('data:text/html,<p>one</p>');
  await page.goto('data:text/html,<p>two</p>');
  expect(holder.relaunches).toBe(relaunchesBefore);
});

test('the next page opens in the new browser, and the old one is closed', async ({ page, holder }) => {
  expect(holder.relaunches).toBe(relaunchesBefore + 1);
  expect(holder.browser).not.toBe(first);
  expect(first.isConnected()).toBe(false);
  await page.goto('data:text/html,<p>three</p>');
  await expect(page.locator('p')).toHaveText('three');
});

// A spec that opens contexts only through `holder` meets the relaunch too.
let firstOfHolderOnly: Browser;
let relaunchesBeforeHolderOnly: number;

test('a spec that uses only the holder fills its browser', async ({ holder }) => {
  firstOfHolderOnly = holder.browser;
  relaunchesBeforeHolderOnly = holder.relaunches;
  const context = await holder.newContext();
  const page = await context.newPage();
  await page.goto('data:text/html,<p>one</p>');
  await page.goto('data:text/html,<p>two</p>');
  await context.close();
});

test('and the next one, which asks for no page or context, gets a new browser', async ({ holder }) => {
  expect(holder.relaunches).toBe(relaunchesBeforeHolderOnly + 1);
  expect(firstOfHolderOnly.isConnected()).toBe(false);
});

// A relaunched browser's contexts still carry the project's `use` options:
// the runner fills them into every newContext, so holder adds none of its own.
test.describe('a context in a relaunched browser', () => {
  test.use({ deviceScaleFactor: 2, locale: 'fr-FR', baseURL: 'http://gate.invalid/' });

  for (const via of ['context', 'holder'] as const) {
    test(`gets the project's options through ${via}`, async ({ holder, context }) => {
      expect(holder.relaunches).toBeGreaterThan(0);
      const ctx = via === 'holder' ? await holder.newContext() : context;
      await ctx.route('**/*', (route) => route.fulfill({ contentType: 'text/html', body: '<p>here</p>' }));
      const page = await ctx.newPage();
      await page.goto('/relative');
      expect(page.url()).toBe('http://gate.invalid/relative');
      expect(await page.evaluate(() => [window.devicePixelRatio, navigator.language])).toEqual([2, 'fr-FR']);
      if (via === 'holder') await ctx.close();
    });
  }
});
