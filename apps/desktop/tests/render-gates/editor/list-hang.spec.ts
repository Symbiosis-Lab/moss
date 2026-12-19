import { test, expect, type Page } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';
import { longestRuns } from './harness/png';

/**
 * RENDER GATE: a list item's wrapped rows hang under its text
 * (cm-lists.ts).
 *
 * Every visual row of an item's text — wrapped rows, a continuation line, a lazy
 * line — starts where the first row's text starts, after `- `, `1. `, `- [ ] `
 * and its indent. Without it a wrapped row sits left of its own marker and the
 * nested-list guide (it runs at the parent marker's x) crosses the glyphs of
 * those rows. The hang is a border plus a negative-margin prefix mark, never
 * negative text-indent or line padding: CodeMirror reads both off the first
 * rendered line to place every selection rectangle, so the gate also selects
 * across a wrapped item after the document has scrolled 2000px.
 *
 * The real editor and the real stylesheet (harness/mount-caret-motion.ts), in
 * Chromium and WebKit.
 *
 *   npx playwright test --config=playwright/hung-markers.config.ts list-hang
 */

interface Glyph { ch: string; i: number; left: number; right: number; top: number; bottom: number }
declare global { interface Window { __glyphs: (line: HTMLElement) => Glyph[] } }

/** Every non-space character of every `.cm-line`, as the advance box the browser lays it out in. */
async function installGlyphs(page: Page) {
  // The parser decorates lists in chunks and the prefixes are measured after: wait until the hung lines and the widths have stopped changing.
  await page.evaluate(() => new Promise<void>((done) => {
    const sig = () => {
      const cs = getComputedStyle(document.querySelector('.cm-content')!);
      const missing = Array.from(document.querySelectorAll<HTMLElement>('.cm-li-pfx')).filter((e) => cs.getPropertyValue('--lpw-' + [...e.dataset.lpk!].map((c) => c.codePointAt(0)!.toString(36)).join('_')) === '').length;
      return `${document.querySelectorAll('.cm-li-hang').length}/${missing}/${document.querySelector('.cm-content')!.scrollHeight}`;
    };
    let last = '', still = 0;
    const tick = () => { const now = window.__parsed() ? sig() : ''; still = now && now === last ? still + 1 : 0; last = now; if (still >= 12) done(); else requestAnimationFrame(tick); };
    tick();
  }));
  await page.evaluate(() => {
    window.__glyphs = (line) => {
      const out: Glyph[] = [];
      let i = 0;
      const walk = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
      for (let n = walk.nextNode() as Text | null; n; n = walk.nextNode() as Text | null) {
        // A hung margin indicator is out of the text column: not a glyph of the row.
        if ((n.parentElement as HTMLElement).closest('.cm-hang')) { i += n.length; continue; }
        for (let k = 0; k < n.length; k++, i++) {
          if (/\s/.test(n.data[k])) continue;
          const r = document.createRange();
          r.setStart(n, k); r.setEnd(n, k + 1);
          const b = r.getBoundingClientRect();
          out.push({ ch: n.data[k], i, left: b.left, right: b.right, top: b.top, bottom: b.bottom });
        }
      }
      return out;
    };
  });
}

/** Visual rows of one line's glyphs: [{ left, glyphs }] top to bottom. */
const rowsOf = (page: Page, lineIndex: number) => page.evaluate((idx) => {
  const line = document.querySelectorAll<HTMLElement>('.cm-line')[idx];
  const rows: { top: number; glyphs: Glyph[] }[] = [];
  for (const g of window.__glyphs(line)) {
    const row = rows.find((r) => Math.abs(r.top - g.top) < 4);
    if (row) row.glyphs.push(g); else rows.push({ top: g.top, glyphs: [g] });
  }
  return rows.sort((a, b) => a.top - b.top).map((r) => ({ top: r.top, left: Math.min(...r.glyphs.map((g) => g.left)), glyphs: r.glyphs }));
}, lineIndex);

const lineIndexOf = (page: Page, needle: string) => page.evaluate((n) => Array.from(document.querySelectorAll('.cm-line')).findIndex((l) => (l.textContent ?? '').includes(n)), needle);

const LATIN = 'wrapped words that keep going and going until the row has to break more than once at a narrow width, and then some more words follow to be sure';
const CJK = '折り返される長い文章がここに続きます。幅が狭いと何度も行が分かれるので、確かめるためにさらに文字を足していきます。もう少しだけ続けます。';


for (const width of [320, 1400]) {
  for (const cjk of [false, true]) {
    test(`every row of a wrapped list item starts at the item's text (${width}px${cjk ? ', CJK' : ''})`, async ({ page }) => {
      const t = cjk ? CJK.repeat(width === 1400 ? 5 : 1) : ' ' + LATIN.repeat(width === 1400 ? 5 : 1);
      // The continuation and the lazy line belong to the item above them.
      // One item of each shape, each starting with its own letter; G (continuation) and H (lazy) belong to "- Host".
      const doc = ['- Parent', '  - Child', `- A${t}`, '', `1. B${t}`, '', `10. C${t}`, '', `- [ ] D${t}`, '', `    - E${t}`, '', `> - F${t}`, '', '- Host', `  G${t}`, `H${t}`, ''].join('\n');
      await mountCaretMotion(page, doc, { width, height: 6000 });
      await installGlyphs(page);
      const cases: [string, string][] = [['-', 'A'], ['1.', 'B'], ['10.', 'C'], ['task', 'D'], ['grandchild', 'E'], ['in a quote', 'F']];
      for (const [name, first] of cases) {
        const idx = await lineIndexOf(page, first + (cjk ? '折' : ' wrapped'));
        const rows = await rowsOf(page, idx);
        expect(rows.length, `${name} wraps`).toBeGreaterThanOrEqual(2);
        const start = rows[0].glyphs.find((g) => g.ch === first)!.left;
        for (const [k, r] of rows.entries()) {
          if (k) expect(Math.abs(r.left - start), `${name}: row ${k} starts at ${r.left}, the item text at ${start}`).toBeLessThanOrEqual(1);
        }
      }
      // The continuation line (indented to the item's column) and the lazy line after "- Host": every row on the item's text column.
      const host = await rowsOf(page, await lineIndexOf(page, '- Host'));
      const hostStart = host[0].glyphs.find((g) => g.ch === 'H')!.left;
      for (const lead of ['G', 'H']) {
        const rows = await rowsOf(page, await lineIndexOf(page, lead + (cjk ? '折' : ' wrapped')));
        expect(rows.length).toBeGreaterThanOrEqual(2);
        for (const [k, r] of rows.entries()) expect(Math.abs(r.left - hostStart), `${lead} line row ${k} at ${r.left}, item text at ${hostStart}`).toBeLessThanOrEqual(1);
      }
    });
  }
}

// ── The guide stays clear of text ───────────────────────────────────────────

for (const width of [320, 1400]) {
  for (const cjk of [false, true]) {
    test(`the nested-list guide crosses no glyph, wrapped rows and lazy lines included (${width}px${cjk ? ', CJK' : ''})`, async ({ page }) => {
      const t = cjk ? CJK.repeat(width === 1400 ? 5 : 1) : ' ' + LATIN.repeat(width === 1400 ? 5 : 1);
      const doc = ['- Parent', `  - Child one${t}`, `    - Grand${t}`, `    lazy tail${t}`, `  - Child two${t}`, '', `  more of child two${t}`, '- Next', ''].join('\n');
      await mountCaretMotion(page, doc, { width, height: 6000 });
      await installGlyphs(page);
      const span = await page.evaluate(() => {
        const lines = Array.from(document.querySelectorAll<HTMLElement>('.cm-line.cm-lp-guided'));
        const rs = lines.map((l) => l.getBoundingClientRect());
        return { top: Math.min(...rs.map((r) => r.top)), bottom: Math.max(...rs.map((r) => r.bottom)), left: document.querySelector('.cm-content')!.getBoundingClientRect().left + parseFloat(getComputedStyle(lines[0]).paddingLeft) };
      });
      const clip = { x: Math.floor(span.left) - 4, y: Math.floor(span.top), width: 100, height: Math.ceil(span.bottom - span.top) };
      const runs = longestRuns(await page.screenshot({ clip, scale: 'css' }));
      // A guide is a vertical run taller than any glyph column could be.
      const guides = runs.flatMap((r, i) => (r && r.bottom - r.top > 2.5 * 28 ? [{ x: clip.x + i, top: clip.y + r.top, bottom: clip.y + r.bottom }] : []));
      expect(guides.length, 'the guides are drawn').toBeGreaterThanOrEqual(1);
      const glyphs = await page.evaluate(() => Array.from(document.querySelectorAll<HTMLElement>('.cm-line.cm-lp-guided')).flatMap((l) => window.__glyphs(l)));
      expect(glyphs.length).toBeGreaterThan(20);
      for (const g of guides) {
        for (const c of glyphs) {
          if (c.bottom <= g.top || c.top >= g.bottom) continue;
          expect(g.x + 1 <= c.left + 0.01 || g.x >= c.right - 0.01, `guide at x=${g.x} crosses "${c.ch}" at ${c.left.toFixed(1)}..${c.right.toFixed(1)}, y ${c.top.toFixed(0)}`).toBe(true);
        }
      }
    });
  }
}

// ── Caret, selection, clicks ────────────────────────────────────────────────

const DOC_WRAP = ['- Parent', `  - one ${LATIN}`, `  - two ${LATIN}`, '', `1. num ${LATIN}`, '', 'plain'].join('\n');

const press = async (page: Page, key: string) => { await page.keyboard.press(key); return page.evaluate(() => window.__snap()); };
async function caretAt(page: Page, pos: number) {
  await page.evaluate((p) => { window.__view.dispatch({ selection: { anchor: p }, scrollIntoView: true }); window.__view.focus(); }, pos);
  await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
}

test('caret motion through a wrapped list item: ↓ one row, → continues on the next row, Home/End per row, nothing shifts', async ({ page }) => {
  await mountCaretMotion(page, DOC_WRAP, { width: 320, height: 900 });
  await installGlyphs(page);
  const idx = await lineIndexOf(page, 'one wrapped');
  const rows = await rowsOf(page, idx);
  expect(rows.length).toBeGreaterThanOrEqual(3);
  const textLeft = rows[0].glyphs.find((g) => g.ch === 'o')!.left;
  const lineFrom = DOC_WRAP.indexOf('  - one');
  const layout = () => page.evaluate(() => Array.from(document.querySelectorAll<HTMLElement>('.cm-line')).map((l) => window.__glyphs(l).map((g) => [Math.round(g.left * 10), Math.round(g.top * 10)]).flat().join(',')).join('|'));
  const before = await layout();

  // ↓ walks the rows top to bottom, one visual row per press, ArrowUp retraces.
  await caretAt(page, lineFrom + rows[0].glyphs[0].i + 1);
  const ys = [(await page.evaluate(() => window.__snap())).coords!.y];
  for (let k = 1; k < rows.length; k++) ys.push((await press(page, 'ArrowDown')).coords!.y);
  expect(new Set(ys.map(Math.round)).size, 'one new visual row per ↓').toBe(rows.length);
  expect([...ys].sort((a, b) => a - b)).toEqual(ys);

  // → across the wrap: every press moves the drawn caret, the head grows by one, and on the next row it is drawn at the item text.
  const lastOnRow0 = rows[0].glyphs.at(-1)!;
  await caretAt(page, lineFrom + lastOnRow0.i);
  const seen: { head: number; x: number; y: number }[] = [];
  for (let k = 0; k < 4; k++) { const s = await press(page, 'ArrowRight'); seen.push({ head: s.head, x: s.caret!.x, y: s.caret!.y }); }
  expect(seen.map((s) => s.head)).toEqual([1, 2, 3, 4].map((d) => lineFrom + lastOnRow0.i + d));
  expect(new Set(seen.map((s) => `${s.x}|${s.y}`)).size, 'every → moves the drawn caret').toBe(4);
  const onNext = seen.filter((s) => Math.abs(s.y - rows[1].top) < 6);
  expect(onNext.length, 'the caret reaches the next row').toBeGreaterThan(0);
  // CM draws the position at the wrap on the row it came from, then steps onto the next row's characters; on the row, every drawn x is a character boundary of it.
  for (const s of onNext) expect(rows[1].glyphs.some((g) => Math.abs(g.left - s.x) <= 1.5 || Math.abs(g.right - s.x) <= 1.5), `caret x ${s.x} is a character boundary of row 1`).toBe(true);
  const startOfRow1 = await page.evaluate((p) => window.__view.coordsAtPos(p, 1)!.left, lineFrom + rows[1].glyphs[0].i);
  expect(Math.abs(startOfRow1 - textLeft), 'the first character of a wrapped row is drawn at the item text').toBeLessThanOrEqual(1.5);

  // Home and End act on the visual row.
  await caretAt(page, lineFrom + rows[1].glyphs[3].i);
  const home = await press(page, 'Home');
  expect(Math.abs(home.caret!.y - rows[1].top)).toBeLessThan(6);
  expect(Math.abs(home.caret!.x - textLeft), 'Home on a wrapped row goes to the item text').toBeLessThanOrEqual(1.5);
  const end = await press(page, 'End');
  expect(Math.abs(end.caret!.y - rows[1].top), 'End stays on the row').toBeLessThan(6);
  expect(end.caret!.x).toBeGreaterThan(rows[1].glyphs.at(-1)!.left - 1);

  // Moving the caret never moved a glyph.
  expect(await layout()).toBe(before);
});

test('a click on any row of a wrapped item puts the caret at that character', async ({ page }) => {
  await mountCaretMotion(page, DOC_WRAP, { width: 320, height: 900 });
  await installGlyphs(page);
  const lineFrom = DOC_WRAP.indexOf('  - one');
  const rows = await rowsOf(page, await lineIndexOf(page, 'one wrapped'));
  for (const r of rows) {
    const g = r.glyphs[Math.min(4, r.glyphs.length - 1)];
    await page.mouse.click(g.left + 1, (g.top + g.bottom) / 2);
    const head = await page.evaluate(() => window.__view.state.selection.main.head);
    expect(head, `click on "${g.ch}"`).toBe(lineFrom + g.i);
  }
});

test('a selection spanning wrapped list items matches the text after the document scrolls 2000px', async ({ page }) => {
  const lines: string[] = [];
  for (let n = 0; n < 400; n++) lines.push(n % 7 === 6 ? `plain paragraph ${n} that is long enough to wrap onto a second row in a narrow pane, nothing more` : `- item ${n} ${LATIN}`);
  await mountCaretMotion(page, lines.join('\n'), { width: 520, height: 700 });
  await installGlyphs(page);
  // Every line CM could probe for its padding and indent has the same: a hung line carries neither.
  const probe = () => page.evaluate(() => [...new Set(Array.from(document.querySelectorAll('.cm-line:not(.cm-lp-blockquote)')).map((l) => { const c = getComputedStyle(l); return `${c.paddingLeft}/${c.textIndent}`; }))]);
  expect((await probe()).length, 'list and plain lines share one padding-left and text-indent').toBe(1);
  await page.evaluate((top) => { window.__view.scrollDOM.scrollTop = top; }, 2000);
  await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
  expect((await probe()).length).toBe(1);
  await page.waitForFunction(() => document.querySelectorAll('.cm-line.cm-li-hang').length > 5);
  await page.evaluate(() => {
    const v = window.__view;
    const top = v.scrollDOM.getBoundingClientRect().top;
    const lines = Array.from(document.querySelectorAll<HTMLElement>('.cm-line')).filter((l) => l.getBoundingClientRect().top > top + 40);
    const a = v.posAtDOM(lines[0]), b = v.posAtDOM(lines[8]) + 5;
    v.dispatch({ selection: { anchor: a, head: b } });
  });
  await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
  const m = await page.evaluate(() => {
    const col = document.querySelector('.cm-content')!.getBoundingClientRect().left + parseFloat(getComputedStyle(document.querySelector('.cm-line')!).paddingLeft);
    const rects = Array.from(document.querySelectorAll<HTMLElement>('.cm-selectionBackground')).map((e) => e.getBoundingClientRect());
    const sel = window.__view.state.selection.main;
    const glyphs: Glyph[] = [];
    for (const l of Array.from(document.querySelectorAll<HTMLElement>('.cm-line'))) {
      const p = window.__view.posAtDOM(l);
      if (p >= sel.from && p + l.textContent!.length <= sel.to) glyphs.push(...window.__glyphs(l));
    }
    const plain = Array.from(document.querySelectorAll<HTMLElement>('.cm-line')).filter((l) => /^plain/.test(l.textContent ?? '') && window.__view.posAtDOM(l) >= sel.from && window.__view.posAtDOM(l) + l.textContent!.length <= sel.to);
    return { col, rects: rects.map((r) => ({ left: r.left, right: r.right, top: r.top, bottom: r.bottom })), glyphs, plain: plain.map((l) => ({ left: Math.min(...window.__glyphs(l).map((g) => g.left)) })) };
  });
  expect(m.rects.length).toBeGreaterThan(0);
  expect(m.glyphs.length).toBeGreaterThan(50);
  for (const g of m.glyphs) {
    const row = m.rects.filter((r) => r.top <= (g.top + g.bottom) / 2 && r.bottom >= (g.top + g.bottom) / 2);
    expect(row.some((r) => r.left <= g.left + 1 && r.right >= g.right - 1), `"${g.ch}" at ${g.left.toFixed(1)},${g.top.toFixed(0)} is inside a selection rectangle`).toBe(true);
  }
  expect(Math.min(...m.rects.map((r) => r.left)), 'the selection never starts left of the text column').toBeGreaterThanOrEqual(m.col - 1);
  expect(m.plain.length, 'a plain line is inside the selection').toBeGreaterThan(0);
  for (const p of m.plain) expect(Math.min(...m.rects.map((r) => r.left)), 'and its selection starts at its first character').toBeLessThanOrEqual(p.left + 1);
});

test('typing in the middle of a list line measures nothing; a new prefix measures once', async ({ page }) => {
  await mountCaretMotion(page, DOC_WRAP, { width: 520, height: 900 });
  const writes = () => page.evaluate(() => (window as unknown as { __lpw: number }).__lpw);
  await page.evaluate(() => {
    const w = window as unknown as { __lpw: number };
    w.__lpw = 0;
    const set = CSSStyleDeclaration.prototype.setProperty;
    CSSStyleDeclaration.prototype.setProperty = function (name: string, ...rest: [string, string?]) { if (name.startsWith('--lpw-')) w.__lpw++; return set.call(this, name, ...rest); };
  });
  const lineFrom = DOC_WRAP.indexOf('  - two');
  await caretAt(page, lineFrom + 20);
  await page.keyboard.type('abcdef');
  expect(await writes(), 'typing mid-line writes no width').toBe(0);
  await caretAt(page, DOC_WRAP.indexOf('plain'));
  await page.keyboard.type('10. ');
  await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
  expect(await writes(), 'a prefix not seen before is measured once').toBeLessThanOrEqual(1);
});

// ── Tabs ────────────────────────────────────────────────────────────────────

// A tab's advance depends on where it starts, so a prefix or continuation indent made of tabs must still land on the item's text column and the guide on the parent's marker.
for (const width of [320, 1400]) {
  // How far a row starts from its text column. In a column barely wider than a word, Chromium can start a row with the space that ended the previous one; that row's first letter then sits one space (about 4px) right.
  const startOffset = (r: { left: number; glyphs: { i: number }[] }, doc: string, needle: string, col: number) => {
    const text = doc.split('\n').find((l) => l.includes(needle))!;
    const off = Math.abs(r.left - col);
    return text[r.glyphs[0].i - 1] === ' ' ? Math.min(off, Math.abs(off - 4)) : off;
  };
  test(`tab-indented items, a tab after the marker and a tab-indented continuation hang and guide correctly (${width}px)`, async ({ page }) => {
    const t = ' ' + LATIN.repeat(width === 1400 ? 5 : 1);
    const doc = ['- Parent', `\t- B${t}`, `\t\t- C${t}`, `\t\t  CONT${t}`, `-\tD${t}`, '', `1.\tE${t}`, '', '-   Host', `\tG${t}`, ''].join('\n');
    await mountCaretMotion(page, doc, { width, height: 6000 });
    await installGlyphs(page);
    for (const first of ['B', 'C', 'D', 'E']) {
      const rows = await rowsOf(page, await lineIndexOf(page, first + ' wrapped'));
      expect(rows.length, `${first} wraps`).toBeGreaterThanOrEqual(2);
      const start = rows[0].glyphs.find((g) => g.ch === first)!.left;
      for (const [k, r] of rows.entries()) if (k) expect(startOffset(r, doc, `${first} wrapped`, start), `${first}: row ${k} starts at ${r.left}, the item text at ${start}`).toBeLessThanOrEqual(1);
    }
    // The tab-indented continuation of "-   Host" (text at column 4, the tab's stop) starts where Host's text does, on every row.
    const host = await rowsOf(page, await lineIndexOf(page, 'Host'));
    const hostStart = host[0].glyphs.find((g) => g.ch === 'H')!.left;
    const g = await rowsOf(page, await lineIndexOf(page, 'G wrapped'));
    expect(g.length).toBeGreaterThanOrEqual(2);
    for (const [k, r] of g.entries()) expect(Math.abs(r.left - hostStart), `G row ${k} at ${r.left}, item text at ${hostStart}`).toBeLessThanOrEqual(1);
    // The same for the continuation under C (two tabs and two spaces: column 10, C's text column): its text is C's text column.
    const c = await rowsOf(page, await lineIndexOf(page, 'C wrapped'));
    const cont = await rowsOf(page, await lineIndexOf(page, 'CONT wrapped'));
    const cStart = c[0].glyphs.find((g) => g.ch === 'C')!.left;
    for (const [k, r] of cont.entries()) expect(startOffset(r, doc, 'CONT wrapped', cStart), `CONT row ${k} at ${r.left}, C's text at ${cStart}`).toBeLessThanOrEqual(1);
    // The guide of C's parent (B) runs under B's marker, which is one tab in; the guide of Parent under Parent's.
    const marks = await page.evaluate(() => {
      const pick = (needle: string) => {
        const line = Array.from(document.querySelectorAll<HTMLElement>('.cm-line')).find((l) => (l.textContent ?? '').includes(needle))!;
        const m = window.__glyphs(line).find((x) => x.ch === '-')!;
        return { left: m.left, right: m.right };
      };
      return { parent: pick('Parent'), b: pick('B wrapped') };
    });
    const span = await page.evaluate(() => {
      const lines = Array.from(document.querySelectorAll<HTMLElement>('.cm-line.cm-lp-guided'));
      const rs = lines.map((l) => l.getBoundingClientRect());
      return { top: Math.min(...rs.map((r) => r.top)), bottom: Math.max(...rs.map((r) => r.bottom)), left: 0 };
    });
    const clip = { x: Math.floor(marks.parent.left) - 8, y: Math.floor(span.top), width: 140, height: Math.ceil(span.bottom - span.top) };
    const runs = longestRuns(await page.screenshot({ clip, scale: 'css' }));
    const guides = runs.flatMap((r, i) => (r && r.bottom - r.top > 2.5 * 28 ? [clip.x + i] : []));
    for (const [name, m] of [['Parent', marks.parent], ['B', marks.b]] as const) {
      expect(guides.some((x) => x >= m.left - 1 && x <= m.right + 1), `a guide runs under ${name}'s marker (${m.left.toFixed(1)}..${m.right.toFixed(1)}); guides at ${guides.join(',')}`).toBe(true);
    }
  });
}

// ── Font context, the width registry, the guide's box ───────────────────────

test('a heading inside an item is measured in its own font, though a plain item has the same prefix text', async ({ page }) => {
  const doc = ['- plain first', '', `- # Heading${' ' + LATIN}`, ''].join('\n');
  await mountCaretMotion(page, doc, { width: 320, height: 2000 });
  await installGlyphs(page);
  const rows = await rowsOf(page, await lineIndexOf(page, 'Heading wrapped'));
  expect(rows.length).toBeGreaterThanOrEqual(2);
  // A heading's "- " is wider than a plain one: sharing its width would put the wrapped rows at the plain item's text column.
  const widths = await page.evaluate(() => Array.from(document.querySelectorAll<HTMLElement>('.cm-li-pfx')).map((e) => e.getBoundingClientRect().width));
  expect(widths[1], 'the heading prefix is wider').toBeGreaterThan(widths[0] + 2);
  const start = rows[0].glyphs.find((g) => g.ch === 'H')!.left;
  for (const [k, r] of rows.entries()) if (k) expect(Math.abs(r.left - start), `heading item row ${k} at ${r.left}, its text at ${start}`).toBeLessThanOrEqual(1);
});

test('a width the content element lost is written back on the next measure; one that scrolled away is dropped', async ({ page }) => {
  const lines: string[] = [];
  for (let n = 0; n < 300; n++) lines.push(n === 0 ? '- first' : n < 3 ? `${n}. numbered ${n}` : `plain paragraph ${n}`);
  await mountCaretMotion(page, lines.join('\n'), { width: 520, height: 600 });
  await installGlyphs(page);
  const props = () => page.evaluate(() => Array.from(document.querySelector<HTMLElement>('.cm-content')!.style).filter((p) => p.startsWith('--lpw-')));
  const before = await props();
  expect(before.length).toBeGreaterThanOrEqual(2);
  await page.evaluate((p) => { document.querySelector<HTMLElement>('.cm-content')!.style.removeProperty(p); }, before[0]);
  expect(await props()).not.toContain(before[0]);
  await page.evaluate(() => { window.__view.dispatch({ changes: { from: window.__view.state.doc.length, insert: 'x' } }); });
  await page.waitForFunction((p) => document.querySelector<HTMLElement>('.cm-content')!.style.getPropertyValue(p) !== '', before[0]);
  // Scrolled far out of view, and enough measure cycles later, the keys are gone.
  await page.evaluate(() => { window.__view.scrollDOM.scrollTop = 5000; });
  for (let k = 0; k < 60; k++) await page.evaluate(() => { window.__view.dispatch({ changes: { from: window.__view.state.doc.length, insert: 'y' } }); return new Promise<void>((r) => requestAnimationFrame(() => r())); });
  expect(await props(), 'widths of prefixes no longer on screen are dropped').toEqual([]);
});

test('the guide adds no horizontal overflow at 160px and none of its box is read as text', async ({ page }) => {
  const doc = ['- Parent', '  - Child one', '    - Grand', '    - Grand two', '  - Child two', ''].join('\n');
  await mountCaretMotion(page, doc, { width: 160, height: 600 });
  await installGlyphs(page);
  const m = await page.evaluate(() => {
    const sc = window.__view.scrollDOM;
    return { sw: sc.scrollWidth, cw: sc.clientWidth, guided: document.querySelectorAll('.cm-lp-guided').length };
  });
  expect(m.guided).toBeGreaterThan(2);
  expect(m.sw, `scrollWidth ${m.sw} vs clientWidth ${m.cw}`).toBe(m.cw);
  // The page's text, as copied or read out, is the document and nothing the pseudo-element holds.
  const text = await page.evaluate(() => { window.getSelection()!.selectAllChildren(document.querySelector('.cm-content')!); return window.getSelection()!.toString(); });
  expect(text.replace(/\s+/g, ' ').trim()).toBe(doc.replace(/\s+/g, ' ').trim());
  const snap = await page.locator('.cm-content').ariaSnapshot();
  expect(snap.replace(/\s+/g, ' ')).not.toMatch(/\s{2,}"|"\s{3,}/);
});

// ── Nested items read deeper than their source spaces ───────────────────────

test('each nesting level starts at least 1.2em further right than the one above, and the guide stays under the parent marker', async ({ page }) => {
  // Source indent is 2 spaces per `-` level (about 0.5em at the editor's space width): the extra is purely visual.
  const doc = ['- one', '  - two', '    - three', '1. num', '   1. inner', ''].join('\n');
  await mountCaretMotion(page, doc, { width: 600, height: 400 });
  await installGlyphs(page);
  const m = await page.evaluate(() => {
    const line = (needle: string) => Array.from(document.querySelectorAll<HTMLElement>('.cm-line')).find((l) => (l.textContent ?? '').includes(needle))!;
    const x = (needle: string, ch: string) => window.__glyphs(line(needle)).find((g) => g.ch === ch)!.left;
    return { fs: parseFloat(getComputedStyle(line('one')).fontSize), one: x('one', 'o'), two: x('two', 't'), three: x('three', 't'), num: x('num', 'n'), inner: x('inner', 'i'), dash1: x('two', '-'), dash0: x('one', '-') };
  });
  const min = 1.2 * m.fs;
  expect(m.two - m.one, `depth 2 text at ${m.two} vs depth 1 at ${m.one}`).toBeGreaterThanOrEqual(min);
  expect(m.three - m.two, 'depth 3 vs depth 2').toBeGreaterThanOrEqual(min);
  expect(m.inner - m.num, 'ordered: 3 source spaces').toBeGreaterThanOrEqual(min);
  // The file keeps its spaces.
  expect(await page.evaluate(() => window.__view.state.doc.toString())).toBe(doc);
  // The guide of "one" runs under its marker, not under the child's.
  const span = await page.evaluate(() => {
    const lines = Array.from(document.querySelectorAll<HTMLElement>('.cm-line.cm-lp-guided')).slice(0, 2);
    const rs = lines.map((l) => l.getBoundingClientRect());
    return { top: Math.min(...rs.map((r) => r.top)), bottom: Math.max(...rs.map((r) => r.bottom)) };
  });
  const clip = { x: Math.floor(m.dash0) - 6, y: Math.floor(span.top), width: 120, height: Math.ceil(span.bottom - span.top) };
  const runs = longestRuns(await page.screenshot({ clip, scale: 'css' }));
  const guides = runs.flatMap((r, i) => (r && r.bottom - r.top > 0.8 * (span.bottom - span.top) ? [clip.x + i] : []));
  expect(guides.some((g) => Math.abs(g - (m.dash0 + 2)) <= 4), `a guide near the parent marker at ${m.dash0}; guides at ${guides}`).toBe(true);
  expect(guides.every((g) => g < m.dash1 - 2), `no guide at or past the child marker ${m.dash1}; guides at ${guides}`).toBe(true);
});

test('a click inside a nested item\'s widened indent lands on the nearest space boundary, and a selection over it is drawn across the whole run', async ({ page }) => {
  const doc = '- one\n  - two\n';
  await mountCaretMotion(page, doc, { width: 600, height: 300 });
  await installGlyphs(page);
  const from = doc.indexOf('  - two');
  const m = await page.evaluate((f) => {
    const v = window.__view;
    const fs = parseFloat(getComputedStyle(document.querySelector('.cm-content')!).fontSize);
    const rect = (p: number) => v.coordsAtPos(p, 1)!;
    return { fs, x: [0, 1, 2].map((k) => rect(f + k).left), y: (rect(f).top + rect(f).bottom) / 2 };
  }, from);
  // Each space is drawn wider than a plain one (about 0.25em), so the extra is part of its box.
  for (const k of [0, 1]) expect(m.x[k + 1] - m.x[k], `space ${k} is wider than a plain space`).toBeGreaterThanOrEqual(0.6 * m.fs);
  // A click in the left quarter of a space box lands before it, in the right quarter after it, including in the widened part.
  for (const k of [0, 1]) {
    const w = m.x[k + 1] - m.x[k];
    for (const [frac, want] of [[0.2, from + k], [0.8, from + k + 1]] as const) {
      await page.mouse.click(m.x[k] + w * frac, m.y);
      const head = await page.evaluate(() => window.__view.state.selection.main.head);
      expect(head, `click at ${frac} of space ${k}`).toBe(want);
    }
  }
  // A selection over both spaces draws rectangles that cover the whole widened run.
  await page.evaluate(([a, b]) => { window.__view.dispatch({ selection: { anchor: a, head: b } }); }, [from, from + 2]);
  await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
  const rects = await page.evaluate((y) => Array.from(document.querySelectorAll<HTMLElement>('.cm-selectionBackground')).map((e) => e.getBoundingClientRect()).filter((r) => r.top <= y && r.bottom >= y).map((r) => ({ left: r.left, right: r.right })), m.y);
  expect(rects.length, 'a selection rectangle on the line').toBeGreaterThan(0);
  expect(Math.min(...rects.map((r) => r.left)), 'starts at the first space').toBeLessThanOrEqual(m.x[0] + 1);
  expect(Math.max(...rects.map((r) => r.right)), 'ends past the widened run').toBeGreaterThanOrEqual(m.x[2] - 1);
});
