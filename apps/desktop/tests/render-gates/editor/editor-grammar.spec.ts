/**
 * The editor's grammar: which verbs each noun offers, read from the SHIPPED
 * menus on real rows (harness/create-menu-harness.ts), in a site and in a
 * loose document's folder (document mode). The result is the data the
 * grammar workbench draws (design-system/editor-grammar.json), so a
 * verb added, renamed or rekeyed shows up as a diff of that file.
 *
 *   npx playwright test -c playwright/create-menu.config.ts editor-grammar
 *   GRAMMAR_WRITE=1 npx playwright test -c playwright/create-menu.config.ts editor-grammar --project=chromium
 */
import { test, expect, newPage, type Page } from '../../support/browser-test';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { mountCreateMenu } from './harness/mount-create-menu';

const OUT = resolve(dirname(fileURLToPath(import.meta.url)), '../../../design-system/editor-grammar.json');
const ESSAY = { id: 'tpl-essay', name: 'Essay', kind: 'page' as const, created_at: '2026-09-05', folder: null, langs: [] };

type Row = { verb: string; kbd?: string };
const NOUNS: Array<{ noun: string; how: string; open: (page: Page) => Promise<void> }> = [
  { noun: 'folder', how: 'right-click a folder row', open: (p) => p.locator('.nav-body .seg[data-path="posts/drafts"]').click({ button: 'right' }) },
  { noun: 'home page', how: "right-click a folder's home page", open: (p) => p.locator('.nav-body .seg[data-path="posts/index.md"]').click({ button: 'right' }) },
  { noun: 'page', how: 'right-click a page row', open: (p) => p.locator('.nav-body .seg[data-path="posts/post-04.md"]').click({ button: 'right' }) },
  { noun: 'image', how: 'right-click an image row', open: async (p) => {
    await p.click('.nav-body .seg[data-path="posts/drafts"] .chev');
    await p.locator('.nav-body .seg[data-path="posts/drafts/photo.jpg"]').click({ button: 'right' });
  } },
  { noun: 'new', how: 'the ＋▾ create menu', open: (p) => p.locator('#editor-create-caret').click() },
  // Last: a root right-click re-lists the tree at the root.
  { noun: 'site', how: 'right-click the root in the path bar', open: (p) => p.locator('.nav-bc-strip > .seg.bc[data-path=""]').click({ button: 'right' }) },
];

/** The open menu's groups, separators as boundaries; notes are kept as `note:` rows. */
async function readMenu(page: Page): Promise<Row[][]> {
  await expect(page.locator('.ctx-menu')).toHaveCount(1);
  return page.locator('.ctx-menu').evaluate((menu) => {
    const groups: Array<Array<{ verb: string; kbd?: string }>> = [[]];
    for (const el of Array.from(menu.querySelectorAll('.ctx-item, .ctx-sep, .ctx-hint'))) {
      if (el.classList.contains('ctx-sep')) { groups.push([]); continue; }
      if (el.classList.contains('ctx-hint')) { groups[groups.length - 1].push({ verb: `note: ${el.textContent!.trim()}` }); continue; }
      const kbd = el.querySelector('.ctx-kbd')?.textContent?.trim();
      groups[groups.length - 1].push({ verb: el.querySelector('.ctx-label')!.textContent!.trim(), ...(kbd ? { kbd } : {}) });
    }
    return groups.filter((g) => g.length);
  });
}

async function readAll(page: Page, site: boolean) {
  // The file records the Mac's shortcuts; Linux and Windows name the same keys as Ctrl+N.
  await mountCreateMenu(page, { site, templates: [ESSAY], width: 360 });
  await page.evaluate(() => {
    Object.defineProperty(navigator, 'platform', { get: () => 'MacIntel' });
    Object.defineProperty(navigator, 'userAgentData', { get: () => ({ platform: 'macOS' }) });
  });
  await page.click('.nav-bc-strip .seg.bc[data-path="posts"] .chev');
  await expect(page.locator('.nav-body .seg[data-path="posts/drafts"]')).toHaveCount(1);
  const out: Record<string, Row[][]> = {};
  for (const n of NOUNS) {
    await n.open(page);
    out[n.noun] = await readMenu(page);
    await page.keyboard.press('Escape');
    await expect(page.locator('.ctx-menu')).toHaveCount(0);
  }
  return out;
}

test('the grammar file is what the menus offer, in a site and in a plain folder', async ({ page, holder }) => {
  const inSite = await readAll(page, true);
  const other = await newPage(await holder.newContext());
  const inFolder = await readAll(other, false);
  await other.close();
  const grammar = {
    source: 'tests/render-gates/editor/editor-grammar.spec.ts',
    contexts: { site: 'a site is open (preview mode)', folder: "a .md file opened on its own: its folder, no site (document mode)" },
    nouns: NOUNS.map((n) => ({ noun: n.noun, how: n.how, site: inSite[n.noun], folder: inFolder[n.noun] })),
  };
  const text = JSON.stringify(grammar, null, 1) + '\n';
  if (process.env.GRAMMAR_WRITE) writeFileSync(OUT, text);
  expect(text, 'regenerate with GRAMMAR_WRITE=1 (see the header)').toBe(readFileSync(OUT, 'utf8'));
});

test('one verb, one key: a verb carries the same shortcut on every noun that offers it', () => {
  const grammar = JSON.parse(readFileSync(OUT, 'utf8')) as { nouns: Array<{ noun: string; site: Row[][]; folder: Row[][] }> };
  const keys = new Map<string, Set<string>>();
  for (const n of grammar.nouns) for (const ctx of [n.site, n.folder]) for (const r of ctx.flat()) {
    if (r.verb.startsWith('note:')) continue;
    if (!keys.has(r.verb)) keys.set(r.verb, new Set());
    keys.get(r.verb)!.add(r.kbd ?? '');
  }
  const split = [...keys].filter(([, k]) => k.size > 1).map(([v, k]) => `${v}: ${[...k].map((x) => x || '(none)').join(' / ')}`);
  expect(split).toEqual([]);
});

/** Verbs whose object only a site has: its template store, publish history, URL import into its pages, a folder's home page. */
const SITE_ONLY = /template|versions|import from url|create home page/i;

test('a plain folder offers no verb that needs a site', () => {
  const grammar = JSON.parse(readFileSync(OUT, 'utf8')) as { nouns: Array<{ noun: string; folder: Row[][] }> };
  const siteOnly = grammar.nouns.flatMap((n) => n.folder.flat().filter((r) => SITE_ONLY.test(r.verb)).map((r) => `${n.noun}: ${r.verb}`));
  expect(siteOnly).toEqual([]);
});
