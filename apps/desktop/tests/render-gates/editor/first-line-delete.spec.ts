import { test, expect, type Page } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';

/**
 * RENDER GATE: the first line of the document can be deleted, with real key
 * presses on the REAL editor (same harness as caret-motion.spec.ts).
 *
 * The bug: a selection head that would land in line 1's heading or quote
 * indicator was moved to the text start, and on line 1 nothing precedes it to carry on to. So no selection
 * could ever cover `## `: Shift-↑ from below, or from the line's end, stopped
 * short, and selecting the line and pressing Delete left the marker behind.
 * Such a head goes to the document start. Every other line is
 * pinned as a control.
 *
 * The harness mounts the body only, as the app does (frontmatter lives in the
 * property bar), so the test document is '\n\n## Heading three'.
 *
 *   npx playwright test --config=playwright/caret-motion.config.ts
 */

const press = async (page: Page, ...keys: string[]) => { for (const k of keys) await page.keyboard.press(k); };
const caret = (page: Page, pos: number) => page.evaluate((p) => {
  window.__view.dispatch({ selection: { anchor: p } });
  window.__view.focus();
}, pos);
const docOf = (page: Page) => page.evaluate(() => window.__view.state.doc.toString());
const lineStart = (doc: string, n: number) => doc.split('\n').slice(0, n - 1).reduce((a, l) => a + l.length + 1, 0);
const left = (n: number) => Array<string>(n).fill('Shift+ArrowLeft');

interface Case { name: string; doc: string; run: (page: Page) => Promise<void>; want: string }
const cases: Case[] = [];
const add = (name: string, doc: string, want: string, run: (page: Page) => Promise<void>) => cases.push({ name, doc, want, run });

for (const [kind, first] of [['heading', '## Heading three'], ['quote', '> quoted']] as const) {
  const doc = `${first}\nnext`;
  // Backwards: a selection must be able to reach the marker (fitHead, extendLine).
  add(`${kind} first line: End, Shift-↑, Delete`, doc, '\nnext', async (p) => { await caret(p, 0); await press(p, 'End', 'Shift+ArrowUp', 'Delete'); });
  add(`${kind} first line: line 2 start, Shift-↑, Delete`, doc, 'next', async (p) => { await caret(p, lineStart(doc, 2)); await press(p, 'Shift+ArrowUp', 'Delete'); });
  add(`${kind} first line: End, Shift-← x20, Delete`, doc, '\nnext', async (p) => { await caret(p, 0); await press(p, 'End', ...left(20), 'Delete'); });
  // Forwards: a caret at position 0 is pinned to the text start; a vertical extension must still start at the line start.
  add(`${kind} first line: Shift-↓, Delete`, doc, 'next', async (p) => { await caret(p, 0); await press(p, 'Shift+ArrowDown', 'Delete'); });
  add(`${kind} first line: Shift-PageDown, Delete`, doc, '', async (p) => { await caret(p, 0); await press(p, 'Shift+PageDown', 'Delete'); });
  add(`${kind} first line: Shift-⌘End, Delete`, doc, '', async (p) => { await caret(p, 0); await press(p, 'ControlOrMeta+Shift+End', 'Delete'); });
  // Control: the same line, selected by pointer, was never affected.
  add(`${kind} first line: triple-click, Delete`, doc, 'next', async (p) => { await p.locator('.cm-line').first().click({ clickCount: 3 }); await press(p, 'Delete'); });
}
// A blank first line has no indicator: Delete joins the next line.
add('blank first line: End, Shift-↑, Delete', '\nnext', 'next', async (p) => { await caret(p, 0); await press(p, 'End', 'Shift+ArrowUp', 'Delete'); });

// The user's editor-test.md: two blank lines, then a heading.
add('editor-test.md: Delete x2, then select the heading line away', '\n\n## Heading three', '', async (p) => { await caret(p, 0); await press(p, 'Delete', 'Delete', 'End', 'Shift+ArrowUp', 'Delete'); });
add('first line inside a quote: End, Shift-↑, Delete', '> ## h\nnext', '\nnext', async (p) => { await caret(p, 0); await press(p, 'End', 'Shift+ArrowUp', 'Delete'); });

// Forward on a hung line that is not the first.
add('line 3 heading: caret at its text start, Shift-↓, Delete', 'a\nb\n## H\nz', 'a\nb\nz', async (p) => { await caret(p, lineStart('a\nb\n## H\nz', 3)); await press(p, 'Shift+ArrowDown', 'Delete'); });
add('line 3 quote: caret at its text start, Shift-↓, Delete', 'a\nb\n> q\nz', 'a\nb\nz', async (p) => { await caret(p, lineStart('a\nb\n> q\nz', 3)); await press(p, 'Shift+ArrowDown', 'Delete'); });
// Horizontal Shift-→ from the text start selects text only: the marker stays.
add('heading: Shift-→ from the text start leaves the marker', '## Heading three\nnext', '## \nnext', async (p) => { await caret(p, 0); await press(p, ...Array<string>(13).fill('Shift+ArrowRight'), 'Delete'); });

// A blank line above a hung line: selecting the blank line (its break) must not take the margin marker below it.
// The head of a selection that reaches the next line's start stays at that start; only going on through the marker covers it.
const blankAbove = async (page: Page, n: number) => { await page.locator('.cm-line').nth(n).click({ clickCount: 3 }); };
for (const [kind, mark] of [['heading', '## H'], ['quote', '> q']] as const) {
  add(`blank first line above a ${kind}: triple-click, Delete`, `\n${mark}\nz`, `${mark}\nz`, async (p) => { await blankAbove(p, 0); await press(p, 'Delete'); });
  add(`blank line 2 above a ${kind}: triple-click, Delete`, `a\n\n${mark}\nz`, `a\n${mark}\nz`, async (p) => { await blankAbove(p, 1); await press(p, 'Delete'); });
  add(`blank first line above a ${kind}: Shift-→, Delete`, `\n${mark}\nz`, `${mark}\nz`, async (p) => { await caret(p, 0); await press(p, 'Shift+ArrowRight', 'Delete'); });
  add(`blank first line above a ${kind}: Shift-↓, Delete`, `\n${mark}\nz`, `${mark}\nz`, async (p) => { await caret(p, 0); await press(p, 'Shift+ArrowDown', 'Delete'); });
  add(`text line above a ${kind}: End, Shift-→, Delete joins and keeps the marker`, `a\n${mark}\nz`, `a${mark}\nz`, async (p) => { await caret(p, 1); await press(p, 'Shift+ArrowRight', 'Delete'); });
  // Controls: going on through the marker takes it; Backspace at the document start does nothing.
  add(`blank first line above a ${kind}: Shift-→ twice covers the marker`, `\n${mark}\nz`, `${kind === 'heading' ? 'H' : 'q'}\nz`, async (p) => { await caret(p, 0); await press(p, 'Shift+ArrowRight', 'Shift+ArrowRight', 'Delete'); });
  add(`blank first line above a ${kind}: Backspace at the document start is a no-op`, `\n${mark}\nz`, `\n${mark}\nz`, async (p) => { await caret(p, 0); await press(p, 'Backspace'); });
}
add('blank first line above a heading: Backspace at the text start removes one level', '\n## H\nz', '\n# H\nz', async (p) => { await caret(p, 4); await press(p, 'Backspace'); });

for (const c of cases) {
  test(c.name, async ({ page }) => {
    await mountCaretMotion(page, c.doc);
    await c.run(page);
    expect(await docOf(page)).toBe(c.want);
  });
}

// The title above the body is one surface with it: Backspace at the document
// start climbs into the title (the harness mounts one, wired as the app does).
const titleFocus = (page: Page) => page.evaluate(() => {
  const t = document.getElementById('editor-title')!;
  const sel = document.getSelection()!;
  return { focused: document.activeElement === t, atEnd: sel.isCollapsed && sel.anchorNode === t && sel.anchorOffset === t.childNodes.length, title: t.textContent };
});
const USER_DOC = '\n## Heading three\n\n\nA paragraph';
const titleCases: [string, string, string][] = [
  ['blank first line above the heading: the line goes, focus lands at the title end, heading intact', USER_DOC, USER_DOC.slice(1)],
  ['first line with text: nothing is merged into the title', 'text\nnext', 'text\nnext'],
  ['empty body', '', ''],
];
for (const [name, doc, want] of titleCases) {
  test(`title: ${name}`, async ({ page }) => {
    await mountCaretMotion(page, doc, undefined, 'Editor test');
    await caret(page, 0);
    await press(page, 'Backspace');
    expect(await docOf(page)).toBe(want);
    expect(await titleFocus(page)).toEqual({ focused: true, atEnd: true, title: 'Editor test' });
  });
}
test('title: Backspace at the text start of a heading on line 1 still removes one level and stays in the body', async ({ page }) => {
  await mountCaretMotion(page, '## H\nz', undefined, 'Editor test');
  await caret(page, 3);
  await press(page, 'Backspace');
  expect(await docOf(page)).toBe('# H\nz');
  expect((await titleFocus(page)).focused).toBe(false);
});
test('title: ArrowUp on line 1 climbs, and ⌘Z restores a removed blank line', async ({ page }) => {
  await mountCaretMotion(page, USER_DOC, undefined, 'Editor test');
  await caret(page, 0);
  await press(page, 'ArrowUp');
  expect((await titleFocus(page)).focused).toBe(true);
  await caret(page, 0);
  await press(page, 'Backspace');
  expect(await docOf(page)).toBe(USER_DOC.slice(1));
  await page.evaluate(() => { window.__view.focus(); });
  await press(page, 'ControlOrMeta+z');
  expect(await docOf(page)).toBe(USER_DOC);
});
