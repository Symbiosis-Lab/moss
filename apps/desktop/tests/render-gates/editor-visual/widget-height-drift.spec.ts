import { test, expect } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

// ── The block-widget height-map invariant ────────────────────────────────────
//
// CM6 measures every block's height with `getBoundingClientRect()`, which
// returns the BORDER BOX — vertical CSS *margins* are invisible to it
// (@codemirror/view measureVisibleLineHeights; the API docs state the rule
// outright: "block-level decorations should not have vertical margins").
//
// A block widget carrying `margin-block` therefore occupies more real layout
// height than CM6's height map records, and the error ACCUMULATES down the
// document. Once it exceeds ~half a line height everything below is off by a
// line, because BOTH of the editor's vertical-mapping paths consult that map:
//
//   - clicks   → posAtCoords(precise=false) → elementAtHeight → pure height map
//   - Arrow↑/↓ → moveVertically, whose probe validation rejects undershoot but
//                never overshoot
//
// User-visible symptom: clicking a heading puts the caret one line BELOW it; ArrowDown
// skips the blank line under it.
// Cause: block-widget margins made the estimated height drift from the measured one.
//
// This gate is deliberately written against the OBSERVABLE contract (a click
// lands in the block you clicked; ArrowDown never steps over a text line) plus
// the underlying geometry invariant, so it stays meaningful if the CSS is
// restructured. Any future vertical spacing on a block widget must live INSIDE
// the widget root's border box (padding/border), never in margin.

const HARNESS = process.env.MOSS_HARNESS_URL ?? ARTICLE_URL;

// Every kind of block widget the editor renders (a picture or player drawn
// below its own source line), repeated enough times that a per-widget error of
// a few px accumulates past half a line height. (`---` and a table are plain
// source lines — they cannot drift the map and stay in the fixture as
// realistic surrounding TEXT content.)
const UNIT = `## Section N

prose before the media

![](assets/photo-N.jpg)

![[audio/track-N.mp3]]

| col a | col b |
| ----- | ----- |
| one   | two   |

---

### *Heading After Widgets N*

prose after the heading

`;

let DOC = '';
for (let i = 0; i < 6; i++) DOC += UNIT.replace(/N/g, String(i));

interface Row {
  n: number;
  text: string;
  /** Height-map block this line belongs to (multi-line for replaced ranges). */
  blockFrom: number;
  /** Block a click at this line's own vertical centre resolves into. */
  clickBlock: number | null;
  /** Block ArrowDown from this line lands in. */
  downBlock: number;
}

interface Geom {
  n: number;
  /** DOM top of this line's `.cm-line`, minus the height map's top for it. */
  offset: number;
}

async function probe(page: import('@playwright/test').Page) {
  return page.evaluate(() => {
    const view = (window as { __harness?: { view: any } }).__harness!.view;
    const doc = view.state.doc;
    const EditorSelection = view.state.selection.constructor as any;
    const docTop = view.contentDOM.getBoundingClientRect().top;

    const rows: Row[] = [];
    const geom: Geom[] = [];
    const blocks: { from: number; type: number }[] = view.viewportLineBlocks.map(
      (b: any) => ({ from: b.from, type: b.type }),
    );

    for (let n = 1; n <= doc.lines; n++) {
      const line = doc.line(n);
      const c = view.coordsAtPos(line.from);
      if (!c) continue; // outside the rendered viewport

      // ── Geometry: what the browser laid out vs what CM6 recorded.
      // Only `.cm-line` elements are compared — they map 1:1 onto Text blocks,
      // so no alignment guesswork is needed. A block widget whose height CM6
      // under-records still shows up here: every line BELOW it shifts, so the
      // per-line offset stops being constant.
      const node = view.domAtPos(line.from).node;
      const el = (node.nodeType === 1 ? node : node.parentElement) as HTMLElement | null;
      const lineEl = el?.closest('.cm-line') as HTMLElement | null;
      const block = view.lineBlockAt(line.from);
      if (lineEl) {
        geom.push({ n, offset: lineEl.getBoundingClientRect().top - docTop - block.top });
      }

      // ── Behaviour: where a click and ArrowDown actually land.
      const p = view.posAtCoords({ x: c.left + 2, y: (c.top + c.bottom) / 2 });
      rows.push({
        n,
        text: line.text.slice(0, 30),
        blockFrom: block.from,
        clickBlock: p == null ? null : view.lineBlockAt(p).from,
        downBlock: view.lineBlockAt(
          view.moveVertically(EditorSelection.cursor(line.from), true).head,
        ).from,
      });
    }

    return { rows, geom, blocks };
  }) as Promise<{ rows: Row[]; geom: Geom[]; blocks: { from: number; type: number }[] }>;
}

test('block widgets do not drift CM6 height map: clicks and ArrowDown stay on-line', async ({ page }) => {
  await page.goto(HARNESS);
  await page.waitForFunction(() => Boolean((window as { __harness?: unknown }).__harness));
  await page.evaluate((d) => (window as { __harness?: { setContent: (t: string) => void } }).__harness!.setContent(d), DOC);
  // Reference resolution is a 100ms-debounced async batch; widgets appear after it lands.
  await page.waitForFunction(
    () => document.querySelectorAll('.cm-lp-image-row').length > 0,
    undefined,
    { timeout: 10000 },
  );
  await page.waitForTimeout(400);

  // The fixture must actually exercise every BLOCK-widget shape, or this gate
  // would silently pass on a document with nothing to drift. `.cm-lp-image-row`
  // is the shared root of images AND media, so it is not evidence that images
  // rendered — assert the image block itself.
  const widgets = await page.evaluate(() => ({
    imageBlocks: document.querySelectorAll('.cm-lp-image-block').length,
    audioPlayers: document.querySelectorAll('.cm-media-embed-player').length,
  }));
  expect(widgets.imageBlocks, 'fixture renders block images').toBeGreaterThan(1);
  expect(widgets.audioPlayers, 'fixture renders native audio players').toBeGreaterThan(1);

  const { rows, geom, blocks } = await probe(page);
  expect(rows.length, 'probed a meaningful number of lines').toBeGreaterThan(20);
  expect(geom.length, 'measured a meaningful number of text lines').toBeGreaterThan(20);
  // Rows drop out of an assertion when a lookup returns null. Floor the count
  // that each assertion actually examines, so a degraded harness (posAtCoords
  // returning null broadly) fails loudly instead of passing vacuously.
  expect(
    rows.filter((r) => r.clickBlock !== null).length,
    'click assertion must examine a meaningful number of lines',
  ).toBeGreaterThan(20);

  // ── The root-cause invariant ───────────────────────────────────────────────
  // Each line's DOM top sits a FIXED distance (the content padding) below the
  // top the height map records for it. Any height CM6 failed to record — a
  // vertical margin on a block widget above — pushes every later line further
  // down in the DOM while the height map stays put, so the offset stops being
  // constant and the error compounds. The margin need not be visible on the
  // widget root to do this: margins on a widget's CHILD collapse through a
  // root that has no padding/border, leaving the root reporting margin: 0.
  const offsets = geom.map((g) => g.offset);
  const spread = Math.max(...offsets) - Math.min(...offsets);
  const drifted = geom.filter((g) => Math.abs(g.offset - offsets[0]) > 0.5).slice(0, 5);
  expect(
    spread,
    `DOM-to-height-map offset must be constant down the document; first drifting lines: ${
      drifted.map((g) => `L${g.n} ${(g.offset - offsets[0]).toFixed(2)}px`).join(', ') || 'none'
    }`,
  ).toBeLessThan(0.5);

  // ── The observable contract ────────────────────────────────────────────────
  const index = new Map(blocks.map((b, i) => [b.from, i]));

  // Clicking a line's own vertical centre must land in that line's own block.
  const clickMismaps = rows.filter((r) => r.clickBlock !== null && r.clickBlock !== r.blockFrom);

  // ArrowDown must never step OVER a text line. A picture or player is a
  // block widget BELOW its source line (nothing is replaced), so the source
  // line is a caret position of its own and the line after the picture is the
  // next stop: there is no exemption.
  const nextStop = (i: number) => i + 1;
  let arrowsExamined = 0;
  const arrowSkips = rows.filter((r) => {
    const i = index.get(r.blockFrom);
    const landed = index.get(r.downBlock);
    if (i == null || landed == null) return false;
    arrowsExamined++;
    return landed > nextStop(i);
  });
  expect(arrowsExamined, 'ArrowDown assertion must examine a meaningful number of lines').toBeGreaterThan(20);

  const detail = (label: string, rs: Row[]) =>
    rs
      .slice(0, 8)
      .map((r) => {
        const got = label === 'CLICK' ? r.clickBlock : r.downBlock;
        return `  ${label} line ${r.n} ${JSON.stringify(r.text)} -> block@${got} (own block@${r.blockFrom})`;
      })
      .join('\n');

  expect(
    clickMismaps,
    `clicking a line must put the caret in THAT line's block (height-map spread ${spread.toFixed(2)}px)\n${detail('CLICK', clickMismaps)}`,
  ).toHaveLength(0);

  expect(
    arrowSkips,
    `ArrowDown must never step over a text line (height-map spread ${spread.toFixed(2)}px)\n${detail('DOWN', arrowSkips)}`,
  ).toHaveLength(0);
});
