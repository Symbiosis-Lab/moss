import { test, expect, type Page } from '../../support/browser-test';
import { mountCaretMotion, type InvokeStubs } from './harness/mount-caret-motion';

/**
 * RENDER GATE: "Expand" on a derived-text embed line. The real CmEditor is
 * mounted with the real stylesheet; `expand_derived` is answered by a stand-in
 * that replaces the embed lines of the files it holds text for, the way the
 * backend does. Invented names only.
 *
 *   npx playwright test --config=playwright/caret-motion.config.ts expand-derived
 */

const TEXT: Record<string, string> = {
  'summary-2019.pdf': '## Findings\n\nThe harvest rose.',
  'ledger-2020.pdf': 'Totals for the year.',
};

/** Lines `![[<file>#<fragment>]]` of a held file become its text; everything else is kept. */
function stubs(ready: Set<string>, calls: { n: number }): InvokeStubs {
  return {
    expand_derived: (body) => {
      calls.n++;
      let replaced = 0;
      const content = String(body.content).split('\n').map((line) => {
        const m = /^!\[\[([^#\]]+)#([^\]]+)\]\]$/.exec(line.trim());
        if (!m || !ready.has(m[1]) || m[2].includes('=')) return line;
        replaced++;
        return TEXT[m[1]];
      }).join('\n');
      return { content, replaced };
    },
  };
}

const DOC = [
  'Intro line',
  '',
  '![[summary-2019.pdf#text]]',
  '',
  '![[summary-2019.pdf]]',
  '',
  '![[reading-2020.pdf#text]]',
  '',
  '![[notes]]',
  '',
  '![[summary-2019.pdf#page=3]]',
].join('\n');

const buttons = (page: Page) => page.locator('.cm-content button.cm-expand-derived');
const linesWithButton = (page: Page) => page.evaluate(() =>
  [...document.querySelectorAll('.cm-content button.cm-expand-derived')].map((b) => b.closest('.cm-line')!.textContent!.replace(/Expand$/, '')));

test('only a ready #text line carries the action', async ({ page }) => {
  await mountCaretMotion(page, DOC, undefined, undefined, stubs(new Set(['summary-2019.pdf']), { n: 0 }));
  await expect(buttons(page)).toHaveCount(1);
  expect(await linesWithButton(page)).toEqual(['![[summary-2019.pdf#text]]']);
  await expect(buttons(page).first()).toHaveText('Expand');
});

test('nothing is offered while the text is pending or after the file was skipped', async ({ page }) => {
  await mountCaretMotion(page, DOC, undefined, undefined, stubs(new Set(), { n: 0 }));
  await page.waitForTimeout(300);
  await expect(buttons(page)).toHaveCount(0);
});

test('one probe on open, none while typing', async ({ page }) => {
  const calls = { n: 0 };
  await mountCaretMotion(page, DOC, undefined, undefined, stubs(new Set(['summary-2019.pdf']), calls));
  await expect(buttons(page)).toHaveCount(1);
  const opened = calls.n;
  await page.locator('.cm-content').click();
  await page.keyboard.type('abc def');
  await page.waitForTimeout(200);
  expect(calls.n).toBe(opened);
  await expect(buttons(page)).toHaveCount(1);
});

test('clicking replaces the line with the text, saves like typing, and one undo restores it', async ({ page }) => {
  await mountCaretMotion(page, DOC, undefined, undefined, stubs(new Set(['summary-2019.pdf']), { n: 0 }));
  await expect(buttons(page)).toHaveCount(1);
  const before = await page.evaluate(() => {
    window.__changes = 0;
    // The edit must be filed as typing is: auto-save and the undo history key off its user event.
    const w = window as unknown as { __events: (string | undefined)[] };
    w.__events = [];
    const dispatch = window.__view.dispatch.bind(window.__view) as (spec: { userEvent?: string; changes?: unknown }) => void;
    (window.__view as unknown as { dispatch: typeof dispatch }).dispatch = (spec) => { if (spec.changes) w.__events.push(spec.userEvent); dispatch(spec); };
    return window.__view.state.doc.toString();
  });
  await buttons(page).click();
  await expect(buttons(page)).toHaveCount(0);
  const after = await page.evaluate(() => window.__view.state.doc.toString());
  expect(after).toBe(before.replace('![[summary-2019.pdf#text]]', TEXT['summary-2019.pdf']));
  expect(await page.evaluate(() => window.__changes)).toBeGreaterThan(0);
  const events = await page.evaluate(() => (window as unknown as { __events: string[] }).__events);
  expect(events).toHaveLength(1);
  expect(events[0]).toMatch(/^input/);
  await page.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+z');
  await expect(buttons(page)).toHaveCount(1);
  expect(await page.evaluate(() => window.__view.state.doc.toString())).toBe(before);
});

test('with several ready embeds each action expands only its own line', async ({ page }) => {
  const doc = 'a\n\n![[summary-2019.pdf#text]]\n\nmid\n\n![[ledger-2020.pdf#text]]\n';
  await mountCaretMotion(page, doc, undefined, undefined, stubs(new Set(['summary-2019.pdf', 'ledger-2020.pdf']), { n: 0 }));
  await expect(buttons(page)).toHaveCount(2);
  await buttons(page).nth(1).click();
  await expect(buttons(page)).toHaveCount(1); // the edit has landed
  expect(await page.evaluate(() => window.__view.state.doc.toString()))
    .toBe('a\n\n![[summary-2019.pdf#text]]\n\nmid\n\nTotals for the year.\n');
  await expect(buttons(page)).toHaveCount(1);
});

test('the action disappears without an edit when the text stopped being ready', async ({ page }) => {
  const ready = new Set(['summary-2019.pdf']);
  await mountCaretMotion(page, DOC, undefined, undefined, stubs(ready, { n: 0 }));
  await expect(buttons(page)).toHaveCount(1);
  ready.clear();
  const before = await page.evaluate(() => window.__view.state.doc.toString());
  await buttons(page).click();
  await expect(buttons(page)).toHaveCount(0);
  expect(await page.evaluate(() => window.__view.state.doc.toString())).toBe(before);
});

test('adjacent ready embeds: the action expands the line it is on and not its neighbour', async ({ page }) => {
  const doc = 'a\n![[summary-2019.pdf#text]]\n![[ledger-2020.pdf#text]]\n';
  await mountCaretMotion(page, doc, undefined, undefined, stubs(new Set(['summary-2019.pdf', 'ledger-2020.pdf']), { n: 0 }));
  await expect(buttons(page)).toHaveCount(2);
  await buttons(page).nth(1).click();
  await expect(buttons(page)).toHaveCount(1);
  expect(await page.evaluate(() => window.__view.state.doc.toString()))
    .toBe('a\n![[summary-2019.pdf#text]]\nTotals for the year.\n');
});

// Pictures for review, not assertions: SHOTS=<dir> writes the three states of the two-line page.
test('screenshots of the two-line page', async ({ page }) => {
  test.skip(!process.env.SHOTS, 'only when SHOTS names a directory');
  const doc = '![[summary-2019.pdf#text]]\n\n![[summary-2019.pdf]]\n';
  const shot = (name: string) => page.screenshot({ path: `${process.env.SHOTS}/${name}.png` });
  await mountCaretMotion(page, doc, { width: 640, height: 260 }, 'summary-2019', stubs(new Set(['summary-2019.pdf']), { n: 0 }));
  await expect(buttons(page)).toHaveCount(1);
  await shot('5-expand-ready');
  await buttons(page).click();
  await expect(buttons(page)).toHaveCount(0);
  await shot('7-expanded');
  await mountCaretMotion(page, doc, { width: 640, height: 260 }, 'summary-2019', stubs(new Set(), { n: 0 }));
  await page.waitForTimeout(300);
  await shot('6-expand-pending');
});

/**
 * The stand-in for the engine's rule for each fact (`DerivedFacts::fact_for`): a ready first embed
 * writes `title` and `description` into a head that lists the field as inferred and has no value of
 * its own, and takes the field out of `inferred`.
 */
function stubsWithFacts(file: string, facts: { title: string; description: string }): InvokeStubs {
  const base = stubs(new Set([file]), { n: 0 });
  return {
    expand_derived: (body) => {
      const r = base.expand_derived(body) as { content: string; replaced: number };
      const m = /^---\n([\s\S]*?)\n---\n/.exec(r.content);
      if (!m || r.replaced === 0) return r;
      let fields = m[1];
      const inferred = (/^inferred: \[(.*)\]$/m.exec(fields)?.[1] ?? '').split(',').map(x => x.trim().replace(/"/g, '')).filter(Boolean);
      for (const key of ['title', 'description'] as const) {
        if (!inferred.includes(key) || new RegExp(`^${key}:`, 'm').test(fields)) continue;
        inferred.splice(inferred.indexOf(key), 1);
        fields += `\n${key}: ${facts[key]}`;
      }
      fields = fields.replace(/^inferred:.*\n?/m, '').replace(/\n$/, '');
      if (inferred.length) fields = `inferred: [${inferred.map(i => `"${i}"`).join(', ')}]\n${fields}`;
      return { ...r, content: `---\n${fields}\n---\n${r.content.slice(m[0].length)}` };
    },
  };
}

const FACTS = { title: 'Summary of 2019', description: 'The harvest rose.' };
const STUB_DOC = '![[summary-2019.pdf#text]]\n\n![[summary-2019.pdf]]\n';
const chipText = (page: Page) => page.locator('#chip-host').innerText();

test('Expand writes the inferred title and description through the store, and one undo brings the embed back first', async ({ page }) => {
  await mountCaretMotion(page, STUB_DOC, undefined, undefined, stubsWithFacts('summary-2019.pdf', FACTS), { inferred: ['title', 'description'] });
  await expect(buttons(page)).toHaveCount(1);
  await buttons(page).click();
  await expect(buttons(page)).toHaveCount(0);
  expect(await chipText(page)).toContain('Summary of 2019');
  expect(await chipText(page)).toContain('The harvest rose.');
  const saved = await page.evaluate(() => window.__saved);
  expect(saved).toMatchObject({ title: 'Summary of 2019', description: 'The harvest rose.' });
  expect(saved).not.toHaveProperty('inferred');
  // The first ⌘Z restores the embed line, the title not yet touched.
  await page.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+z');
  await expect(buttons(page)).toHaveCount(1);
  expect(await page.evaluate(() => window.__view.state.doc.toString())).toBe(STUB_DOC);
});

test('a page with a title of its own keeps it', async ({ page }) => {
  await mountCaretMotion(page, STUB_DOC, undefined, undefined, stubsWithFacts('summary-2019.pdf', FACTS), { inferred: ['title', 'description'], title: 'Our name' });
  await buttons(page).click();
  await expect(buttons(page)).toHaveCount(0);
  const values = await page.evaluate(() => window.__store!.getValues());
  expect(values.title).toBe('Our name');
});

test('a page with a description of its own keeps it, and still takes the title', async ({ page }) => {
  await mountCaretMotion(page, STUB_DOC, undefined, undefined, stubsWithFacts('summary-2019.pdf', FACTS), { inferred: ['title', 'description'], description: 'Our words' });
  await buttons(page).click();
  await expect(buttons(page)).toHaveCount(0);
  const values = await page.evaluate(() => window.__store!.getValues());
  expect(values).toMatchObject({ title: 'Summary of 2019', description: 'Our words' });
});
