import { test, expect } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';

/**
 * RENDER GATE: "no two caret positions look alike"
 * Nothing in
 * the markdown editor hides characters any more, so between any two adjacent
 * characters the caret has a place of its own: the offsets on either side of a
 * link's `](`, a task's `[ ]`, an inline picture's brackets and a comment's
 * markup — the constructs the editor used to replace with a widget — must draw at different x.
 *
 * Runs on the REAL editor (harness/mount-caret-motion.ts), asking CodeMirror
 * itself where it would draw the caret at every offset of the line
 * (`coordsAtPos`), in Chromium and WebKit. The ablation below keeps the harness
 * honest: it builds the bad version (a bare hide) and shows it does collapse two
 * positions onto one pixel, so a green here cannot be vacuous.
 *
 *   npx playwright test --config=playwright/distinct-caret-positions.config.ts
 */

const LINES = [
  'A [link](https://example.com/a) here',
  '- [ ] an open task',
  '- [x] a done task',
  'An inline ![[images/logo.png]] picture and ![alt](images/logo.png) too',
  'A {==span==}{>>the note<<} and a lone {>>note<<} comment',
  'A long link: [docs](https://example.com/a/very/long/path/that/keeps/going/and/going/until/it/must/wrap/at/any/character/to/stay/inside/the/column)',
];
const DOC = ['![[images/logo.png]]', '', ...LINES.flatMap((l) => [l, ''])].join('\n');

for (const line of LINES) {
  test(`every caret position on ${JSON.stringify(line.slice(0, 32))} draws at its own x`, async ({ page }) => {
    await mountCaretMotion(page, DOC);
    const stops = await page.evaluate((text) => {
      const v = window.__view;
      const from = v.state.doc.toString().indexOf(text);
      return Array.from({ length: text.length + 1 }, (_, i) => {
        const c = v.coordsAtPos(from + i, 1);
        return c ? { pos: i, left: c.left, top: c.top } : null;
      });
    }, line);
    const clashes: string[] = [];
    for (let i = 1; i < stops.length; i++) {
      const a = stops[i - 1], b = stops[i];
      if (!a || !b) { clashes.push(`offset ${i}: no coordinates`); continue; }
      if (Math.abs(a.top - b.top) > 2) continue; // a soft wrap: the next row, not the same place
      if (Math.abs(a.left - b.left) < 0.5) clashes.push(`offsets ${a.pos} and ${b.pos} both at x=${b.left.toFixed(1)}`);
    }
    expect(clashes).toEqual([]);
  });
}

test('ABLATION CHECK — hiding "[" with no widget collapses both sides to the same x', async ({ page }) => {
  // The failure mode the rule exists for: a bare `display:none` hide has zero
  // width, so the position before it and after it land on the same pixel — this
  // test documents that this gate CAN see the bug, by building the bad version
  // deliberately and asserting it fails the same check the lines above pass.
  await page.setContent('<!doctype html><body><div id="line">before<span style="display:none">[</span>after</div></body>');
  const [beforeX, afterX] = await page.evaluate(() => {
    const line = document.getElementById('line')!;
    const before = document.createRange();
    before.setStart(line.firstChild!, 6);
    before.collapse(true);
    const after = document.createRange();
    after.setStart(line.lastChild!, 0);
    after.collapse(true);
    return [before.getBoundingClientRect().left, after.getBoundingClientRect().left];
  });
  expect(beforeX).toBeCloseTo(afterX, 0); // proves the ablation IS visible to this harness
});
