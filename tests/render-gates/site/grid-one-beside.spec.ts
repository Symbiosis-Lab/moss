/**
 * The number after `:::grid` decides a picture's place at every width: one
 * per row is a list, picture beside the words, for a page's card and for the
 * author's own cell alike; two or more are cards, picture
 * above, also once a phone stacks them.
 *
 * Fixture: playwright/grid-one-beside.config.ts → tests/e2e/helpers/grid-one-beside-site.ts
 * Run via: bash scripts/render-gates.sh grid-one-beside
 */
import { test, expect, type Page } from '../../support/browser-test';

const BESIDE = ['Plain', 'Wiki', 'Nested'];
const ABOVE = ['Captioned', 'Two', 'Two b', 'Equal', 'Scroll', 'Scroll b', 'Mid', 'Tile', 'Tile b', 'Tile c'];

/** Boxes in the page's inline axis: `gap` runs from the picture to the heading, `inset` from the cell's start to the picture. */
const measure = (page: Page) =>
  page.locator('main .moss-grid-card:not(:has(.moss-grid))').evaluateAll((cells) =>
    cells.filter((c) => c.querySelector('img')).map((c) => {
      const style = getComputedStyle(c);
      const rtl = style.direction === 'rtl';
      const cell = c.getBoundingClientRect();
      const img = c.querySelector('img')!.getBoundingClientRect();
      const heading = c.querySelector('h3');
      const next = (heading ?? c.children[1]) as HTMLElement;
      const range = document.createRange();
      range.selectNodeContents(next);
      const words = range.getClientRects()[0];
      const bio = c.lastElementChild!.getBoundingClientRect();
      return {
        name: heading?.textContent?.trim() ?? 'Para',
        cell: cell.width - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight),
        width: img.width,
        ratio: img.width / img.height,
        inset: rtl ? cell.right - img.right : img.left - cell.left,
        gap: rtl ? img.left - words.right : words.left - img.right,
        under: words.top - img.bottom,
        level: words.top - img.top,
        bioInset: rtl ? cell.right - bio.right : bio.left - cell.left,
        bioUnder: bio.top - img.bottom,
      };
    }),
  );

for (const dir of ['ltr', 'rtl']) {
  for (const width of [320, 390, 768, 1280]) {
    test(`${dir} at ${width}px: the grid number decides`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto('/');
      await page.evaluate((d) => { document.documentElement.dir = d; }, dir);
      const cells = new Map((await measure(page)).map((c) => [c.name, c]));
      expect([...cells.keys()].sort()).toEqual([...BESIDE, ...ABOVE, 'Para'].sort());

      for (const name of [...BESIDE, 'Para']) {
        const c = cells.get(name)!;
        const narrow = c.cell <= 34 * 16;
        expect.soft(c.width, `${name} picture width`).toBeCloseTo(narrow ? 88 : 144, 0);
        expect.soft(c.ratio, `${name} stays square`).toBeCloseTo(1, 1);
        expect.soft(Math.abs(c.inset), `${name} starts at the cell's edge`).toBeLessThanOrEqual(1);
        expect.soft(c.gap, `${name} gap`).toBeGreaterThanOrEqual(23);
        expect.soft(c.gap, `${name} gap`).toBeLessThanOrEqual(28);
        expect.soft(c.level, `${name} words start level with the picture`).toBeLessThanOrEqual(12);
        expect.soft(c.bioInset, `${name} bio box start`).toBeCloseTo(narrow ? 0 : 144 + 24, 0);
      }
      for (const name of ABOVE) {
        const c = cells.get(name)!;
        expect.soft(c.under, `${name} words under the picture`).toBeGreaterThanOrEqual(0);
        expect.soft(c.width, `${name} picture fills its cell`).toBeCloseTo(c.cell, 0);
      }
    });
  }
}

for (const width of [390, 1280]) {
  test(`at ${width}px a theme's own beside rule keeps its layout`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/themed/');
    const [c] = await measure(page);
    expect(c.width).toBeCloseTo(128, 0);
    expect(c.bioInset).toBeCloseTo(128 + 24, 0);
    expect(c.bioUnder, 'the bio starts beside the picture, not under it').toBeLessThan(0);
  });
}

/** A page card's picture and words, in the page's inline axis. */
const cards = (page: Page) =>
  page.locator('main .moss-grid > .moss-card').evaluateAll((els) =>
    els.map((el) => {
      const rtl = getComputedStyle(el).direction === 'rtl';
      const card = el.getBoundingClientRect();
      const cover = el.querySelector('.moss-card-cover')!.getBoundingClientRect();
      const words = el.querySelector('.moss-card-content')!.getBoundingClientRect();
      return {
        name: el.querySelector('.moss-card-title')!.textContent!.trim(),
        card: card.width,
        cover: cover.width,
        filled: card.height - cover.height,
        inset: rtl ? card.right - cover.right : cover.left - card.left,
        gap: rtl ? cover.left - words.right : words.left - cover.right,
        under: words.top - cover.bottom,
        wordsWidth: words.width,
        described: !!el.querySelector('.moss-card-description')?.getClientRects().length,
        spill: el.scrollWidth - el.clientWidth,
      };
    }),
  );

for (const dir of ['ltr', 'rtl']) {
  for (const width of [320, 390, 768, 1280]) {
    test(`${dir} at ${width}px: a page card's picture sits where the grid number puts it`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.goto('/cards/');
      await page.evaluate((d) => { document.documentElement.dir = d; }, dir);
      const all = new Map((await cards(page)).map((c) => [c.name, c]));
      expect([...all.keys()]).toEqual(['Ice', 'Ice again', 'Silt', 'Bare', 'Ice tile', 'Silt tile']);
      for (const name of ['Ice', 'Ice again', 'Silt']) {
        const c = all.get(name)!;
        expect.soft(c.cover, `${name} picture width`).toBeCloseTo(c.card <= 34 * 16 ? 88 : 144, 0);
        expect.soft(Math.abs(c.inset), `${name} starts at the card's edge`).toBeLessThanOrEqual(1);
        expect.soft(Math.abs(c.gap), `${name} words meet the picture`).toBeLessThanOrEqual(1);
        expect.soft(Math.abs(c.filled), `${name} picture is as tall as its card`).toBeLessThanOrEqual(1);
        expect.soft(c.described, `${name} keeps its description`).toBe(true);
        expect.soft(c.spill, `${name} holds its words`).toBeLessThanOrEqual(0);
      }
      const bare = all.get('Bare')!;
      expect.soft(bare.cover, 'a page without a cover leaves no box').toBe(0);
      expect.soft(bare.wordsWidth, 'its words take the card').toBeCloseTo(bare.card, 0);
      expect.soft(bare.described, 'and keep the description').toBe(true);
      for (const name of ['Ice tile', 'Silt tile']) {
        const c = all.get(name)!;
        expect.soft(c.cover, `${name} picture fills its card`).toBeCloseTo(c.card, 0);
        expect.soft(c.under, `${name} words under the picture`).toBeGreaterThanOrEqual(-1);
      }
    });
  }
}
