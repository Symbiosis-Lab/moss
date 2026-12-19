/**
 * `[site].header = "none"`: one header out of the flow, whose controls stand on
 * the title's first line at the top and which turns into the returning row
 * below it, and the contents ruler's scope — the assertions that need a real
 * engine, on sites the moss CLI built.
 *
 * Fixture: playwright/header-none.config.ts → tests/e2e/helpers/header-none-site.ts
 * Run via: bash scripts/render-gates.sh header-none
 */
import { test, expect, type Page } from '../../support/browser-test';
import { gatePort } from '../../../playwright/gate-ports';
import { BAND_PATH, BAND_SECTIONS, CLOSING_PATH, COLLECTIONS, LONG_TITLE_PATH, SHELF_PATH, UPRIGHT_PATH } from '../../e2e/helpers/header-none-site';

const SHELF_PAGE = `http://localhost:${gatePort('header-none:bare')}${SHELF_PATH}`;

const BAND_PAGE = `http://localhost:${gatePort('header-none:band')}${BAND_PATH}`;


async function frames(page: Page, n = 3): Promise<void> {
  await page.evaluate(
    (count) =>
      new Promise<void>((resolve) => {
        let left = count;
        const step = () => (--left <= 0 ? resolve() : requestAnimationFrame(step));
        requestAnimationFrame(step);
      }),
    n,
  );
}

async function open(page: Page, url = '/', width = 1600, height = 900): Promise<void> {
  await page.setViewportSize({ width, height });
  await page.goto(url);
  await page.waitForSelector('body > header', { state: 'attached' });
  await page.evaluate(() => document.fonts.ready);
  await frames(page);
}

async function scrollTo(page: Page, y: number): Promise<void> {
  await page.evaluate((target) => window.scrollTo(0, target), y);
  await frames(page);
}

/** Park a section's heading where a fragment jump would. */
async function jumpTo(page: Page, index: number): Promise<void> {
  await page.evaluate((i) => {
    document.querySelectorAll<HTMLElement>('main h2[id]')[i].scrollIntoView({ block: 'start' });
  }, index);
  await frames(page);
}

/** Put the top of `selector`'s element at `fraction` of the window height. */
async function placeTop(page: Page, selector: string, fraction: number): Promise<void> {
  await page.evaluate(
    ([sel, f]) => {
      const el = document.querySelector(sel as string)!;
      window.scrollTo(0, el.getBoundingClientRect().top + window.scrollY - (f as number) * window.innerHeight);
    },
    [selector, fraction] as const,
  );
  await frames(page);
}

const header = (page: Page) => page.locator('body > header');
const isAway = (page: Page) => page.locator('.moss-contents-ruler').evaluate((el) => el.hasAttribute('data-away'));
const rulerOn = (page: Page) => header(page).evaluate((el) => (el as HTMLElement).dataset.ruler);
const row = (page: Page) => header(page).evaluate((el) => (el as HTMLElement).dataset.row ?? 'rest');
/** Widths with the contents ruler on screen beside the text, and without it. */
const WIDE = 1600;

/** Where things stand, in page coordinates. */
const layout = (page: Page) =>
  page.evaluate(() => {
    const at = (sel: string) => {
      const r = document.querySelector(sel)!.getBoundingClientRect();
      return { top: Math.round((r.top + scrollY) * 10) / 10, left: Math.round(r.left * 10) / 10, width: Math.round(r.width * 10) / 10, height: Math.round(r.height * 10) / 10 };
    };
    return { main: at('main').top, title: at('main > article > h1') };
  });

/** The controls a reader can see, and the title's text lines, in the window. */
const controlsAndTitle = (page: Page) =>
  page.evaluate(() => {
    const range = document.createRange();
    const h1 = document.querySelector('main > article > h1');
    if (h1) range.selectNodeContents(h1);
    const text = h1 ? [...range.getClientRects()].filter((r) => r.width > 0) : [];
    const controls = [...document.querySelectorAll('body > header .nav-icons > *')]
      .filter((el) => el.getClientRects().length > 0)
      .map((el) => el.getBoundingClientRect());
    const article = document.querySelector('main > article')!;
    const cs = getComputedStyle(article);
    return {
      controls: controls.length,
      hits: controls.flatMap((c) => text.filter((t) => c.left < t.right && t.left < c.right && c.top < t.bottom && t.top < c.bottom).map((t) => [c.left, c.top, t.left, t.right, t.top])),
      centre: controls.length ? (Math.min(...controls.map((c) => c.top)) + Math.max(...controls.map((c) => c.bottom))) / 2 : NaN,
      end: controls.length ? Math.max(...controls.map((c) => c.right)) : NaN,
      column: article.getBoundingClientRect().right - parseFloat(cs.paddingRight),
      firstLine: text[0] ? text[0].top + text[0].height / 2 : NaN,
    };
  });

test.describe('a one-page site with header = "none"', () => {
  test.beforeEach(async ({ page }) => {
    await open(page);
  });

  test('writes one header, out of the flow, and keeps the skip link', async ({ page }) => {
    expect(await page.locator('header').count()).toBe(1);
    await expect(header(page)).toHaveAttribute('data-header', 'none');
    expect(await header(page).evaluate((el) => el.getBoundingClientRect().height)).toBe(0);
    await expect(page.locator('.moss-skip-link')).toHaveAttribute('href', '#main-content');
  });

  test('names the site, hidden at the top, and carries one set of controls', async ({ page }) => {
    const name = header(page).locator('.site-name');
    await expect(name).toHaveText('Shelf');
    await expect(name).toHaveAttribute('href', '/');
    expect(await name.evaluate((el) => getComputedStyle(el).visibility)).toBe('hidden');
    expect(await page.locator('.nav-theme-btn').count()).toBe(1);
    expect(await page.locator('[id="theme-toggle__classic__cutout"]').count(), 'the icon\'s id is unique').toBe(1);
    expect(await header(page).locator('.nav-icons .nav-search-btn').count()).toBe(1);
    expect(await header(page).locator('.nav-icons .nav-lang-link').count()).toBe(1);
    expect(await header(page).locator('.nav-links').count(), 'no menu').toBe(0);

    const theme = () => page.evaluate(() => document.documentElement.getAttribute('data-theme'));
    const before = await theme();
    await page.locator('.nav-theme-btn').click();
    await expect.poll(theme).not.toBe(before);
    await page.locator('.nav-theme-btn').click();
    await expect.poll(theme).toBe(before);
  });

  test('the row comes on a scroll up, not at the first section, and names the site', async ({ page }) => {
    await jumpTo(page, 1);
    await expect.poll(() => row(page), 'scrolling down into the page').toBe('hidden');
    const y = await page.evaluate(() => scrollY);
    await scrollTo(page, y - 100);
    await expect.poll(() => row(page)).toBe('shown');
    const bar = () => page.locator('body > header > .main-nav').evaluate((el) => {
      const r = el.getBoundingClientRect();
      return { top: Math.round(r.top), height: Math.round(r.height), position: getComputedStyle(el).position };
    });
    await expect.poll(bar, 'after the slide').toEqual({ top: 0, height: 48, position: 'fixed' });
    expect(await header(page).locator('.site-name').evaluate((el) => getComputedStyle(el).visibility)).toBe('visible');
    await scrollTo(page, 0);
    await expect.poll(() => row(page)).toBe('rest');
    expect(await header(page).locator('.site-name').evaluate((el) => getComputedStyle(el).visibility)).toBe('hidden');
  });

  test('the ruler lists the main sections, is up inside them and steps aside past the marker', async ({ page }) => {
    expect(await page.locator('.moss-contents-ruler a').count()).toBe(COLLECTIONS.length);
    await jumpTo(page, 2);
    await expect.poll(() => isAway(page)).toBe(false);
    await placeTop(page, '[data-contents-end]', 0.3);
    await expect.poll(() => isAway(page)).toBe(true);
    await expect.poll(() => rulerOn(page)).toBe('away');
    await jumpTo(page, 5);
    expect(await isAway(page)).toBe(true);
    await jumpTo(page, 3);
    await expect.poll(() => isAway(page)).toBe(false);
  });
});

for (const width of [390, 768, 1100, 1440]) {
  test.describe(`at ${width}`, () => {
    test('the page does not move: main and the title stand where they did at the top, with the row hidden, shown, and after a resize', async ({ page }) => {
      for (const path of ['/', LONG_TITLE_PATH]) {
        await open(page, path, width, 800);
        const rest = await layout(page);
        await jumpTo(page, 1);
        await expect.poll(() => row(page)).toBe('hidden');
        expect(await layout(page), `${path}: hidden`).toEqual(rest);
        await scrollTo(page, (await page.evaluate(() => scrollY)) - 100);
        await expect.poll(() => row(page)).toBe('shown');
        expect(await layout(page), `${path}: shown`).toEqual(rest);
        await page.setViewportSize({ width: width + 40, height: 800 });
        await frames(page);
        await page.setViewportSize({ width, height: 800 });
        await frames(page, 4);
        expect(await layout(page), `${path}: after a resize`).toEqual(rest);
      }
    });

    test('at the top the controls stand on the title\'s first line, at the column\'s end, touching no text', async ({ page }) => {
      for (const path of ['/', CLOSING_PATH, LONG_TITLE_PATH]) {
        await open(page, path, width, 800);
        const s = await controlsAndTitle(page);
        expect(s.controls, path).toBe(3);
        expect(s.hits, `${path} at ${width}px`).toEqual([]);
        expect(Math.abs(s.centre - s.firstLine), `${path}: centred on the first line`).toBeLessThanOrEqual(1);
        expect(Math.abs(s.end - s.column), `${path}: ending at the column's end`).toBeLessThanOrEqual(1);
      }
    });
  });
}

test.describe('a page without contents', () => {
  test('at the top stands its controls on the title line, with no row and no contents button', async ({ page }) => {
    await open(page, '/short/', 390, 800);
    const s = await controlsAndTitle(page);
    expect(s.controls).toBe(3);
    expect(s.hits).toEqual([]);
    expect(Math.abs(s.centre - s.firstLine), 'centred on the first line').toBeLessThanOrEqual(1);
    expect(await row(page)).toBe('rest');
    await expect(page.locator('.moss-nav-island-sections')).toBeHidden();
  });

  test('on a phone, a site without controls leaves a folder title clear at the top, and the row returns on a scroll up', async ({ page }) => {
    await open(page, SHELF_PAGE, 390, 400);
    await expect(page.locator('main h1.moss-folder-title')).toBeVisible();
    expect(await header(page).locator('.nav-icons > *').count(), 'no controls').toBe(0);
    const coverage = () =>
      page.evaluate(() => {
        const nav = document.querySelector<HTMLElement>('body > header > .main-nav')!;
        const cs = getComputedStyle(nav);
        const b = nav.getBoundingClientRect();
        const visible = cs.visibility === 'visible' && Number(cs.opacity) > 0 && b.height > 0 && b.bottom > 0;
        // What a press on the title's first line reaches: the title, or what covers it.
        const h1 = document.querySelector('main h1')!;
        const range = document.createRange();
        range.selectNodeContents(h1);
        const line = range.getClientRects()[0];
        const hit = document.elementFromPoint(line.left + line.width / 2, line.top + line.height / 2);
        const covered = !hit || !h1.contains(hit);
        const doc = document.documentElement;
        return { visible, covered, scrolls: doc.scrollHeight > doc.clientHeight };
      });
    const top = await coverage();
    expect(top.scrolls, 'the page scrolls, so the title can pass').toBe(true);
    expect(top.visible && top.covered, 'nothing visible of the header covers the title').toBe(false);
    expect(await row(page)).toBe('rest');

    await scrollTo(page, 10_000);
    await expect.poll(() => row(page)).toBe('hidden');
    await scrollTo(page, (await page.evaluate(() => scrollY)) - 100);
    await expect.poll(() => row(page)).toBe('shown');
    await expect.poll(async () => (await coverage()).visible).toBe(true);
  });
});

test.describe('a page that ends on a closing picture, with no marker', () => {
  test('keeps the ruler until the closing picture comes into view', async ({ page }) => {
    await open(page, CLOSING_PATH, WIDE, 900);
    await jumpTo(page, 2);
    await expect.poll(() => isAway(page)).toBe(false);
    await placeTop(page, 'footer .moss-hero-closing', 1.05);
    await expect.poll(() => isAway(page), 'the picture is just below the window').toBe(false);
    await placeTop(page, 'footer .moss-hero-closing', 0.9);
    expect(await page.evaluate(() => document.querySelector('main')!.getBoundingClientRect().bottom > innerHeight / 2)).toBe(true);
    await expect.poll(() => isAway(page), 'its top is in view').toBe(true);
    await expect.poll(() => rulerOn(page)).toBe('away');
  });
});

test.describe('a vertical title keeps no room for the controls', () => {
  for (const width of [390, 1360]) {
    test(`at ${width}px its first column runs the column's full length`, async ({ page }) => {
      await open(page, UPRIGHT_PATH, width, 800);
      const s = await page.evaluate(() => {
        const h = document.querySelector<HTMLElement>('main > article > h1')!;
        const cs = getComputedStyle(h);
        const range = document.createRange();
        range.selectNodeContents(h);
        const lines = [...range.getClientRects()].filter((r) => r.width > 0);
        const first = lines.reduce((a, b) => (b.right > a.right ? b : a));
        const end = h.getBoundingClientRect().bottom - parseFloat(cs.paddingBottom) - parseFloat(cs.borderBottomWidth);
        return { mode: cs.writingMode, columns: new Set(lines.map((r) => Math.round(r.right))).size, gap: end - first.bottom, glyph: parseFloat(cs.fontSize) };
      });
      expect(s.mode).toBe('vertical-rl');
      expect(s.columns, 'the title is longer than one column').toBeGreaterThan(1);
      expect(s.gap, 'no notch at the foot of the first column').toBeLessThan(s.glyph * 1.5);
    });
  }
});

test.describe('without scripting', () => {
  test.use({ javaScriptEnabled: false });

  for (const width of [390, 1440]) {
    test(`at ${width}px the name shows at the top, and a long title wraps before the controls`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.goto(LONG_TITLE_PATH);
      const name = await page.locator('body > header .site-name').evaluate((el) => {
        const r = el.getBoundingClientRect();
        const h = document.querySelector('main > article > h1')!.getBoundingClientRect();
        return { visibility: getComputedStyle(el).visibility, inView: r.top >= 0 && r.bottom <= innerHeight, clear: r.bottom <= h.top };
      });
      expect(name).toEqual({ visibility: 'visible', inView: true, clear: true });
      const s = await controlsAndTitle(page);
      expect(s.controls).toBe(3);
      expect(s.hits).toEqual([]);
    });
  }
});

test.describe('a headerless page gives its first element the header\'s top space', () => {
  for (const width of [1360, 390]) {
    test(`at ${width}px the home title clears the top edge by a spacing step`, async ({ page }) => {
      await open(page, '/', width, 800);
      const lg = await page.evaluate(() => {
        const probe = document.createElement('div');
        probe.style.blockSize = 'var(--moss-space-lg)';
        document.body.append(probe);
        const h = probe.getBoundingClientRect().height;
        probe.remove();
        return h;
      });
      expect(lg).toBeGreaterThan(16);
      const top = (await page.locator('main h1.moss-folder-title').boundingBox())!.y;
      expect(top, 'the title sits below the top edge').toBeGreaterThanOrEqual(lg - 1);
    });
  }

  test('a page that keeps its header gets no extra space on main', async ({ page }) => {
    await open(page, BAND_PAGE);
    expect(await page.locator('main').evaluate((el) => getComputedStyle(el).paddingBlockStart)).toBe('0px');
  });
});

test.describe('the plain ruler and a full-width band', () => {
  test.beforeEach(async ({ page }) => {
    await open(page, BAND_PAGE);
  });

  test('stays over a band whose words keep the column, and steps aside past the end marker', async ({ page }) => {
    expect(await page.locator('main div[data-width="screen"]').count()).toBe(1);
    await jumpTo(page, 1);
    await expect.poll(() => isAway(page)).toBe(false);

    // The band crosses the middle of the window, where the ruler sits. Its
    // words keep the text column, so it covers nothing and the ruler stays.
    await placeTop(page, 'main div[data-width="screen"]', 0.4);
    await frames(page);
    expect(await isAway(page)).toBe(false);

    // A picture as wide as the window reaches the margin through its own
    // child: the ruler steps aside while it overlaps, and returns after.
    await placeTop(page, 'main figure[data-width="screen"]', 0.3);
    await expect.poll(() => isAway(page)).toBe(true);
    await jumpTo(page, 0);
    await expect.poll(() => isAway(page)).toBe(false);

    // A heading can carry the end marker too: the ruler lists the sections
    // before it, and steps aside once it passes the middle of the window.
    const marker = page.locator('main h2[data-contents-end]');
    expect(await marker.evaluate((el) => ({ id: el.id, text: (el.textContent ?? '').replace('#', '').trim() }))).toEqual({
      id: 'afterword',
      text: 'Afterword',
    });
    expect(await page.locator('.moss-contents-ruler a').count()).toBe(BAND_SECTIONS.length - 1);
    await placeTop(page, 'main h2[data-contents-end]', 0.3);
    await expect.poll(() => isAway(page)).toBe(true);

    // And before it, above the ruler, too.
    await jumpTo(page, 0);
    await expect.poll(() => isAway(page)).toBe(false);
    expect(BAND_SECTIONS.length).toBeGreaterThan(3);
  });
});

