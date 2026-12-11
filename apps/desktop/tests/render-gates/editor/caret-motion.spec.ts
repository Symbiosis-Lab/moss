import { test, expect, type Page } from '../../support/browser-test';
import { appendFileSync } from 'node:fs';
import { bodyOf, mountCaretMotion } from './harness/mount-caret-motion';
import { CARET_MOTION_FIXTURE } from './harness/caret-motion-fixture';
import type { CaretSnap } from './harness/caret-motion-harness';

/**
 * RENDER GATE: caret motion is reversible and visible, on the REAL editor.
 *
 * The rule: moving the caret
 * never changes what is shown. Its keyboard corollary: every ArrowRight press
 * moves the DRAWN caret somewhere new, and ArrowLeft retraces exactly the path
 * ArrowRight took. And
 * the caret never enters the margin: a hung heading or quote marker is not a
 * caret position, so on such a line the path runs from the text start, and ←
 * from there leaves for the end of the previous line, as from any line start.
 * Fences, `$$` and footnote definitions are ordinary characters. Hand-authored-DOM gates (hung-markers, caret-invariant-layout,
 * distinct-caret-positions) cannot see this: it lives in the interaction of
 * CM's atomic ranges, replace widgets and the hung-marker CSS, so this gate
 * mounts the real CmEditor with editor.css and its whole @import tree
 * (harness/mount-caret-motion.ts) and drives real key presses.
 *
 * One test per fixture line (caret-motion-fixture.ts), in Chromium and
 * WebKit. Set CARET_MOTION_DUMP=<file> to append every line's raw recording
 * as JSON lines, for triage.
 *
 *   npx playwright test --config=playwright/caret-motion.config.ts
 */

const DOC = bodyOf(CARET_MOTION_FIXTURE);
const LINES = DOC.split('\n');

interface Step { key: string; snap: CaretSnap }
interface LineRun {
  n: number;
  from: number;
  to: number;
  start: CaretSnap;
  right: Step[];
  left: Step[];
  homeEnd: { home: CaretSnap; end: CaretSnap; midHead: number } | null;
}

const snap = (page: Page) => page.evaluate(() => window.__snap());

async function placeCaret(page: Page, pos: number): Promise<CaretSnap> {
  await page.evaluate((p) => {
    window.__view.dispatch({ selection: { anchor: p }, scrollIntoView: true });
    window.__view.focus();
  }, pos);
  // Let focus + scroll settle and the cursor layer draw before recording.
  await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
  return snap(page);
}

async function lineBounds(page: Page, n: number) {
  return page.evaluate((i) => {
    const l = window.__view.state.doc.line(i);
    return { from: l.from, to: l.to, text: l.text };
  }, n);
}

async function recordLine(page: Page, n: number): Promise<LineRun> {
  const { from, to } = await lineBounds(page, n);
  const cap = to - from + 5;
  const start = await placeCaret(page, from);
  const right: Step[] = [];
  for (let i = 0; i < cap && (right.at(-1)?.snap.head ?? start.head) < to; i++) {
    await page.keyboard.press('ArrowRight');
    right.push({ key: 'ArrowRight', snap: await snap(page) });
  }
  const left: Step[] = [];
  for (let i = 0; i < cap && (left.at(-1)?.snap.head ?? right.at(-1)?.snap.head ?? start.head) > from; i++) {
    await page.keyboard.press('ArrowLeft');
    left.push({ key: 'ArrowLeft', snap: await snap(page) });
    if (left.length > 1 && left.at(-1)!.snap.head === left.at(-2)!.snap.head) break; // nowhere further to go
  }
  let homeEnd: LineRun['homeEnd'] = null;
  if (to > from) {
    const midHead = from + Math.floor((to - from) / 2);
    await placeCaret(page, midHead);
    await page.keyboard.press('Home');
    const home = await snap(page);
    await placeCaret(page, midHead);
    await page.keyboard.press('End');
    const end = await snap(page);
    homeEnd = { home, end, midHead };
  }
  return { n, from, to, start, right, left, homeEnd };
}

const fmt = (s: CaretSnap) =>
  `head=${s.head} caret=${s.caret ? `(${s.caret.x.toFixed(1)},${s.caret.y.toFixed(1)} ${s.caret.w.toFixed(1)}x${s.caret.h.toFixed(1)})` : 'none'}`;

/** Two caret rects share a visual line when their vertical extents mostly
 *  overlap (a caret in a 35px heading and one in its 16px marker do). */
const sameVisualLine = (a: { y: number; h: number }, b: { y: number; h: number }): boolean =>
  Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y) > Math.min(a.h, b.h) * 0.5;

/** The caret rect in document coordinates: a press that scrolls to keep the caret visible (a wrapped row at the pane's edge) moves it in the viewport by exactly the scroll, and must not read as the caret staying put or jumping. */
const inDoc = (s: CaretSnap): CaretSnap['caret'] => (s.caret ? { ...s.caret, y: s.caret.y + s.scrollTop } : null);

/** Findings for one line; empty means the line passes. */
export function analyse(run: LineRun): string[] {
  const out: string[] = [];
  const { from, to } = run;
  // The line's first caret stop: its start, or the text start when an
  // indicator hangs. ← from there leaves the line (the first line has nowhere
  // to go, so the caret stays).
  const first = run.start.head;
  const hung = first !== from;
  const leaves = hung && from > 0;
  const rHeads = [first, ...run.right.map((s) => s.snap.head)];
  const lHeads = [rHeads.at(-1)!, ...run.left.map((s) => s.snap.head)];
  const expected = [...rHeads].reverse();
  if (leaves) expected.push(from - 1);

  if (rHeads.at(-1) !== to) out.push(`→ never reaches line end ${to}: ${rHeads.join(',')}`);
  if (lHeads.at(-1) !== (leaves ? from - 1 : first)) out.push(`← never reaches ${leaves ? 'the previous line end' : 'line start'} ${leaves ? from - 1 : first}: ${lHeads.join(',')}`);
  if (lHeads.join() !== expected.join()) {
    out.push(`non-reversible: → ${rHeads.join(',')} vs ← ${lHeads.join(',')}`);
  }
  // Same head, same drawn caret: the visible path back must be the visible
  // path out, not merely the same offsets.
  const outAt = new Map<number, CaretSnap>([[first, run.start], ...run.right.map((s) => [s.snap.head, s.snap] as const)]);
  for (const { snap: s } of run.left) {
    const o = outAt.get(s.head);
    const oc = o && inDoc(o), sc = inDoc(s);
    // x only (WebKit rounds the two directions up to 1px apart; the bug this
    // catches is 6-10px): where along the line the caret sits. A y difference is either a
    // taller/shorter caret on a differently sized span, or a soft-wrap
    // boundary, where CM draws one offset at both ends of the break by design.
    if (oc && sc && Math.abs(oc.x - sc.x) > 2 && sameVisualLine(oc, sc)) {
      out.push(`head ${s.head} drawn differently going → ${fmt(o)} and ← ${fmt(s)}`);
    }
  }
  for (const [dir, steps, prev0] of [
    ['→', run.right, run.start] as const,
    ['←', run.left, run.right.at(-1)?.snap ?? run.start] as const,
  ]) {
    let prev = prev0;
    for (const { snap: s } of steps) {
      const dh = s.head - prev.head;
      if (dh === 0 && !(hung && from === 0 && dir === '←')) out.push(`${dir} sticks at head ${s.head}`);
      if (Math.abs(dh) > 1 && !prev.insideHidden && !s.insideHidden) {
        // A jump over a hidden range is by design; the interior is reported
        // through `lands inside hidden` when a head is left inside one.
      }
      if (s.insideHidden) out.push(`${dir} head ${s.head} lands inside hidden ${s.insideHidden.via} range ${s.insideHidden.from}-${s.insideHidden.to}`);
      if (!s.caret) out.push(`${dir} head ${s.head}: no .cm-cursor drawn`);
      else {
        const c = s.caret;
        if (c.xInTextColumn !== null && c.xInTextColumn < -1 && s.line === run.n) out.push(`${dir} head ${s.head}: caret drawn in the margin, ${c.xInTextColumn.toFixed(1)}px left of the text column`);
        if (!c.shown || c.h < 1 || !c.inScroller) {
          out.push(`${dir} head ${s.head}: invisible caret ${fmt(s)} shown=${c.shown} inScroller=${c.inScroller}`);
        }
        const pc = inDoc(prev), cc = inDoc(s);
        if (pc && cc && dh !== 0) {
          const dx = cc.x - pc.x;
          const dy = cc.y - pc.y;
          if (Math.abs(dx) < 0.5 && sameVisualLine(cc, pc)) {
            out.push(`${dir} head ${prev.head}->${s.head}: no visible move, caret stays ${fmt(s)}`);
          }
          // The caret moves the way the key points. Crossing to another
          // visual line (a wrap, a hard line break) is the only exception.
          const want = dir === '→' ? 1 : -1;
          if (Math.abs(dx) >= 0.5 && Math.sign(dx) !== want && sameVisualLine(cc, pc)) {
            out.push(`${dir} head ${prev.head}->${s.head}: caret moves ${dx < 0 ? 'left' : 'right'}, against the key: ${fmt(prev)} -> ${fmt(s)}`);
          }
          // A wrap moves the caret a whole line; a smaller pure translation
          // (same height, shifted) inside one visual line is the caret
          // jumping on its own. A height change alone (different font size
          // under the caret) is not a jump.
          const dh2 = cc.h - pc.h;
          if (Math.abs(dy) > 0.5 && Math.abs(dy) < pc.h * 0.5 && Math.abs(dh2) < 0.5) {
            out.push(`${dir} head ${prev.head}->${s.head}: vertical jump of ${dy.toFixed(1)}px inside one visual line`);
          }
        }
      }
      prev = s;
    }
  }
  if (run.homeEnd) {
    for (const [k, s] of [['Home', run.homeEnd.home], ['End', run.homeEnd.end]] as const) {
      if (!s.caret || !s.caret.shown || s.caret.h < 1 || !s.caret.inScroller) out.push(`${k} from mid-line: invisible caret ${fmt(s)}`);
      if (s.insideHidden) out.push(`${k} from mid-line lands inside hidden range ${s.insideHidden.from}-${s.insideHidden.to}`);
      if (k === 'Home' && hung && s.head !== first) out.push(`Home from mid-line lands at ${s.head}, not the text start ${first}`);
      // Home/End are line-local: leaving the line means the line has no height
      // of its own (a hung marker alone on it) and the key fell through.
      if (s.line !== run.n) out.push(`${k} from mid-line of line ${run.n} lands on line ${s.line} (head ${s.head})`);
    }
  }
  return out;
}

for (const [i, text] of LINES.entries()) {
  const n = i + 1;
  if (n === LINES.length && text === '') continue; // the trailing newline's empty last line
  test(`line ${n} caret motion is reversible and visible: ${JSON.stringify(text.slice(0, 40))}`, async ({ page }, info) => {
    await mountCaretMotion(page, DOC);
    const run = await recordLine(page, n);
    if (process.env.CARET_MOTION_DUMP) {
      appendFileSync(process.env.CARET_MOTION_DUMP, JSON.stringify({ engine: info.project.name, n, text, run }) + '\n');
    }
    expect(analyse(run), `line ${n}`).toEqual([]);
  });
}

// Vertical pass: ArrowDown from the first line to the last and ArrowUp back
// must visit every line and retrace the same heads.
for (const col of [0, 5]) {
  test(`vertical pass at column ${col}: ArrowDown visits every line, ArrowUp retraces it`, async ({ page }, info) => {
    await mountCaretMotion(page, DOC);
    const total = await page.evaluate(() => window.__view.state.doc.lines);
    const first = await lineBounds(page, 1);
    const startHead = Math.min(first.from + col, first.to);
    await placeCaret(page, startHead);
    const down: CaretSnap[] = [await snap(page)];
    for (let i = 0; i < total * 4; i++) {
      await page.keyboard.press('ArrowDown');
      const s = await snap(page);
      if (s.head === down.at(-1)!.head) break;
      down.push(s);
    }
    const up: CaretSnap[] = [down.at(-1)!];
    for (let i = 0; i < total * 4; i++) {
      await page.keyboard.press('ArrowUp');
      const s = await snap(page);
      if (s.head === up.at(-1)!.head) break;
      up.push(s);
    }
    const dh = down.map((s) => s.head);
    const uh = up.map((s) => s.head);
    if (process.env.CARET_MOTION_DUMP) {
      appendFileSync(process.env.CARET_MOTION_DUMP, JSON.stringify({ engine: info.project.name, vertical: col, down: dh, up: uh, downLines: down.map((s) => s.line), upLines: up.map((s) => s.line) }) + '\n');
    }
    const visited = new Set(down.map((s) => s.line));
    const skipped: number[] = [];
    for (let l = 1; l <= total; l++) {
      const b = await lineBounds(page, l);
      const isLast = l === total && b.text === '';
      if (!visited.has(l) && !isLast) skipped.push(l);
    }
    const problems: string[] = [];
    if (skipped.length) problems.push(`ArrowDown skips lines ${skipped.join(',')}`);
    if (dh.at(-1) !== (await page.evaluate(() => window.__view.state.doc.length)) && !visited.has(total)) {
      problems.push(`ArrowDown stops at head ${dh.at(-1)} before the last line`);
    }
    if (uh.join() !== [...dh].reverse().join()) problems.push(`ArrowUp is not the inverse of ArrowDown: down ${dh.join(',')} / up ${uh.join(',')}`);
    expect(problems, `vertical pass col ${col}`).toEqual([]);
  });
}

// ── Soft-wrapped text: one visual row per press ──────────────────────────────
// The fixture barely wraps at 900px, so a 40-word paragraph at a 320px pane is
// what proves ArrowDown/ArrowUp walk the VISUAL rows (not whole lines), retrace,
// and that Shift extends and shrinks from a fixed anchor.
const WRAP_DOC = ['first line', '', Array.from({ length: 40 }, (_, i) => `word${i}`).join(' '), '', '> quote line', '', 'last line', ''].join('\n');

interface Pos { anchor: number; head: number; y: number | null; line: number }
const pos = (page: Page): Promise<Pos> =>
  page.evaluate(() => {
    const v = window.__view;
    const s = v.state.selection.main;
    const c = v.coordsAtPos(s.head, s.assoc || 1);
    return { anchor: s.anchor, head: s.head, y: c ? Math.round(c.top) : null, line: v.state.doc.lineAt(s.head).number };
  });

test('320px pane: ArrowDown moves one visual row per press, ArrowUp retraces, Shift extends and shrinks', async ({ page }) => {
  await mountCaretMotion(page, WRAP_DOC, { width: 320, height: 700 });
  const start = WRAP_DOC.indexOf('word0') + 2;
  const rows = await page.evaluate(() => {
    const v = window.__view;
    const l = v.state.doc.line(3);
    const ys = new Set<number>();
    for (let p = l.from; p <= l.to; p++) ys.add(Math.round(v.coordsAtPos(p, 1)!.top));
    return ys.size;
  });
  expect(rows, 'the paragraph must wrap to be a wrap test').toBeGreaterThan(4);
  await placeCaret(page, start);
  const down: Pos[] = [await pos(page)];
  for (let i = 0; i < rows - 1; i++) {
    await page.keyboard.press('ArrowDown');
    down.push(await pos(page));
  }
  expect(down.every((p) => p.line === 3), 'every press inside the paragraph stays on its line').toBe(true);
  expect(new Set(down.map((p) => p.y)).size, 'one new visual row per press').toBe(down.length);
  const up: Pos[] = [down.at(-1)!];
  for (let i = 0; i < rows - 1; i++) {
    await page.keyboard.press('ArrowUp');
    up.push(await pos(page));
  }
  expect(up.map((p) => p.head)).toEqual(down.map((p) => p.head).reverse());

  await placeCaret(page, start);
  const grown: Pos[] = [];
  for (let i = 0; i < 3; i++) {
    await page.keyboard.press('Shift+ArrowDown');
    grown.push(await pos(page));
  }
  expect(grown.every((p) => p.anchor === start), 'the anchor stays put').toBe(true);
  expect(grown.map((p) => p.head)).toEqual([...grown.map((p) => p.head)].sort((a, b) => a - b));
  expect(new Set(grown.map((p) => p.y)).size, 'the head advances a row per press').toBe(3);
  for (let i = 1; i >= 0; i--) {
    await page.keyboard.press('Shift+ArrowUp');
    const p = await pos(page);
    expect(p.anchor).toBe(start);
    expect(p.head, 'Shift-ArrowUp shrinks back along the same path').toBe(grown[i].head);
  }
});

// ── A picture below its source line ──────────────────────────────────────────
// The line after a picture lies a whole picture further down, outside the
// rendered viewport; ArrowDown must still land on it, and End / ArrowRight on
// the source line are not vertical moves, so they must not scroll.
const PIC_DOC = 'before\n\n![[images/logo.png]]\n\nafter one\n\nafter two\n';
const scrollTop = (page: Page) => page.evaluate(() => window.__view.scrollDOM.scrollTop);
const caretInPane = (page: Page) =>
  page.evaluate(() => {
    const c = document.querySelector('.cm-cursor')?.getBoundingClientRect();
    const s = window.__view.scrollDOM.getBoundingClientRect();
    return !!c && c.top >= s.top - 1 && c.bottom <= s.bottom + 1;
  });

test('End and ArrowRight on a picture source line do not scroll', async ({ page }) => {
  await mountCaretMotion(page, PIC_DOC, { width: 900, height: 300 });
  const line = PIC_DOC.indexOf('![[');
  await placeCaret(page, line + 2);
  const top = await scrollTop(page);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('End');
  await page.keyboard.press('Home');
  expect(await scrollTop(page)).toBe(top);
  expect(await caretInPane(page)).toBe(true);
});

for (const height of [700, 200]) {
  test(`ArrowDown past a picture lands on the next line and ArrowUp comes back (${height}px pane${height < 400 ? ', picture taller than the pane' : ''})`, async ({ page }) => {
    await mountCaretMotion(page, PIC_DOC, { width: 900, height });
    const srcFrom = PIC_DOC.indexOf('![[');
    const textStart = srcFrom + 1; // the embed's `!` hangs in the margin as one atomic step
    const afterFrom = PIC_DOC.indexOf('after one');
    await placeCaret(page, srcFrom);
    const lineOf = (head: number) => PIC_DOC.slice(0, head).split('\n').length;
    // The source line may itself be one row; step down until the line changes.
    await page.keyboard.press('ArrowDown');
    let p = await pos(page);
    expect(lineOf(p.head), 'the next line, not past it').toBe(lineOf(srcFrom) + 1);
    expect(await caretInPane(page), 'the caret stays visible').toBe(true);
    await page.keyboard.press('ArrowDown');
    p = await pos(page);
    expect(p.head).toBe(afterFrom);
    expect(await caretInPane(page)).toBe(true);
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('ArrowUp');
    expect((await pos(page)).head).toBe(textStart);
    expect(await caretInPane(page)).toBe(true);
  });
}

// A picture far taller than the pane. CM6 replaces the viewport with a window
// around a scroll target, so rendering the neighbour must not push the caret's
// own line out of it, or the move starts from an estimated position.
// `tall.png` is a 100x4000 file the editor caps at IMAGE_HEIGHT_CAP; the
// unsized one has no cap to lean on and really lays out thousands of px tall.
for (const pic of ['tall.png', 'tall-unsized.png']) {
  for (const height of [700, 200]) {
    test(`ArrowDown/ArrowUp across ${pic} keeps both lines rendered (${height}px pane)`, async ({ page }) => {
      const doc = `before\n\n![[images/${pic}]]\n\nafter one\n\nafter two\n`;
      await mountCaretMotion(page, doc, { width: 900, height });
      const srcFrom = doc.indexOf('![[');
      const textStart = srcFrom + 1; // right of the hung `!`
      const afterFrom = doc.indexOf('after one');
      const lineOf = (head: number) => doc.slice(0, head).split('\n').length;
      const rendered = (head: number) =>
        page.evaluate((h) => window.__view.viewport.from <= h && h <= window.__view.viewport.to, head);
      if (pic === 'tall-unsized.png') {
        const rowH = await page.evaluate(() => document.querySelector<HTMLElement>('.cm-lp-image-row')!.offsetHeight);
        expect(rowH, 'the fixture really is taller than the viewport margin').toBeGreaterThan(height + 500);
      }
      await placeCaret(page, srcFrom);
      await page.keyboard.press('ArrowDown'); // the blank line below the source
      expect(lineOf((await pos(page)).head), 'the next line, not past it').toBe(lineOf(srcFrom) + 1);
      await page.keyboard.press('ArrowDown');
      let p = await pos(page);
      expect(p.head, 'lands on the first line after the picture').toBe(afterFrom);
      expect(await caretInPane(page), 'the caret is visible').toBe(true);
      expect(await rendered(p.head), 'the caret line is rendered').toBe(true);
      await page.keyboard.press('ArrowUp');
      await page.keyboard.press('ArrowUp');
      p = await pos(page);
      expect(p.head, 'ArrowUp returns to the source line').toBe(textStart);
      expect(await caretInPane(page)).toBe(true);
      expect(await rendered(p.head)).toBe(true);

      // Shift-ArrowDown from the blank line below the source extends to the next line.
      const blank = srcFrom + '![[images/'.length + pic.length + 3;
      await placeCaret(page, blank);
      await page.keyboard.press('Shift+ArrowDown');
      p = await pos(page);
      expect(p.anchor).toBe(blank);
      expect(p.head, 'Shift-ArrowDown extends to the line after the picture').toBe(afterFrom);
    });
  }
}

// Landing is exact only when the target line is rendered: an unrendered line
// has an estimated position, so a goal column mid-line lands on a different
// character. The runs differ only in the picture's height (the two file names
// are the same length, so the source line is the same width).
for (const height of [700, 200]) {
  test(`ArrowDown from the end of a tall picture's source line lands at the same column as under a short one (${height}px pane)`, async ({ page }) => {
    const at = async (pic: string) => {
      const doc = `${'intro\n'.repeat(3)}![[images/${pic}]]\nafter one is a long line of text that wraps nowhere near the end of the pane\n`;
      await mountCaretMotion(page, doc, { width: 900, height });
      const end = doc.indexOf(']]') + 2;
      await placeCaret(page, end);
      await page.keyboard.press('ArrowDown');
      const down = (await pos(page)).head - doc.indexOf('after one');
      await placeCaret(page, end);
      await page.keyboard.press('Shift+ArrowDown');
      return [down, (await pos(page)).head - doc.indexOf('after one')];
    };
    const small = await at('flat-unsized.png');
    const tall = await at('tall-unsized.png');
    expect(tall, 'same character as when the target line is rendered (move, then extend)').toEqual(small);
  });
}

// ── The caret never enters the margin ────────────────────────────────────────
// A hung heading or quote marker is not a caret position (the caret never
// enters the margin). Each case below is one gesture
// a writer makes at an indicator.
const INDICATOR_DOC = ['first line', '## Heading two', '> A quote', '', 'last'].join('\n');
const H = { from: INDICATOR_DOC.indexOf('## '), text: INDICATOR_DOC.indexOf('## ') + 3 };
const Q = { from: INDICATOR_DOC.indexOf('> '), text: INDICATOR_DOC.indexOf('> ') + 2 };
const sel = (page: Page) =>
  page.evaluate(() => {
    const s = window.__view.state;
    const r = s.selection.main;
    return { anchor: r.anchor, head: r.head, text: s.sliceDoc(r.from, r.to) };
  });


for (const [name, at] of [['heading', H], ['quote', Q]] as const) {
  test(`${name}: ← from the text start goes to the end of the previous line, → comes back`, async ({ page }) => {
    await mountCaretMotion(page, INDICATOR_DOC);
    await placeCaret(page, at.text);
    await page.keyboard.press('ArrowLeft');
    const prevEnd = at.from - 1;
    expect((await snap(page)).head).toBe(prevEnd);
    await page.keyboard.press('ArrowRight');
    const back = await snap(page);
    expect(back.head).toBe(at.text);
    expect(back.caret!.xInTextColumn!, 'drawn on the text side, not in the margin').toBeGreaterThanOrEqual(-1);
  });

  test(`${name}: Home and a pointer click in the margin land on the text start`, async ({ page }) => {
    await mountCaretMotion(page, INDICATOR_DOC);
    await placeCaret(page, at.text + 1);
    await page.keyboard.press('Home');
    expect((await snap(page)).head).toBe(at.text);

    // A click in the margin beside the indicator, not on it.
    await placeCaret(page, 0);
    const spot = await page.evaluate((from) => {
      const view = window.__view;
      const line = view.domAtPos(from).node;
      const el = (line.nodeType === 1 ? (line as HTMLElement) : line.parentElement)!.closest('.cm-line')!;
      const hang = el.querySelector('.cm-hang')!.getBoundingClientRect();
      return { x: hang.left - 6, y: hang.top + hang.height / 2 };
    }, at.from);
    await page.mouse.click(spot.x, spot.y);
    const after = await snap(page);
    expect(after.head, 'a click left of the indicator puts the caret at the text start').toBe(at.text);
    expect(after.caret!.xInTextColumn!).toBeGreaterThanOrEqual(-1);
  });

  test(`${name}: Shift-↓ from the previous line end and a triple click select the indicator too`, async ({ page }) => {
    await mountCaretMotion(page, INDICATOR_DOC);
    await placeCaret(page, at.from - 1);
    await page.keyboard.press('Shift+ArrowDown');
    const extended = await sel(page);
    expect(extended.anchor).toBe(at.from - 1);
    expect(extended.text.startsWith('\n' + INDICATOR_DOC.slice(at.from, at.text)), `copy gives the indicator, got ${JSON.stringify(extended.text)}`).toBe(true);

    await placeCaret(page, 0);
    await page.evaluate(() => window.__view.focus());
    const word = await page.evaluate((p) => {
      const c = window.__view.coordsAtPos(p, 1)!;
      return { x: c.left + 8, y: (c.top + c.bottom) / 2 };
    }, at.text);
    await page.mouse.click(word.x, word.y, { clickCount: 3 });
    const triple = await sel(page);
    expect(triple.text.startsWith(INDICATOR_DOC.slice(at.from, at.text)), `a selected line keeps its indicator, got ${JSON.stringify(triple.text)}`).toBe(true);
  });
}

// A selection's head obeys the same rule as the caret: it is never at a hung
// line's start, where the caret would be DRAWN in the margin. The anchor may be
// anywhere (a whole-line selection includes the indicator), so what is asserted
// is the head, and the caret drawn at it.
const inColumn = (s: CaretSnap, what: string) => {
  expect(s.caret, `${what}: a caret is drawn at the head`).not.toBeNull();
  expect(s.caret!.xInTextColumn!, `${what}: drawn in the text column, not the margin`).toBeGreaterThanOrEqual(-1);
};

for (const [name, at] of [['heading', H], ['quote', Q]] as const) {
  test(`${name}: Shift-← from the text start puts the selection head at the previous line end, drawn in the text column`, async ({ page }) => {
    await mountCaretMotion(page, INDICATOR_DOC);
    await placeCaret(page, at.text);
    await page.keyboard.press('Shift+ArrowLeft');
    const s = await snap(page);
    expect(s.head).toBe(at.from - 1);
    expect((await sel(page)).anchor).toBe(at.text);
    inColumn(s, 'Shift-←');
  });

  test(`${name}: Shift-Home from mid-text selects to the text start, drawn in the text column`, async ({ page }) => {
    await mountCaretMotion(page, INDICATOR_DOC);
    await placeCaret(page, at.text + 3);
    await page.keyboard.press('Shift+Home');
    const s = await snap(page);
    expect(s.head).toBe(at.text);
    expect((await sel(page)).anchor).toBe(at.text + 3);
    inColumn(s, 'Shift-Home');
  });

  test(`${name}: Shift-↑ into the line from below lands in the text, drawn in the text column`, async ({ page }) => {
    await mountCaretMotion(page, INDICATOR_DOC);
    // The line below: the quote's text start for the heading, the empty line for the quote.
    const below = name === 'heading' ? Q.text : INDICATOR_DOC.indexOf('\n\n') + 1;
    await placeCaret(page, below);
    await page.keyboard.press('Shift+ArrowUp');
    const s = await snap(page);
    expect(s.head, 'the head is on the hung line, at or after its text start').toBeGreaterThanOrEqual(at.text);
    expect(s.head).toBeLessThanOrEqual(below);
    inColumn(s, 'Shift-↑');
  });

  for (const from of ['above', 'below'] as const) {
    test(`${name}: a drag from ${from} that ends in the margin puts the head ${from === 'above' ? 'at the line start, covering the break and not the marker' : 'in the text, drawn in the text column'}`, async ({ page }) => {
      await mountCaretMotion(page, INDICATOR_DOC);
      const start = from === 'above' ? 3 : INDICATOR_DOC.length - 1; // inside "first line" / inside "last"
      const margin = await page.evaluate((lineFrom) => {
        const line = window.__view.domAtPos(lineFrom).node;
        const el = (line.nodeType === 1 ? (line as HTMLElement) : line.parentElement)!.closest('.cm-line')!;
        const hang = el.querySelector('.cm-hang')!.getBoundingClientRect();
        return { x: hang.left - 6, y: hang.top + hang.height / 2 };
      }, at.from);
      const down = await page.evaluate((p) => {
        const c = window.__view.coordsAtPos(p, 1)!;
        return { x: c.left + 1, y: (c.top + c.bottom) / 2 };
      }, start);
      await page.mouse.move(down.x, down.y);
      await page.mouse.down();
      await page.mouse.move(margin.x, margin.y, { steps: 6 });
      await page.mouse.up();
      const s = await snap(page);
      const r = await sel(page);
      expect(r.anchor, 'the drag started where it was pressed').toBe(start);
      expect(s.head, `the head: ${from === 'above' ? 'the line start' : 'the end of the previous line'}`).toBe(from === 'above' ? at.from : at.from - 1);
      if (from === 'below') inColumn(s, 'drag');
    });
  }
}

test('fences, $$ and footnote definitions are ordinary characters: ← and → step one at a time through them', async ({ page }) => {
  const doc = ['```js', 'x', '```', '', '$$', 'y', '$$', '', 'a[^1]', '', '[^1]: note', ''].join('\n');
  await mountCaretMotion(page, doc);
  for (const lead of ['```', '$$', '[^1]:']) {
    const from = doc.indexOf('\n' + lead) + 1 || doc.indexOf(lead);
    await placeCaret(page, from);
    for (let i = 1; i <= lead.length; i++) {
      await page.keyboard.press('ArrowRight');
      const s = await snap(page);
      expect(s.head, `${lead}: → steps one character`).toBe(from + i);
      expect(s.caret!.xInTextColumn!, `${lead}: caret in the text column`).toBeGreaterThanOrEqual(-1);
    }
  }

});

// ── Editing an indicator ────────────────────────────────────────────
test('Backspace at a heading\'s text start removes one level, ⌘Z restores it, and the caret stays in the text column', async ({ page }) => {
  await mountCaretMotion(page, '### Title\n\nbody');
  await placeCaret(page, 4);
  const doc = () => page.evaluate(() => window.__view.state.doc.line(1).text);
  for (const [want, head] of [['## Title', 3], ['# Title', 2], ['Title', 0]] as const) {
    await page.keyboard.press('Backspace');
    expect(await doc()).toBe(want);
    const s = await snap(page);
    expect(s.head).toBe(head);
    expect(s.caret!.xInTextColumn!).toBeGreaterThanOrEqual(-1);
  }
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  expect(await doc(), 'one undo step restores the level').toBe('# Title');
});

test('Ctrl-H (the macOS backspace) removes one level at a heading\'s text start, like Backspace', async ({ page }) => {
  test.skip(process.platform !== 'darwin', 'Ctrl-H is the backspace only on macOS');
  await mountCaretMotion(page, '### Title\n\nbody');
  await placeCaret(page, 4);
  await page.keyboard.press('Control+h');
  expect(await page.evaluate(() => window.__view.state.doc.line(1).text)).toBe('## Title');
  const s = await snap(page);
  expect(s.head).toBe(3);
  expect(s.caret!.xInTextColumn!).toBeGreaterThanOrEqual(-1);
});

test('hovering an indicator brightens it and names the line type; a click opens the line-type menu with the caret at the text start', async ({ page }) => {
  await mountCaretMotion(page, '## Heading two\n\n> A quote\n');
  const hang = page.locator('.cm-line .cm-hang[data-indicator="heading"]');
  await expect(hang).toHaveAttribute('data-tooltip', 'Heading 2');
  await expect(page.locator('.cm-hang[data-indicator="quote"]')).toHaveAttribute('data-tooltip', 'Quote');
  const colour = () => hang.evaluate((el) => getComputedStyle(el).color);
  const rest = await colour();
  await hang.hover();
  const hover = await colour();
  expect(hover, 'brighter (secondary) on hover').not.toBe(rest);
  expect(await hang.evaluate((el) => getComputedStyle(el).cursor), 'a heading marker is a grip').toBe('grab');

  await placeCaret(page, 12);
  await hang.click();
  await expect(page.locator('[role="menu"] [data-action]')).toHaveText(['Heading 1', 'Heading 2', 'Heading 3', 'Paragraph', 'Quote']);
  const s = await snap(page);
  expect(s.head, 'the press put the caret at the text start, not in the margin').toBe(3);
  expect(s.caret!.xInTextColumn!).toBeGreaterThanOrEqual(-1);
  await page.locator('[role="menu"] [data-action="heading-1"]').click();
  expect(await page.evaluate(() => window.__view.state.doc.line(1).text)).toBe('# Heading two');
});

// ── Tab on a list item ───────────────────────────────────────────────────────
// Tab/Shift-Tab indent and outdent a list item in the real editor (cm-list-indent.ts),
// with real key presses: the document changes, nested children move with the item,
// the caret stays drawn in the text column, and outside a list Tab still leaves the
// editor for the next control.
const TAB_DOC = '- one\n- two\n  - child\n- three\n\nplain\n';
const docText = (page: Page) => page.evaluate(() => window.__view.state.doc.toString());

test('Tab indents a list item with its children, Shift-Tab outdents it, the caret stays in the text column', async ({ page }) => {
  await mountCaretMotion(page, TAB_DOC, { width: 900, height: 700 });
  const two = await placeCaret(page, TAB_DOC.indexOf('two') + 1);
  expect(two.caret?.shown, 'the caret is drawn before Tab').toBe(true);
  await page.keyboard.press('Tab');
  expect(await docText(page)).toBe('- one\n  - two\n    - child\n- three\n\nplain\n');
  const after = await snap(page);
  expect(after.caret?.shown, 'the caret is still drawn after Tab').toBe(true);
  expect(after.caret!.xInTextColumn!, 'in the text column, not the margin').toBeGreaterThan(0);
  expect(after.caret!.x, 'moved right with the item').toBeGreaterThan(two.caret!.x + 2);
  await page.keyboard.press('Shift+Tab');
  expect(await docText(page)).toBe(TAB_DOC);
});

test('Tab outside a list does not edit and leaves the editor', async ({ page }) => {
  await mountCaretMotion(page, TAB_DOC + '\n[link](https://example.com)\n', { width: 900, height: 700 });
  await page.evaluate(() => { const b = document.createElement('button'); b.id = 'after'; b.textContent = 'next'; document.body.appendChild(b); });
  await placeCaret(page, TAB_DOC.indexOf('plain') + 2);
  await page.keyboard.press('Tab');
  expect(await docText(page)).toContain('\nplain\n');
  expect(await page.evaluate(() => !!document.activeElement?.closest('.cm-content')), 'focus moved on').toBe(false);
});
