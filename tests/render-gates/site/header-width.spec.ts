/**
 * The header follows the reading column, including when it returns on scroll.
 * Site: tests/e2e/helpers/header-width-site.ts
 * Run via: bash scripts/render-gates.sh header-width
 */
import { test, expect, type Page } from '../../support/browser-test';
import { gatePort } from '../../../playwright/gate-ports';

const frames = (page: Page, n = 3) => page.evaluate(
  (count) => new Promise<void>((resolve) => {
    let left = count;
    const step = () => (--left <= 0 ? resolve() : requestAnimationFrame(step));
    requestAnimationFrame(step);
  }),
  n,
);

async function open(page: Page, path: string, width: number): Promise<void> {
  await page.setViewportSize({ width, height: 800 });
  await page.goto(path);
  await page.evaluate(() => document.fonts.ready);
  await frames(page);
}

/** Scroll down past the masthead, then back up: the gesture that reveals the bar. */
async function reveal(page: Page): Promise<void> {
  for (const y of [1500, 900]) {
    await page.evaluate((top) => window.scrollTo(0, top), y);
    await frames(page);
  }
  await page.waitForFunction(() => document.querySelector('body > header')?.getAttribute('data-row') === 'shown');
}

type Box = { left: number; right: number; width: number };
const box = (page: Page, selector: string): Promise<Box | null> => page.evaluate((sel) => {
  const el = document.querySelector(sel);
  if (!el) return null;
  const { left, right, width } = el.getBoundingClientRect();
  return { left, right, width };
}, selector);

/** The header's row while it is back on screen after a scroll up. */
const BAR = 'body > header[data-row="shown"] .nav-content';
const NOTES = `http://localhost:${gatePort('header-width:notes')}`;

for (const width of [1280, 390]) {
  test(`header and returning row follow each page's reading column at ${width}`, async ({ page }) => {
    for (const path of ['/text/', '/wide/', '/full/']) {
      await open(page, path, width);
      const article = await box(page, 'article.container');
      expect(article).not.toBeNull();
      expect(await box(page, '.main-nav'), `${path} header`).toEqual(article);
      const nav = await box(page, '.nav-content');
      await reveal(page);
      expect(await box(page, BAR), `${path} returning row`).toEqual(nav);
    }
  });

  test(`a page with margin notes has the header and the bar of the text page beside it at ${width}`, async ({ page }) => {
    await open(page, `${NOTES}/text/`, width);
    const nav = await box(page, '.nav-content');
    await reveal(page);
    const bar = await box(page, BAR);
    await open(page, `${NOTES}/notes/`, width);
    expect(await page.locator('aside.moss-sidenote').count() > 0 || width < 1100).toBe(true);
    expect(await box(page, '.nav-content')).toEqual(nav);
    await reveal(page);
    expect(await box(page, BAR)).toEqual(bar);
  });
}

test('a theme can keep a site-wide header on a text page', async ({ page }) => {
  await open(page, '/text/', 1280);
  await page.addStyleTag({ content: 'body { --moss-nav-width: var(--moss-site-max-width); }' });
  const nav = await box(page, '.main-nav');
  expect(nav!.width).toBeGreaterThan((await box(page, 'article.container'))!.width);
  await open(page, '/full/', 1280);
  expect(nav).toEqual(await box(page, 'article.container'));
});

test('a vertical page keeps its header inside the window and clear of the text', async ({ page }) => {
  // Under vertical typesetting the header is a column, so it cannot match the
  // text page's box; its width setting must still not push it off the window.
  await open(page, '/vertical/', 1280);
  const header = await box(page, 'header');
  const article = await box(page, 'article.container');
  expect(header!.left).toBeGreaterThanOrEqual(0);
  expect(header!.right).toBeLessThanOrEqual(1280);
  expect(header!.left >= article!.right - 1 || header!.right <= article!.left + 1).toBe(true);
});

test('the floating bar stays clear of the contents ruler at 1280', async ({ page }) => {
  for (const path of ['/text/', `${NOTES}/notes/`]) {
    await open(page, path, 1280);
    await reveal(page);
    await page.waitForSelector('.moss-contents-ruler', { state: 'attached' });
    const bar = await page.evaluate((sel) => {
      const r = document.querySelector(sel)!.getBoundingClientRect();
      return { top: r.top, bottom: r.bottom, left: r.left, right: r.right };
    }, BAR);
    const ruler = await page.evaluate(() => {
      const r = document.querySelector('.moss-contents-ruler')!.getBoundingClientRect();
      return { top: r.top, bottom: r.bottom, left: r.left, right: r.right };
    });
    const apart = ruler.right <= bar.left + 1 || ruler.left >= bar.right - 1 || ruler.top >= bar.bottom - 1 || ruler.bottom <= bar.top + 1;
    expect(apart, `${path}: ruler ${JSON.stringify(ruler)} bar ${JSON.stringify(bar)}`).toBe(true);
  }
});

for (const width of [1280, 390]) {
  test(`chrome none keeps its controls at the title's end, inside the site width at ${width}`, async ({ page }) => {
    await open(page, '/text/', width);
    const nav = await box(page, '.nav-content');
    await open(page, '/bare/', width);
    expect(await page.locator('header').count()).toBe(0);
    const controls = await box(page, 'body > .nav-icons');
    const firstLineEnd = await page.evaluate(() => {
      const range = document.createRange();
      range.selectNodeContents(document.querySelector('h1')!);
      return range.getClientRects()[0].right;
    });
    expect(controls).not.toBeNull();
    expect(controls!.right).toBeLessThanOrEqual(nav!.right + 1);
    expect(controls!.left, 'clear of the title').toBeGreaterThanOrEqual(firstLineEnd - 1);
  });
}
