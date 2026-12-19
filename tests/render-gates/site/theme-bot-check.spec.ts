// A theme's own form in a modal <dialog> runs moss's bot check through
// `mossTheme.botCheck`: out of sight while it is quiet, on top of the theme's
// modal and answering to the pointer when it needs the reader.
import { test, expect, type BrowserContext, type Page } from '../../support/browser-test';
import fs from 'node:fs';
import path from 'node:path';
import { buildScratchSite } from '../../e2e/helpers/scratch-site';
import { THEME_BOT_CHECK_GATE, THEME_BOT_CHECK_MOUNTED_GATE } from '../../e2e/helpers/theme-bot-check-site';

const ORIGIN = 'https://notes.test';
const SITES = [
  { at: '', root: buildScratchSite(THEME_BOT_CHECK_GATE) },
  { at: '/field', root: buildScratchSite(THEME_BOT_CHECK_MOUNTED_GATE) },
];
const TYPES: Record<string, string> = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.mjs': 'text/javascript', '.svg': 'image/svg+xml' };
const say = (state: string) => `parent.postMessage({moss_captcha:"${state}"},"*")`;
const QUIET_PASS = `<script>${say('passed')}</script>`;
const ASKS = `<button style="position:fixed;inset:0" onclick='${say('passed')}'>I am a person</button><script>${say('interactive')}</script>`;

/** Serves the site; the first post is refused with the check, whose page is `check`. Returns how many posts were seen. */
async function open(page: Page, context: BrowserContext, site: (typeof SITES)[number], check: string): Promise<{ posts: number }> {
  const seen = { posts: 0 };
  await context.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== ORIGIN) return route.abort();
    if (url.pathname === '/api/start') {
      seen.posts += 1;
      return seen.posts === 1
        ? route.fulfill({ status: 403, json: { need_captcha: true, captcha_url: `${ORIGIN}/captcha/` } })
        : route.fulfill({ status: 202, json: {} });
    }
    if (url.pathname === '/captcha/') return route.fulfill({ contentType: 'text/html', body: check });
    if (!url.pathname.startsWith(site.at + '/')) return route.fulfill({ status: 404, body: '' });
    let file = path.join(site.root, decodeURIComponent(url.pathname.slice(site.at.length)));
    if (url.pathname.endsWith('/')) file = path.join(file, 'index.html');
    if (!fs.existsSync(file)) return route.fulfill({ status: 404, body: '' });
    return route.fulfill({ contentType: TYPES[path.extname(file)] ?? 'application/octet-stream', body: fs.readFileSync(file) });
  });
  await page.goto(`${ORIGIN}${site.at}/`);
  await page.locator('#sign-in input').fill('reader@example.com');
  await page.locator('#sign-in button').focus();
  await page.keyboard.press('Enter');
  return seen;
}

const state = (page: Page) => page.locator('#sign-in form').getAttribute('data-state');
const check = (page: Page) => page.locator('dialog:has(iframe)');
const CLOSES: [string, (page: Page) => Promise<void>][] = [
  ['a click beside it', (page) => page.mouse.click(4, 4)],
  // A key pressed inside the frame goes to the check's own page.
  ['Escape', async (page) => {
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());
    await page.keyboard.press('Escape');
  }],
];

for (const width of [375, 1280]) {
  for (const site of SITES) {
    test.describe(`${width}px, ${site.at || 'at the root'}`, () => {
      test.use({ viewport: { width, height: 800 } });

      test('a quiet pass never shows and sends the form again', async ({ page, context }) => {
        const seen = await open(page, context, site, QUIET_PASS);
        await expect.poll(() => state(page)).toBe('success');
        expect(seen.posts).toBe(2);
        await expect(check(page)).toHaveCount(0);
        await expect(page.locator('#sign-in')).toBeVisible();
      });

      test('a check that asks opens over the theme modal, takes the click and gives focus back', async ({ page, context }) => {
        const seen = await open(page, context, site, ASKS);
        await expect(check(page)).toBeVisible();
        const box = (await check(page).boundingBox())!;
        expect([box.x, box.y, box.width, box.height]).toEqual([0, 0, width, 800]);
        await page.frameLocator('dialog iframe').getByRole('button').click();
        await expect.poll(() => state(page)).toBe('success');
        expect(seen.posts).toBe(2);
        await expect(page.locator('#sign-in button')).toBeFocused();
      });

      for (const [how, close] of CLOSES) {
        test(`closing the check with ${how} leaves the theme modal open, with focus back and nothing sent`, async ({ page, context }) => {
          const seen = await open(page, context, site, ASKS);
          await expect(check(page)).toBeVisible();
          await close(page);
          await expect.poll(() => state(page)).toBe('idle');
          await expect(check(page)).toHaveCount(0);
          await expect(page.locator('#sign-in')).toBeVisible();
          await expect(page.locator('#sign-in button')).toBeFocused();
          expect(seen.posts).toBe(1);
        });
      }
    });
  }
}
