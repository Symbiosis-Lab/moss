// @ts-check
import { test, expect } from '../../support/browser-test';

// These tests verify the card grid layout renders correctly.
// Serve tests/fixtures/shortcodes-site/expected on port 8766 before running.

const BASE = 'http://localhost:8766/cards/index.html';

// The
// "River Crossings" child in this fixture has a description and no cover,
// while its siblings have covers — so its cover slot is a quote card.
test.describe('Card Grid — quote slot (coverless card in a covered grid)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1200, height: 900 });
    await page.goto(BASE);
  });

  test('quote text sits top-aligned with more room below than above', async ({ page }) => {
    const quote = page.locator('.moss-card-cover[data-cover="quote"]');
    await expect(quote).toHaveCSS('align-items', 'flex-start');

    const [top, bottom] = await quote.evaluate((el) => {
      const s = getComputedStyle(el);
      return [parseFloat(s.paddingTop), parseFloat(s.paddingBottom)];
    });
    expect(bottom).toBeGreaterThan(top);
  });
});

// ── Inline Grid Shortcode (:::grid) Tests ────────────────────────

const GRID_BASE = 'http://localhost:8766/index.html';

test.describe('Inline Grid — Keeper Portraits (:::grid 3)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1200, height: 900 });
    await page.goto(GRID_BASE);
  });

  test('portrait images use 1:1 aspect ratio', async ({ page }) => {
    const img = page.locator('.moss-grid').first().locator('img').first();
    await expect(img).toHaveCSS('aspect-ratio', '1 / 1');
  });

  test('all portrait images have identical dimensions', async ({ page }) => {
    const dims = await page.$$eval('.moss-grid:first-of-type img', (imgs) =>
      imgs.map((img) => ({
        w: Math.round(img.getBoundingClientRect().width),
        h: Math.round(img.getBoundingClientRect().height),
      }))
    );
    expect(dims.length).toBe(3);
    expect(dims[0].h).toBeGreaterThan(0);
    expect(dims[0].w).toBe(dims[0].h); // square
    expect(dims[0].h).toBe(dims[1].h);
    expect(dims[1].h).toBe(dims[2].h);
  });

  test('headings are aligned across cards', async ({ page }) => {
    const tops = await page.$$eval('.moss-grid:first-of-type h3', (headings) =>
      headings.map((h) => Math.round(h.getBoundingClientRect().top))
    );
    expect(tops.length).toBe(3);
    expect(tops[0]).toBe(tops[1]);
    expect(tops[1]).toBe(tops[2]);
  });
});

test.describe('Inline Grid — Asymmetric Bio Cards (:::grid 2 1:2)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1200, height: 900 });
    await page.goto(GRID_BASE);
  });

  test('grid uses grid-auto-rows: 1fr for equal row heights', async ({ page }) => {
    // The 3rd .moss-grid on the page is the asymmetric bio grid
    const grid = page.locator('.moss-grid').nth(2);
    await expect(grid).toHaveCSS('grid-auto-rows', '1fr');
  });

  test('both rows have identical height', async ({ page }) => {
    const heights = await page.$$eval(
      '.moss-grid:nth-of-type(3) .moss-grid-card',
      (cards) => cards.map((c) => Math.round(c.getBoundingClientRect().height))
    );
    // 4 cards: [row1-left, row1-right, row2-left, row2-right]
    expect(heights.length).toBe(4);
    expect(heights[0]).toBe(heights[1]); // same row
    expect(heights[2]).toBe(heights[3]); // same row
    expect(heights[0]).toBe(heights[2]); // cross-row equal
  });
});

// ── Content Width Propagation (content_width: wide) ──────────────

test.describe('Content Width — nav/footer follow content_width: wide', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1200, height: 900 });
    await page.goto(GRID_BASE);
  });

  test('data-content-width="wide" is on body, not article', async ({ page }) => {
    const bodyAttr = await page.evaluate(() =>
      document.body.getAttribute('data-content-width')
    );
    expect(bodyAttr).toBe('wide');

    const articleAttr = await page.evaluate(() =>
      document.querySelector('article.container')?.getAttribute('data-content-width')
    );
    expect(articleAttr).toBeNull();
  });

  test('nav, article, and footer all have the same max-width', async ({ page }) => {
    const widths = await page.evaluate(() => {
      const nav = document.querySelector('.main-nav');
      const article = document.querySelector('article.container');
      const footer = document.querySelector('footer.container');
      return {
        nav: getComputedStyle(nav).maxWidth,
        article: getComputedStyle(article).maxWidth,
        footer: getComputedStyle(footer).maxWidth,
      };
    });
    expect(widths.nav).toBe(widths.article);
    expect(widths.footer).toBe(widths.article);
  });

  test('nav rendered width matches article rendered width', async ({ page }) => {
    const widths = await page.evaluate(() => {
      const nav = document.querySelector('.main-nav');
      const article = document.querySelector('article.container');
      return {
        nav: Math.round(nav.getBoundingClientRect().width),
        article: Math.round(article.getBoundingClientRect().width),
      };
    });
    expect(widths.nav).toBe(widths.article);
  });
});
