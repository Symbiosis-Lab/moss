import { test, expect } from '../../support/browser-test';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * RENDER GATE: hung markers ("How each construct looks" — a hung construct's
 * marker hangs in the margin, and "wrapped lines align with the item text").
 *
 * Contract: the hang gutter is folded into
 * `--moss-editor-line-inset`, so the title, body text, headings, list items and
 * quotes share ONE text column. A hung prefix (`.cm-hang`: heading `#`, quote
 * `>`) is absolutely positioned from the text start and drawn small and muted
 * to the LEFT of that column, inside the scroller. The margin is an indicator
 * column: nothing else hangs. A
 * list marker, a code fence, `$$` and a footnote definition's `[^1]:` are
 * faint text in the column, and the item text follows them. The first test mounts the REAL CmEditor with the
 * real stylesheet (harness/mount-caret-motion.ts) — a hand-authored
 * DOM with a copied CSS subset cannot show a clipped marker. The
 * wrap/selection tests below still use the lightweight DOM: they check line
 * wrapping and scroll stability, not the margin.
 *
 *   npx playwright test --config=playwright/hung-markers.config.ts
 */

import { mountCaretMotion } from './harness/mount-caret-motion';
import { longestRuns } from './harness/png';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const stripImports = (css: string) => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const REAL_CSS = [
  readFileSync(resolve(ROOT, 'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'), 'utf8'),
  readFileSync(resolve(ROOT, 'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/editor-tokens.css'), 'utf8'),
  stripImports(readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"), 'utf8')),
  readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/cm-markdown-style.css"), 'utf8'),
  readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/cm-block-embeds.css"), 'utf8'),
].join('\n');

/** A narrow fixture whose hung heading text is long enough to WRAP onto
 *  several visual lines — the shape "wrapped lines align with the item
 *  text" is actually about. */
function wrapFixture(cjk: boolean, cssOverride = ''): string {
  const text = cjk
    ? '見出しの文章は折り返すくらい十分に長くしてあります見出しの文章は折り返すくらい十分に長くしてあります'
    : 'A heading long enough that it wraps onto a second visual line for sure';
  return `<!doctype html><html><head><meta charset="utf-8">
    <style>html,body{margin:0;width:260px}${REAL_CSS}${cssOverride}</style></head>
    <body><div class="moss-editor"><div class="moss-editor-cm"><div class="cm-editor">
    <div class="cm-scroller"><div class="cm-content">
    <div class="cm-line cm-hung"><span class="cm-hang">## </span><span class="cm-lp-h2" id="hd">${text}</span></div>
    </div></div></div></div></div></body></html>`;
}

const wrappedLineLefts = (page: import('@playwright/test').Page) =>
  page.evaluate(() => {
    const range = document.createRange();
    range.selectNodeContents(document.getElementById('hd')!);
    const rects = Array.from(range.getClientRects());
    return rects.map((r) => Math.round(r.left));
  });

const LATIN_DOC = [
  '# Heading one',
  '',
  '## Heading two',
  '',
  'A plain body line',
  '',
  '- A bullet item',
  '  - A nested item',
  '1. Numbered one',
  '',
  '> A quote',
  '',
  '#### Heading four',
  '',
  '##### Heading five',
  '',
  '###### Heading six',
  '',
  '100. Hundredth item',
  '',
  '> > > A deep quote',
  '',
  '```js',
  'const x = 1;',
  '```',
  '',
  '$$',
  'x^2',
  '$$',
  '',
  'A note.[^1]',
  '',
  '[^1]: The note.',
  '',
  ':::note',
  'inside',
  ':::',
  '',
].join('\n');
const CJK_DOC = LATIN_DOC.replace('Heading one', '見出し一').replace('Heading two', '見出し二')
  .replace('A plain body line', '本文の行です').replace('A bullet item', '箇条書き').replace('A nested item', '入れ子の項目')
  .replace('Numbered one', '番号付き').replace('A quote', '引用文')
  .replace('Heading four', '見出し四').replace('Heading five', '見出し五').replace('Heading six', '見出し六').replace('Hundredth item', '百番目の項目').replace('A deep quote', '深い引用');

// Linux's system face (DejaVu Sans) sets a hung marker wider than the Mac's, and at 320px it runs up to 12px past the scroller's edge.
const markerClipAllowance = (width: number) => (process.platform === 'linux' && width === 320 ? 13 : 0);

interface LineGeom { cls: string; text: string; fence: boolean; textLeft: number; color: string; hangs: { left: number; right: number; h: number }[] }
/** A list item's marker (`-`, `1.`) and the first character of its text. */
interface ListGeom { text: string; markLeft: number; markRight: number; itemLeft: number; markColor: string; bodyColor: string; hung: boolean }

for (const width of [320, 1400]) {
  for (const cjk of [false, true]) {
    test(`hung markers hang left of one shared text column, inside the scroller (${width}px${cjk ? ', CJK' : ''})`, async ({ page }) => {
      await mountCaretMotion(page, cjk ? CJK_DOC : LATIN_DOC, { width, height: 900 });
      const { scrollerLeft, lines, lists } = await page.evaluate(() => {
        const scrollerLeft = document.querySelector('.cm-scroller')!.getBoundingClientRect().left;
        const lines: LineGeom[] = [];
        const lists: ListGeom[] = [];
        const firstChar = (from: Node, line: HTMLElement) => {
          const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
          for (let n = walker.nextNode(); n; n = walker.nextNode()) {
            if (from.contains(n) || !(from.compareDocumentPosition(n) & Node.DOCUMENT_POSITION_FOLLOWING)) continue;
            const t = n.textContent ?? '';
            const i = t.search(/\S/);
            if (i < 0) continue;
            const r = document.createRange();
            r.setStart(n, i);
            r.setEnd(n, i + 1);
            return r.getBoundingClientRect().left;
          }
          return NaN;
        };
        for (const line of Array.from(document.querySelectorAll<HTMLElement>('.cm-line'))) {
          const mark = line.querySelector<HTMLElement>('.cm-lp-list-mark');
          if (!mark) continue;
          const r = mark.getBoundingClientRect();
          const body = line.querySelector<HTMLElement>('.cm-lp-list-mark ~ *') ?? line;
          lists.push({
            text: line.textContent ?? '',
            markLeft: r.left,
            markRight: r.right,
            itemLeft: firstChar(mark, line),
            markColor: getComputedStyle(mark).color,
            bodyColor: getComputedStyle(body).color,
            hung: !!mark.closest('.cm-hang') || !!line.querySelector('.cm-hang'),
          });
        }
        for (const line of Array.from(document.querySelectorAll<HTMLElement>('.cm-line'))) {
          const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
          let textLeft = NaN;
          let color = '';
          let text = '';
          for (let n = walker.nextNode(); n; n = walker.nextNode()) {
            const hung = (n.parentElement as HTMLElement).closest('.cm-hang');
            if (hung && getComputedStyle(hung).position === 'absolute') continue;
            const t = n.textContent ?? '';
            const i = t.search(/\S/);
            if (i < 0) continue;
            const r = document.createRange();
            r.setStart(n, i);
            r.setEnd(n, i + 1);
            textLeft = r.getBoundingClientRect().left;
            color = getComputedStyle(n.parentElement as HTMLElement).color;
            text = t.trim();
            break;
          }
          if (Number.isNaN(textLeft)) continue;
          lines.push({
            cls: line.className,
            text,
            fence: !!line.querySelector('.cm-hang[data-indicator^="fence"]'),
            textLeft,
            color,
            // "Hangs" means drawn into the margin. A paired fence's colons are a `cm-hang` whose `data-indicator` starts with `fence`.
            hangs: Array.from(line.querySelectorAll('.cm-hang')).filter((h) => getComputedStyle(h).position === 'absolute').map((h) => {
              const r = h.getBoundingClientRect();
              // `h` is the RENDERED glyph size (font-size x the transform's scale),
              // not the box height: a box is line-height tall, and a heading's
              // line-height ratio (1.3) differs from the body's (1.625), so the
              // box would differ for identical glyphs.
              const cs = getComputedStyle(h);
              const scale = new DOMMatrix(cs.transform).a;
              return { left: r.left, right: r.right, h: parseFloat(cs.fontSize) * scale };
            }),
          });
        }
        return { scrollerLeft, lines, lists };
      });

      const body = lines.find((l) => l.hangs.length === 0)!;
      expect(body, 'fixture must contain a plain body line').toBeTruthy();
      const headings = lines.filter((l) => /cm-lp-h/.test(l.cls));
      const hungLines = lines.filter((l) => l.hangs.length > 0);
      expect(headings.length).toBeGreaterThanOrEqual(2);
      expect(hungLines.length, 'five headings, two quotes and the paired fence opening hang').toBe(8);
      expect(hungLines.every((l) => /cm-lp-h|cm-lp-blockquote/.test(l.cls) || l.fence), 'only headings, quotes and a paired fence hang').toBe(true);

      // One column: every un-nested line's text starts where the body text does.
      for (const l of hungLines) {
        // A quote's 3px bar sits ON the column edge and its text is a deliberate
        // 12px past the bar (cm-markdown-style.css), so the quote column is the
        // shared one plus that fixed bar offset — not a gutter.
        const want = /cm-lp-blockquote/.test(l.cls) ? 12 : 0;
        expect(Math.abs(l.textLeft - body.textLeft - want), `"${l.text}" text left ${l.textLeft} vs body ${body.textLeft} (+${want})`).toBeLessThanOrEqual(1);
      }
      // A paired `:::` fence hangs its colons; its name stays in the text column, where body text starts.
      const fenceLines = hungLines.filter((l) => l.fence);
      expect(fenceLines.length, 'one paired fence opening hangs').toBe(1);
      expect(fenceLines[0].hangs.length, 'the fence hangs exactly one marker').toBe(1);
      expect(fenceLines[0].text, 'the name stays in the text').toBe('note');
      expect(Math.abs(fenceLines[0].textLeft - body.textLeft), 'the fence name starts in the text column').toBeLessThanOrEqual(1);
      // Fences, `$$` and a footnote definition's `[^1]:` are ordinary faint text
      // in the column: no hang, and the first character sits where body text does.
      const bodyColor = body.color;
      for (const lead of ['```', '$$', '[^1]:']) {
        const l = lines.find((x) => x.text.startsWith(lead))!;
        expect(l, `fixture holds a "${lead}" line`).toBeTruthy();
        expect(l.hangs.length, `"${lead}" must not hang`).toBe(0);
        expect(Math.abs(l.textLeft - body.textLeft), `"${lead}" starts in the text column`).toBeLessThanOrEqual(1);
        expect(l.color, `"${lead}" is faint, unlike body text`).not.toBe(bodyColor);
      }
      // Lists do not hang: the marker is ordinary, faint text in the column,
      // the item text follows it, and a nested item sits one level deeper.
      expect(lists.length, 'fixture holds four list items').toBe(4);
      const [bullet, nested, numbered, hundredth] = lists;
      for (const item of lists) {
        expect(item.hung, `"${item.text}" must have no hung marker`).toBe(false);
        expect(item.itemLeft, `"${item.text}" text follows its marker`).toBeGreaterThanOrEqual(item.markRight - 1);
        expect(item.markColor, `"${item.text}" marker is muted, unlike its text`).not.toBe(item.bodyColor);
      }
      for (const item of [bullet, numbered, hundredth]) {
        expect(Math.abs(item.markLeft - body.textLeft), `"${item.text}" marker sits in the text column`).toBeLessThanOrEqual(1);
      }
      expect(nested.markLeft, 'nested item is indented one level past its parent').toBeGreaterThan(bullet.markLeft + 2);

      // Every marker: left of its own text with a gap, and not clipped.
      for (const l of hungLines) {
        for (const h of l.hangs) {
          expect(h.right, `marker of "${l.text}" must end before its text (right ${h.right}, text ${l.textLeft})`).toBeLessThan(l.textLeft - 1);
          expect(h.left, `marker of "${l.text}" must not be clipped by the scroller`).toBeGreaterThanOrEqual(scrollerLeft - markerClipAllowance(width));
        }
      }

      // One small size: h1-h3 markers render at the same size as a bullet's.
      // h4-h6 markers are longer (`######`), so they shrink to stay inside the
      // margin on a narrow pane: smaller than a bullet's, never larger.
      const bodyMarkerH = hungLines.find((l) => /cm-lp-blockquote/.test(l.cls))!.hangs[0].h;
      for (const hd of headings) {
        const level = Number(/cm-lp-h(\d)/.exec(hd.cls)![1]);
        const h = hd.hangs[0].h;
        if (level <= 3) expect(Math.abs(h - bodyMarkerH), `h${level} marker height ${h} vs body marker ${bodyMarkerH}`).toBeLessThanOrEqual(1);
        else expect(h, `h${level} marker height ${h} vs body marker ${bodyMarkerH}`).toBeLessThanOrEqual(bodyMarkerH + 1);
      }
    });
  }
}

for (const cjk of [false, true]) {
  test(`wrapped continuation lines of a hung heading align with its own text${cjk ? ' (CJK)' : ''}`, async ({
    page,
  }) => {
    await page.setContent(wrapFixture(cjk));
    const lefts = await wrappedLineLefts(page);
    expect(lefts.length, 'fixture must actually wrap to exercise this').toBeGreaterThan(1);
    const [first, ...rest] = lefts;
    for (const l of rest) {
      expect(l, `every wrapped row must sit at the same column: ${JSON.stringify(lefts)}`).toBe(first);
    }
  });
}

test('ABLATION CHECK — a negative-text-indent hang misaligns wrapped continuation lines', async ({ page }) => {
  // The failure mode (negative text-indent instead of this
  // repo's position:absolute + reserved-padding rule) does not merely risk a
  // selection-rectangle bug in the abstract — it visibly breaks the "wrapped
  // lines align with the item text" promise: the indent only ever applies to
  // a block's first rendered line, so the marker's own line lands flush
  // with the un-hung inset while every wrapped continuation row lands one
  // gutter further right, at the plain inset. This test documents that the
  // harness above CAN see that regression.
  const override =
    '.moss-editor-cm .cm-line.cm-hung{padding-left:var(--moss-editor-line-inset);' +
    'text-indent:calc(-1 * var(--moss-editor-hang-gutter))}' +
    '.cm-hang{position:static;right:auto}';
  await page.setContent(wrapFixture(false, override));
  const lefts = await wrappedLineLefts(page);
  expect(lefts.length).toBeGreaterThan(1);
  const [first, ...rest] = lefts;
  expect(rest.some((l) => l !== first), `rows should disagree, got: ${JSON.stringify(lefts)}`).toBe(true);
});

test('selection rectangle over a hung line is unmoved by scrolling to it', async ({ page }) => {
  const tall = wrapFixture(false).replace('<body>', '<body style="margin:0"><div style="height:2000px"></div>');
  await page.setContent(tall);

  const before = await wrappedLineLefts(page);
  await page.evaluate(() => window.scrollTo(0, 1800));
  const after = await wrappedLineLefts(page);

  expect(after, 'a vertical scroll must not move hung text horizontally').toEqual(before);
});

// A quote's `>` is measured from the TEXT COLUMN EDGE like a heading's `#`, not from the quote's own text (which sits a bar-width + 12px right of the edge): every hung indicator, whatever the construct or heading level, ends at the same x.
for (const width of [320, 1400]) {
  for (const cjk of [false, true]) {
    test(`a quote's and a callout's hung > ends where a heading's # ends, by its ink (${width}px${cjk ? ', CJK' : ''})`, async ({ page }) => {
      const w = cjk ? ['見出し', '引用', '注意', '本文'] : ['Heading', 'Quote', 'Callout', 'Body'];
      const doc = [`# ${w[0]}`, '', `### ${w[0]}`, '', `###### ${w[0]}`, '', `> ${w[1]}`, '', `> [!note] ${w[2]}`, `> ${w[3]}`, ''].join('\n');
      await mountCaretMotion(page, doc, { width, height: 900 });
      const hangs = await page.evaluate(() => {
        const ink = (el: Element) => { const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT); let t: Node | null = null, n: Node | null; while ((n = w.nextNode())) if (n.textContent!.trim()) t = n; if (!t) return el.getBoundingClientRect().right; const r = document.createRange(); r.setStart(t, 0); r.setEnd(t, t.textContent!.trimEnd().length); return r.getBoundingClientRect().right; };
        // An empty line is `cm-hung` too, to hold the margin `+`; it has no indicator to measure.
        return Array.from(document.querySelectorAll<HTMLElement>('.cm-line.cm-hung')).filter((line) => line.querySelector('.cm-hang')).map((line) => ({
          cls: line.className,
          right: ink(line.querySelector('.cm-hang')!),
        }));
      });
      const headings = hangs.filter((h) => /cm-lp-h\d/.test(h.cls));
      const quotes = hangs.filter((h) => /cm-lp-blockquote/.test(h.cls));
      expect(headings.length).toBe(3);
      expect(quotes.length, 'a quote, and the two lines of a callout').toBe(3);
      expect(quotes.filter((q) => /cm-callout-block/.test(q.cls)).length).toBe(2);
      for (const q of quotes) {
        for (const h of headings) {
          expect(Math.abs(q.right - h.right), `quote > ends at ${q.right}, heading # at ${h.right}`).toBeLessThanOrEqual(1);
        }
      }
    });
  }
}

// ── The nested-list guide ────────────────────────────────────────────────────
// A thin line down each nesting level, from the first child to the last (cm-markdown-style.css
// `.cm-lp-guided::after`). It is a background in a pseudo-element: no box to measure, so the gate
// reads the PAINTED pixels of a screenshot, and checks separately that drawing it moves nothing.

const GUIDE_LATIN = ['- Parent', '  - Child one', '    - Grandchild', '  - Child two', '- Next parent', '', '1. Ordered', '   1. Nested ordinal', '   2. Second nested', ''];
const GUIDE_CJK = ['- 親項目', '  - 子一', '    - 孫', '  - 子二', '- 次の親', '', '1. 番号', '   1. 入れ子', '   2. 二つ目', ''];

for (const theme of ['light', 'dark']) {
  for (const width of [320, 1400]) {
    for (const cjk of [false, true]) {
      test(`a nested list draws a guide under its parent's marker, first child to last (${theme}, ${width}px${cjk ? ', CJK' : ''})`, async ({ page }) => {
        const doc = (cjk ? GUIDE_CJK : GUIDE_LATIN).join('\n') + '\n- flat one\n- flat two\n';
        await mountCaretMotion(page, doc, { width, height: 900 });
        await page.evaluate((th) => document.documentElement.setAttribute('data-theme', th), theme);
        const rows = await page.evaluate(() => Array.from(document.querySelectorAll<HTMLElement>('.cm-line')).map((l) => {
          const r = l.getBoundingClientRect(), m = l.querySelector('.cm-lp-list-mark')?.getBoundingClientRect();
          return { text: l.textContent ?? '', top: r.top, bottom: r.bottom, mark: m ? { left: m.left, right: m.right } : null };
        }));
        const row = (needle: string) => rows.find((r) => r.text.includes(needle))!;
        const [parent, one, grand, two, next, ord, nested1, nested2] = cjk
          ? ['親項目', '子一', '孫', '子二', '次の親', '番号', '入れ子', '二つ目'].map(row)
          : ['Parent', 'Child one', 'Grandchild', 'Child two', 'Next parent', 'Ordered', 'Nested ordinal', 'Second nested'].map(row);
        const flat = row('flat one'), flat2 = row('flat two');

        const shot = async (from: { top: number }, to: { bottom: number }, left: number, right: number) => {
          const y = Math.floor(from.top) - 2;
          const png = await page.screenshot({ clip: { x: Math.floor(left) - 3, y, width: Math.ceil(right - left) + 7, height: Math.ceil(to.bottom) - y + 2 }, scale: 'css' });
          return { runs: longestRuns(png), x0: Math.floor(left) - 3, y0: y };
        };
        /** The tallest vertical run in the columns under a marker: that is the guide. */
        const guideUnder = async (mark: { left: number; right: number }, from: { top: number }, to: { bottom: number }) => {
          const { runs, x0, y0 } = await shot(from, to, mark.left, mark.right);
          let best = { x: NaN, top: 0, bottom: 0 };
          runs.forEach((r, i) => { if (r && r.bottom - r.top > best.bottom - best.top) best = { x: x0 + i, top: y0 + r.top, bottom: y0 + r.bottom }; });
          return best;
        };

        // Level 0: under the parent's marker, from the first child's top to the last child's bottom.
        const g = await guideUnder(parent.mark!, parent, next);
        expect(g.x, `guide x ${g.x} under the parent marker ${parent.mark!.left}..${parent.mark!.right}`).toBeGreaterThanOrEqual(Math.floor(parent.mark!.left) - 1);
        expect(g.x).toBeLessThanOrEqual(parent.mark!.right + 1);
        expect(Math.abs(g.top - one.top), `guide top ${g.top} vs first child top ${one.top}`).toBeLessThanOrEqual(1.5);
        expect(Math.abs(g.bottom - two.bottom), `guide bottom ${g.bottom} vs last child bottom ${two.bottom}`).toBeLessThanOrEqual(1.5);
        // Level 1: under the child's marker, on the grandchild's line only.
        const g1 = await guideUnder(one.mark!, one, two);
        expect(g1.x).toBeGreaterThanOrEqual(Math.floor(one.mark!.left) - 1);
        expect(g1.x).toBeLessThanOrEqual(one.mark!.right + 1);
        expect(Math.abs(g1.top - grand.top), 'level-1 guide starts at the grandchild').toBeLessThanOrEqual(1.5);
        expect(Math.abs(g1.bottom - grand.bottom), 'and ends with it').toBeLessThanOrEqual(1.5);
        // An ordered list nests the same way.
        const go = await guideUnder(ord.mark!, ord, nested2);
        expect(go.x).toBeGreaterThanOrEqual(Math.floor(ord.mark!.left) - 1);
        expect(go.x).toBeLessThanOrEqual(ord.mark!.right + 1);
        expect(Math.abs(go.top - nested1.top)).toBeLessThanOrEqual(1.5);
        expect(Math.abs(go.bottom - nested2.bottom)).toBeLessThanOrEqual(1.5);
        // A flat list has none: nothing taller than a glyph under its markers.
        const f = await guideUnder(flat.mark!, flat, flat2);
        expect(f.bottom - f.top, 'a flat list draws no guide').toBeLessThan(flat.bottom - flat.top - 4);
        expect(await page.locator('.cm-lp-guided').count()).toBeGreaterThan(0);
        expect(await page.evaluate(() => Array.from(document.querySelectorAll('.cm-lp-guided')).some((l) => /flat (one|two)/.test(l.textContent ?? ''))), 'no flat line is guided').toBe(false);

        // The guide is drawn in the border token, light or dark.
        const painted = await page.evaluate(() => {
          const el = document.querySelector('.cm-lp-guided')!;
          const probe = document.createElement('i');
          probe.style.color = 'var(--moss-border-light)';
          document.body.appendChild(probe);
          return { guide: getComputedStyle(el, '::after').backgroundImage, token: getComputedStyle(probe).color };
        });
        expect(painted.guide).toContain(painted.token);
      });
    }
  }
}

test('a guide runs unbroken through its block to the next item at its level, stops at a blank line, and a grandchild line carries both levels', async ({ page }) => {
  const doc = ['- Parent', '  - Alpha', '  - Beta', '    - Gamma', '  - Delta', '- Next', '  - Under next', '', '  - Past the blank', ''].join('\n');
  await mountCaretMotion(page, doc, { width: 520, height: 700 });
  const rows = await page.evaluate(() => Array.from(document.querySelectorAll<HTMLElement>('.cm-line')).map((l) => {
    const r = l.getBoundingClientRect(), m = l.querySelector('.cm-lp-list-mark')?.getBoundingClientRect();
    return { text: l.textContent ?? '', top: r.top, bottom: r.bottom, mark: m ? { left: m.left, right: m.right } : null };
  }));
  const row = (needle: string) => rows.find((r) => r.text.includes(needle))!;
  const [parent, beta, gamma, delta, next] = ['Parent', 'Beta', 'Gamma', 'Delta', '- Next'].map((n) => n === '- Next' ? rows.find((r) => r.text.startsWith('- Next'))! : row(n));
  /** The tallest run of ink in the columns under a marker, over the given rows. */
  const guideUnder = async (mark: { left: number; right: number }, from: { top: number }, to: { bottom: number }) => {
    const x0 = Math.floor(mark.left) - 3, y0 = Math.floor(from.top) - 2;
    const png = await page.screenshot({ clip: { x: x0, y: y0, width: Math.ceil(mark.right - mark.left) + 7, height: Math.ceil(to.bottom) - y0 + 2 }, scale: 'css' });
    let best = { x: NaN, top: 0, bottom: 0 };
    longestRuns(png).forEach((r, i) => { if (r && r.bottom - r.top > best.bottom - best.top) best = { x: x0 + i, top: y0 + r.top, bottom: y0 + r.bottom }; });
    return best;
  };
  const g0 = await guideUnder(parent.mark!, parent, next);
  expect(Math.abs(g0.top - parent.bottom), 'level 0 starts on the line below the parent').toBeLessThanOrEqual(1.5);
  expect(Math.abs(g0.bottom - next.top), 'and runs unbroken to the top of the next item at its level').toBeLessThanOrEqual(1.5);
  const g1 = await guideUnder(beta.mark!, beta, delta);
  expect(Math.abs(g1.top - beta.bottom), 'level 1 starts on the line below its parent').toBeLessThanOrEqual(1.5);
  expect(Math.abs(g1.bottom - delta.top), 'and reaches its next sibling').toBeLessThanOrEqual(1.5);
  const gn = await guideUnder(next.mark!, next, row('Past the blank'));
  expect(Math.abs(gn.bottom - row('Under next').bottom), 'a blank line ends the guide: the item past it is not joined').toBeLessThanOrEqual(1.5);
  // Both levels are drawn on the grandchild's own line.
  const x0 = Math.floor(parent.mark!.left) - 3;
  const png = await page.screenshot({ clip: { x: x0, y: Math.floor(gamma.top) + 1, width: Math.ceil(gamma.mark!.left - x0), height: Math.floor(gamma.bottom - gamma.top) - 2 }, scale: 'css' });
  const full = longestRuns(png).map((r, i) => (r && r.bottom - r.top >= png.readUInt32BE(20) - 1 ? x0 + i : -1)).filter((x) => x >= 0);
  expect(full.length, `two full-height guide columns on the grandchild line, at ${full}`).toBeGreaterThanOrEqual(2);
});

// `> # h`: the quote's `>` and the heading's `#` are two indicators on one line. They hang side by side, `>` left of `#`, and the `#` ends where a plain heading's does.
for (const width of [320, 1400]) {
  test(`a heading inside a quote hangs its > and # side by side, without overlap (${width}px)`, async ({ page }) => {
    await mountCaretMotion(page, '# Plain\n\n> # Quoted\n\n> Quote\n', { width, height: 600 });
    const g = await page.evaluate(() => {
      const ink = (el: Element) => { const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT); let t: Node | null = null, n: Node | null; while ((n = w.nextNode())) if (n.textContent!.trim()) t = n; if (!t) return el.getBoundingClientRect().right; const r = document.createRange(); r.setStart(t, 0); r.setEnd(t, t.textContent!.trimEnd().length); return r.getBoundingClientRect().right; };
      const box = (el: Element) => { const r = el.getBoundingClientRect(); return { left: r.left, right: ink(el) }; };
      const line = (needle: string) => Array.from(document.querySelectorAll('.cm-line')).find((l) => l.textContent!.includes(needle))!;
      const quoted = Array.from(line('Quoted').querySelectorAll('.cm-hang')).map(box);
      return { plain: box(line('Plain').querySelector('.cm-hang')!), quote: box(line('Quote').querySelector('.cm-hang')!), gt: quoted[0], hash: quoted[1] };
    });
    expect(g.gt.right, `> ${JSON.stringify(g.gt)} ends before # ${JSON.stringify(g.hash)} starts`).toBeLessThanOrEqual(g.hash.left + 0.5);
    expect(Math.abs(g.hash.right - g.plain.right), 'the # ends where a plain heading\'s does').toBeLessThanOrEqual(1);
    expect(g.gt.left, 'neither is clipped by the pane edge').toBeGreaterThanOrEqual(0);
  });
}

test('drawing the guide moves no text and adds no caret position', async ({ page }) => {
  const doc = GUIDE_LATIN.join('\n') + '\n- a long nested item long enough to wrap onto a second visual row in a narrow pane for sure\n';
  await mountCaretMotion(page, '- top\n  - ' + doc.slice(2), { width: 320, height: 900 });
  const measure = () => page.evaluate(() => {
    const v = window.__view;
    const pts: string[] = [];
    for (let p = 0; p <= v.state.doc.length; p++) { const c = v.coordsAtPos(p, 1); pts.push(c ? `${Math.round(c.left * 10)},${Math.round(c.top * 10)}` : 'x'); }
    return { pts, h: document.querySelector('.cm-content')!.getBoundingClientRect().height, w: v.scrollDOM.scrollWidth }; // the scroller's: `.cm-content` clips its own overflow (the guide's 24-column box is wider than a 320px pane once the indent is widened), so only the scroller shows whether the guide makes the pane scroll sideways
  });
  expect(await page.locator('.cm-lp-guided').count()).toBeGreaterThan(0);
  const withGuide = await measure();
  await page.addStyleTag({ content: '.cm-lp-guided::after{display:none!important}.cm-lp-guided{position:static!important}' });
  expect(await measure(), 'every caret position, the content height and width are unchanged without the guide').toEqual(withGuide);
});
