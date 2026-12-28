// moss's mark sits on the line of the footer's words, its middle on the
// middle of their letters, at every width and in both themes. Its line wraps
// in its own column, so a long line never runs under the mark. Its name
// hangs below the row and shows on hover without moving the mark; on a touch
// screen the taller link leaves the mark on the line.
import { test, expect, type Page } from '../../support/browser-test';
import { gatePort } from '../../../playwright/gate-ports';

const url = (site: string) => `http://localhost:${gatePort(`footer-mark-row:${site}`)}/`;

// The middle of the line's lower-case letters: half an x-height above the
// baseline. A paragraph of several lines has the mark midway between its first
// and last lines' letters.
const measure = (page: Page) =>
  page.evaluate(() => {
    const mark = document.querySelector('.moss-colophon svg') as SVGElement;
    const p = document.querySelector('footer.container > p') as HTMLElement | null;
    // A paragraph a theme lays out across the row has no box of its own; its first link stands on the line.
    const line = p && getComputedStyle(p).display === 'contents' ? (p.querySelector('a') as HTMLElement) : p;
    const m = mark.getBoundingClientRect();
    // The mark stands in the middle of its own column.
    const column = (document.querySelector('.moss-colophon') as HTMLElement).getBoundingClientRect();
    const offCentre = Math.abs((m.left + m.right) / 2 - (column.left + column.right) / 2);
    if (!p) return { markMid: (m.top + m.bottom) / 2, textMid: null, overlaps: false, offCentre };
    const probe = document.createElement('span');
    probe.style.cssText = 'display:inline-block;width:0;height:1ex;vertical-align:baseline';
    line!.insertBefore(probe, line!.firstChild);
    const x = probe.getBoundingClientRect();
    probe.remove();
    const range = document.createRange();
    range.selectNodeContents(p);
    const lh = parseFloat(getComputedStyle(line!).lineHeight);
    const lines = line === p ? Math.round(p.getBoundingClientRect().height / lh) : 1;
    const overlaps = [...range.getClientRects()].some(
      (r) => r.width > 0 && r.left < m.right && r.right > m.left && r.top < m.bottom && r.bottom > m.top,
    );
    const textMid = (x.top + x.bottom) / 2 + ((lines - 1) * lh) / 2;
    return { markMid: (m.top + m.bottom) / 2, textMid, overlaps, offCentre };
  });

for (const theme of ['light', 'dark'] as const) {
  for (const width of [1440, 1000, 768, 390]) {
    test.describe(`${theme} at ${width}px`, () => {
      test.use({ viewport: { width, height: 800 }, colorScheme: theme });

      for (const site of ['one-side', 'both-sides', 'long']) {
        test(`${site}: the mark sits on the footer's line`, async ({ page }) => {
          await page.goto(url(site), { waitUntil: 'load' });
          const m = await measure(page);
          expect(Math.abs(m.markMid - m.textMid!)).toBeLessThanOrEqual(2);
          expect(m.overlaps).toBe(false);
          expect(m.offCentre).toBeLessThanOrEqual(1);
        });
      }

      // A long paragraph keeps at least a reading measure (24rem) beside the
      // mark, or the whole footer when it is narrower than that.
      test('long: the paragraph keeps a reading measure', async ({ page }) => {
        test.skip(width < 768, 'a phone has no room for a measure beside the mark');
        await page.goto(url('long'), { waitUntil: 'load' });
        const m = await page.evaluate(() => {
          const footer = document.querySelector('footer.container') as HTMLElement;
          const cs = getComputedStyle(footer);
          const inner = footer.clientWidth - parseFloat(cs.paddingInlineStart) - parseFloat(cs.paddingInlineEnd);
          const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
          const p = (document.querySelector('footer.container > p') as HTMLElement).getBoundingClientRect();
          return { width: p.width, floor: Math.min(inner, 24 * rem) };
        });
        expect(m.width).toBeGreaterThanOrEqual(m.floor - 1);
      });

      // A short line leaves the mark in the middle of the footer.
      test('one-side: a short line leaves the mark centred', async ({ page }) => {
        test.skip(width < 768, 'on a phone the mark is centred beside the line');
        await page.goto(url('one-side'), { waitUntil: 'load' });
        const off = await page.evaluate(() => {
          const footer = document.querySelector('footer.container') as HTMLElement;
          const cs = getComputedStyle(footer);
          const f = footer.getBoundingClientRect();
          const mid = (f.left + parseFloat(cs.paddingInlineStart) + f.right - parseFloat(cs.paddingInlineEnd)) / 2;
          const m = (document.querySelector('.moss-colophon svg') as SVGElement).getBoundingClientRect();
          return Math.abs((m.left + m.right) / 2 - mid);
        });
        expect(off).toBeLessThanOrEqual(2);
      });

      test('one-side: the name shows under the mark and the mark stays', async ({ page }) => {
        await page.goto(url('one-side'), { waitUntil: 'load' });
        const boxes = () =>
          page.evaluate(() => {
            const at = (sel: string) => document.querySelector(sel)!.getBoundingClientRect();
            const mark = at('.moss-colophon svg');
            const name = at('.moss-colophon-label');
            const footer = at('footer.container');
            return {
              markTop: mark.top,
              gap: name.top - mark.bottom,
              offAxis: Math.abs((name.left + name.right - mark.left - mark.right) / 2),
              room: footer.bottom - name.bottom,
              opacity: getComputedStyle(document.querySelector('.moss-colophon-label')!).opacity,
            };
          });
        const rest = await boxes();
        expect(rest.opacity).toBe('0');
        await page.locator('.moss-colophon a').hover();
        await expect.poll(async () => (await boxes()).opacity).toBe('1');
        await expect.poll(async () => (await boxes()).gap).toBeLessThan(2);
        const shown = await boxes();
        expect(shown.markTop).toBeCloseTo(rest.markTop, 1);
        expect(shown.gap).toBeGreaterThanOrEqual(0);
        expect(shown.offAxis).toBeLessThanOrEqual(1);
        expect(shown.room).toBeGreaterThanOrEqual(0);
      });
    });
  }
}

test.describe('on a touch screen', () => {
  test.use({ viewport: { width: 390, height: 800 }, hasTouch: true, isMobile: true });

  test("the mark stands alone on the footer's line", async ({ page, browserName }) => {
    test.skip(browserName === 'firefox', 'no mobile emulation');
    await page.goto(url('one-side'), { waitUntil: 'load' });
    const m = await measure(page);
    expect(Math.abs(m.markMid - m.textMid!)).toBeLessThanOrEqual(2);
    await expect(page.locator('.moss-colophon-label')).toBeHidden();
  });
});

// On a vertical page the footer's line is a column: the mark stands below the
// words, on the column's middle and in the middle of its own room.
test('vertical: the mark sits in the column of the footer\'s words', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 800 });
  await page.goto(url('vertical'), { waitUntil: 'load' });
  const m = await page.evaluate(() => {
    const at = (sel: string) => document.querySelector(sel)!.getBoundingClientRect();
    const mark = at('.moss-colophon svg');
    const words = at('footer.container > p');
    const room = at('.moss-colophon');
    return {
      mode: getComputedStyle(document.querySelector('footer.container')!).writingMode,
      offColumn: Math.abs((mark.left + mark.right - words.left - words.right) / 2),
      offCentre: Math.abs((mark.top + mark.bottom - room.top - room.bottom) / 2),
      below: mark.top - words.top,
    };
  });
  expect(m.mode).toBe('vertical-rl');
  expect(m.offColumn).toBeLessThanOrEqual(2);
  expect(m.offCentre).toBeLessThanOrEqual(1);
  expect(m.below).toBeGreaterThan(0);
});
