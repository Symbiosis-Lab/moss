// A press on a form's button sends the form once though the page moves under
// the pointer before it is let go: a browser fires no click when press and
// release land on different elements, and a late font or picture above the form
// moves it. A press the person takes back still sends nothing.
import { test, expect, type BrowserContext, type Page } from '../../support/browser-test';
import fs from 'node:fs';
import path from 'node:path';
import { buildScratchSite } from '../../e2e/helpers/scratch-site';
import { PRESS_KEPT_GATE } from '../../e2e/helpers/press-kept-site';

const root = buildScratchSite(PRESS_KEPT_GATE);
const ORIGIN = 'https://workshop.test';
const TYPES: Record<string, string> = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.webp': 'image/webp', '.avif': 'image/avif', '.ttf': 'font/ttf', '.woff2': 'font/woff2' };
const LATE = /\.(png|webp|avif|ttf|woff2)$/;

/** Serves the built site with its pictures and fonts held back until `release`. */
async function serve(context: BrowserContext) {
  let release = () => {};
  const released = new Promise<void>((ok) => { release = ok; });
  const posts: unknown[] = [];
  await context.route('**/*', async (route) => {
    const req = route.request();
    const url = new URL(req.url());
    if (req.method() === 'POST' && url.pathname.endsWith('/subscribe')) {
      posts.push(req.postDataJSON());
      // Long enough that the second of two presses lands while the first is still being sent.
      await new Promise((ok) => setTimeout(ok, 400));
      return route.fulfill({ status: 200, headers: { 'content-type': 'application/json', 'access-control-allow-origin': '*' }, body: '{"subscribed":true,"confirmationSent":true}' });
    }
    if (url.origin !== ORIGIN) return route.abort();
    let file = path.join(root, decodeURIComponent(url.pathname));
    if (url.pathname.endsWith('/')) file = path.join(file, 'index.html');
    if (!fs.existsSync(file)) return route.fulfill({ status: 404, body: '' });
    if (LATE.test(file)) await released;
    return route.fulfill({ status: 200, headers: { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' }, body: fs.readFileSync(file) }).catch(() => {});
  });
  return { posts, release };
}

const button = (page: Page) => page.locator('.moss-subscribe-form button[type=submit]');
const box = async (page: Page) => (await button(page).boundingBox())!;

/** Opens the page, fills the address and brings the button to rest mid-screen; returns its centre. */
async function ready(page: Page) {
  await page.goto(`${ORIGIN}/`, { waitUntil: 'domcontentloaded' });
  await page.locator('.moss-subscribe-form input[type=email]').fill('reader@example.com');
  await button(page).evaluate((b) => b.scrollIntoView({ block: 'center', behavior: 'instant' }));
  const b = await box(page);
  return { x: b.x + b.width / 2, y: b.y + b.height / 2, b };
}

const underPointer = (page: Page, at: { x: number; y: number }) =>
  page.evaluate(({ x, y }) => !!document.elementFromPoint(x, y)?.closest('.moss-subscribe-form button'), at);

for (const [width, height] of [[390, 844], [834, 1112], [1280, 800]]) {
  test.describe(`at ${width}px`, () => {
    test.use({ viewport: { width, height } });

    test('a press held while pictures and fonts arrive sends once', async ({ page, context }) => {
      const { posts, release } = await serve(context);
      const at = await ready(page);
      await page.mouse.move(at.x, at.y);
      await page.mouse.down();
      release();
      await expect.poll(() => underPointer(page, at), { message: 'the page must move the button away, or this test proves nothing' }).toBe(false);
      await page.mouse.up();
      await expect.poll(() => posts.length).toBe(1);
      await page.waitForTimeout(700);
      expect(posts).toHaveLength(1);
    });

    test('a press dragged off the button sends nothing, page moved or not', async ({ page, context }) => {
      const { posts, release } = await serve(context);
      const at = await ready(page);
      const off = { x: at.x, y: at.b.y + at.b.height + 6 };
      await page.mouse.move(at.x, at.y);
      await page.mouse.down();
      await page.mouse.move(off.x, off.y, { steps: 4 });
      await page.mouse.up();
      await page.mouse.move(at.x, at.y);
      await page.mouse.down();
      release();
      await expect.poll(() => underPointer(page, at)).toBe(false);
      await page.mouse.move(off.x, off.y, { steps: 4 });
      await page.mouse.up();
      await page.waitForTimeout(700);
      expect(posts).toHaveLength(0);
    });

    test('a press begun beside the button sends nothing', async ({ page, context }) => {
      const { posts } = await serve(context);
      const at = await ready(page);
      await page.mouse.move(at.x, at.b.y - 6);
      await page.mouse.down();
      await page.mouse.move(at.x, at.y, { steps: 4 });
      await page.mouse.up();
      await page.waitForTimeout(700);
      expect(posts).toHaveLength(0);
    });

    test('a double press sends once, page moved or not', async ({ page, context }) => {
      const { posts, release } = await serve(context);
      const at = await ready(page);
      await page.mouse.move(at.x, at.y);
      await page.mouse.down();
      release();
      await expect.poll(() => underPointer(page, at)).toBe(false);
      await page.mouse.up();
      const again = await box(page);
      await page.mouse.click(again.x + again.width / 2, again.y + again.height / 2);
      await expect.poll(() => posts.length).toBe(1);
      await page.waitForTimeout(700);
      expect(posts).toHaveLength(1);
    });

    test('a double press on a still page sends once', async ({ page, context }) => {
      const { posts } = await serve(context);
      const at = await ready(page);
      await page.mouse.dblclick(at.x, at.y);
      await expect.poll(() => posts.length).toBe(1);
      await page.waitForTimeout(700);
      expect(posts).toHaveLength(1);
    });

    for (const key of ['Enter', 'Space']) {
      test(`${key} on the button sends once`, async ({ page, context }) => {
        const { posts } = await serve(context);
        await ready(page);
        await button(page).focus();
        await page.keyboard.press(key);
        await expect.poll(() => posts.length).toBe(1);
        await page.waitForTimeout(700);
        expect(posts).toHaveLength(1);
      });
    }
  });
}

test.describe('with a finger', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test.skip(({ browserName }) => browserName !== 'chromium', 'only Chromium lets a test hold a finger down');

  test('a held finger sends once', async ({ page, context }) => {
    const { posts, release } = await serve(context);
    const { x, y } = await ready(page);
    const cdp = await context.newCDPSession(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    release();
    await expect.poll(() => underPointer(page, { x, y })).toBe(false);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await expect.poll(() => posts.length).toBe(1);
    await page.waitForTimeout(700);
    expect(posts).toHaveLength(1);
  });

  test('a finger that scrolls the page from the button sends nothing', async ({ page, context }) => {
    const { posts } = await serve(context);
    const { x, y } = await ready(page);
    const cdp = await context.newCDPSession(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    for (const d of [20, 60, 120, 60, 0]) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y: y + d }] });
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await page.waitForTimeout(700);
    expect(posts).toHaveLength(0);
  });
});
