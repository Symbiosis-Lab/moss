import { test, expect, type Page } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';
import { pngRows } from './harness/png';

/**
 * RENDER GATE: a press on a block's `:::` is one highlight. The rectangle runs
 * from the opening fence line's top to the closing fence line's bottom, from the
 * block's own rail to where the shade ends, with no step at a heading, an empty
 * line, a wrapped line or the closing fence, and agrees with the rail and the
 * shade that were there before the press. The selection itself still covers whole
 * lines from fence to fence, and an ordinary selection of part of a block is
 * drawn as the usual selection.
 *
 *   npx playwright test --config=playwright/hung-markers.config.ts block-pick
 */

const LONG = 'A line long enough to wrap onto a second row in the narrow pane, with more words after it so that it does';
const NAMELESS = `Before.\n\n:::{.home-section}\n## 支持我們\n\n![[shared/footer.md]]\n\n${LONG}\n:::\n\nAfter.\n`;
const TILES = 'Before.\n\n:::grid 2\n![[one.png]]\n+++\n![[two.png]]\n:::\n\nAfter.\n';
const NESTED = `Before.\n\n:::callout\nOuter words.\n\n::::grid 2\nInner words.\n+++\n${LONG}\n::::\n\n### Outer heading\n:::\n\nAfter.\n`;
const FIXTURES: [string, string, number][] = [['a nameless block with a heading and a page embed', NAMELESS, 1], ['a named block with tiles', TILES, 1], ['a nested pair, the outer pressed', NESTED, 1], ['a nested pair, the inner pressed', NESTED, 2]];

/** The page as pixels at one pixel per CSS pixel, and the boxes of the block's lines. */
async function look(page: Page, depth: number) {
  const png = pngRows(await page.screenshot({ scale: 'css' }));
  const info = await page.evaluate((d) => {
    const lines = [...document.querySelectorAll<HTMLElement>('.cm-line')];
    const opens = lines.filter((l) => l.classList.contains('cm-sc-line-fence') && l.querySelector('.cm-hang'));
    const depthOf = (l: HTMLElement) => l.style.getPropertyValue('--sc-depth').trim() === String(d);
    const open = opens.filter(depthOf)[0];
    if (!open) throw new Error(`no opening fence at depth ${d}: ${lines.map((l) => `${l.className}|${l.getAttribute('style')}|${!!l.querySelector('.cm-hang')}`).join(' // ')}`);
    const close = lines.filter((l) => depthOf(l) && l.classList.contains('cm-sc-line-fence')).at(-1)!;
    const box = (el: HTMLElement) => { const r = el.getBoundingClientRect(); return { top: r.top, bottom: r.bottom, left: r.left, right: r.right }; };
    const inset = parseFloat(getComputedStyle(open).paddingRight);
    const of = lines.slice(lines.indexOf(open), lines.indexOf(close) + 1);
    return { open: box(open), close: box(close), inset, picked: of.filter((l) => l.classList.contains('cm-sc-picked')).length, count: of.length, boxes: of.map(box), width: innerWidth };
  }, depth);
  return { png, ...info };
}

/** A row's first and last pixel unlike the page's, at `y`. */
const span = (png: ReturnType<typeof pngRows>, y: number) => {
  const bg = png.px(png.w - 1, y).join();
  const xs = Array.from({ length: png.w }, (_, x) => x).filter((x) => png.px(x, y).join() !== bg);
  return xs.length ? { left: xs[0], right: xs.at(-1)! + 1 } : null;
};

for (const width of [1280, 390]) for (const [name, doc, depth] of FIXTURES) test(`a press on ${name}: one rectangle, rail to shade, fence to fence, at ${width}px`, async ({ page }) => {
  await mountCaretMotion(page, doc, { width, height: 900 });
  const before = await look(page, depth);
  await page.locator('.cm-sc-line-fence', { has: page.locator('.cm-hang') }).nth(depth - 1).locator('.cm-hang').first().click();
  await expect(page.locator('.cm-sc-picked').first()).toBeVisible();
  const after = await look(page, depth);
  expect(after.picked, 'every line from fence to fence is picked').toBe(after.count);
  expect(await page.evaluate(() => [...document.querySelectorAll('.cm-selectionBackground')].map((el) => getComputedStyle(el).backgroundColor)), 'no second tint from the selection').not.toContainEqual(expect.stringMatching(/rgba?\((?!0, 0, 0, 0)/));

  const y = (b: { top: number }) => Math.round(b.top) + 1;
  const first = span(after.png, y(after.boxes[0]))!;
  // Left and right edges: the same on every line, so no step at a heading, an empty line, a wrapped line or the closing fence.
  for (const b of after.boxes) {
    const s = span(after.png, y(b))!;
    expect(Math.abs(s.left - first.left), `line at ${Math.round(b.top)}: left edge`).toBeLessThanOrEqual(1);
    expect(Math.abs(s.right - first.right), `line at ${Math.round(b.top)}: right edge`).toBeLessThanOrEqual(1);
  }
  // The right edge is where the shade ends: 8px past the reading column's.
  expect(Math.abs(first.right - (after.open.right - after.inset + 8)), 'right edge 8px past the reading column').toBeLessThanOrEqual(1.5);
  // The left edge is the block's own rail, as it stood before the press.
  const rail = span(before.png, y(before.boxes[0]))!;
  expect(Math.abs(first.left - rail.left), 'left edge at the rail drawn before the press').toBeLessThanOrEqual(depth > 1 ? 6 : 1);
  // Top and bottom: a column inside the rectangle, right of the text, paints every row from the opening line's top to the closing line's bottom.
  const x = first.right - 3, top = Math.round(after.open.top), bottom = Math.round(after.close.bottom);
  const bg = after.png.px(after.png.w - 1, top + 1).join();
  // A picture drawn under its line is a block widget between two lines, not a line: its rows are not the block's to fill.
  const inLine = (y: number) => after.boxes.some((b) => y >= Math.round(b.top) && y < Math.round(b.bottom));
  const rows = Array.from({ length: bottom - top }, (_, i) => !inLine(top + i) || after.png.px(x, top + i).join() !== bg);
  expect(rows.flatMap((r, i) => (r ? [] : [top + i])), `rows with no fill in the column at x=${x}, ${top}..${bottom}`).toEqual([]);
  expect(after.png.px(x, top - 2).join(), 'nothing above the opening line: the pixel is as it was before the press').toBe(before.png.px(x, top - 2).join());
  expect(after.png.px(x, bottom + 2).join(), 'nothing below the closing line: the pixel is as it was before the press').toBe(before.png.px(x, bottom + 2).join());
});

test('the selection stays whole lines from fence to fence, and cut leaves no stray fence', async ({ page }) => {
  await mountCaretMotion(page, NAMELESS, { width: 900, height: 700 });
  await page.locator('.cm-sc-line-fence .cm-hang').first().click();
  expect(await page.evaluate(() => getSelection()?.toString().trim().split('\n').filter(Boolean).at(-1)), 'the closing fence is selected').toBe(':::');
  await page.keyboard.press('Backspace');
  const text = await page.evaluate(() => document.querySelector('.cm-content')!.textContent!);
  expect(text, 'no fence left behind').not.toContain(':::');
  expect(text).toContain('Before.');
  expect(text).toContain('After.');
});

test('an ordinary selection of part of a block keeps the normal selection drawing', async ({ page }) => {
  await mountCaretMotion(page, NAMELESS, { width: 900, height: 700 });
  await page.locator('.cm-line', { hasText: LONG.slice(0, 20) }).first().click();
  await page.keyboard.press('Shift+Home');
  await expect(page.locator('.cm-sc-picked')).toHaveCount(0);
  await expect(page.locator('.cm-sc-block-picked')).toHaveCount(0);
  await expect.poll(() => page.locator('.cm-selectionBackground').count(), 'the usual rectangles').toBeGreaterThan(0);
});

const channel = (v: number) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
const lum = (rgb: number[]) => 0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2]);
const ratio = (a: number[], b: number[]) => { const [hi, lo] = [lum(a), lum(b)].sort((p, q) => q - p); return (hi + 0.05) / (lo + 0.05); };

for (const theme of ['light', 'dark']) test(`text and muted marks read at 4.5:1 on the highlight, ${theme}`, async ({ page }) => {
  await mountCaretMotion(page, NAMELESS, { width: 900, height: 700 });
  await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
  await page.locator('.cm-sc-line-fence .cm-hang').first().click();
  await expect(page.locator('.cm-sc-picked').first()).toBeVisible();
  const png = pngRows(await page.screenshot({ scale: 'css' }));
  const probe = await page.evaluate(() => {
    const colour = (el: Element) => getComputedStyle(el).color.match(/[\d.]+/g)!.map(Number);
    const body = [...document.querySelectorAll('.cm-sc-picked')].find((l) => l.textContent!.startsWith('A line'))!;
    const r = body.getBoundingClientRect();
    return { text: colour(body), mark: colour(document.querySelector('.cm-sc-picked .cm-hang')!), muted: colour(document.querySelector('.cm-sc-picked .cm-sc-delim')!), x: r.right - 40, y: r.top + 1 };
  });
  const fill = png.px(Math.round(probe.x), Math.round(probe.y));
  for (const [what, rgb] of [['text', probe.text], ['hung mark', probe.mark], ['fence delimiter', probe.muted]] as const) {
    expect(ratio(rgb.slice(0, 3), fill), `${what} on ${fill}`).toBeGreaterThanOrEqual(4.5);
  }
});
