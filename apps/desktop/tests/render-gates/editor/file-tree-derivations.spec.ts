/**
 * Real-engine gate for the folder-derivation surfaces in the file tree: the
 * hint row under a folder whose files a plugin can show as pages, its failure
 * form, and the folder menu's Show/Stop showing item.
 *
 * WHY AN ENGINE
 * ─────────────
 * The row's job is geometric: it is the folder's first line, it starts after
 * the sibling rail (the guide line) and lines up with the file names beneath
 * it, and the rail must still end at the last child's icon now that one row
 * above it is not a file. jsdom has no layout; the harness mounts the shipped
 * controller under the real stylesheets, and the bindings stub answers
 * `derivationState` from the fixture each gate sets (mount-file-tree.ts).
 *
 * Fixtures use invented names only ("Reports", "summary-2019.pdf").
 *
 *   npx playwright test -c playwright/file-tree-gestures.config.ts file-tree-derivations
 */
import { test, expect, type Page } from '../../support/browser-test';
import { mountFileTree, reportsDerivation, type DerivationFixture } from './harness/mount-file-tree';

const FOLDER = '.nav-body .seg[data-path="Reports"]';
const GROUP = `${FOLDER} + [role="group"]`;
const HINT = `${GROUP} > .nav-hint-row`;

async function mountReports(page: Page, d: Partial<DerivationFixture> = {}, width?: number): Promise<void> {
  await mountFileTree(page, { derivations: [reportsDerivation(d)], width, height: 600 });
  // Reports sits in the site root, which a breadcrumb click no longer opens along with `posts`.
  await page.click('.nav-bc-strip .seg.bc[data-path=""] .chev');
  await page.click(`${FOLDER} .chev`);
  await expect(page.locator(`${GROUP} .seg`)).toHaveCount(2);
}

type Call = { name: string; args: unknown[] };
const calls = (page: Page, name: string) =>
  page.evaluate(n => (window as unknown as { __calls: Call[] }).__calls.filter(c => c.name === n), name);

const UNREADABLE = [
  { file: 'summary-2019.pdf', reason: 'password-protected', message: 'This PDF is password-protected.' },
];

test('an undecided folder shows its count and both actions as the first line under the folder', async ({ page }) => {
  await mountReports(page);
  const hint = page.locator(HINT);
  await expect(hint).toHaveCount(1);
  await expect(hint.locator('.nav-hint-label')).toHaveText('23 PDFs ·');
  await expect(hint.locator('button')).toHaveText(['Show as pages', 'Keep as files']);
  // Both are links at rest: the same colour and underline, neither muted.
  const look = await hint.locator('button').evaluateAll(bs => bs.map(b => { const c = getComputedStyle(b); return [c.color, c.textDecorationLine]; }));
  expect(look[0]).toEqual(look[1]);
  expect(look[1][1]).toBe('underline');
  // First child of the folder's group, in front of the files — and not a file.
  expect(await page.locator(GROUP).evaluate(g => g.firstElementChild?.classList.contains('nav-hint-row'))).toBe(true);
  expect(await hint.evaluate(el => el.matches('.seg') || el.hasAttribute('data-path') || el.hasAttribute('draggable'))).toBe(false);
  await expect(page.locator(`${GROUP} .seg`)).toHaveCount(2);
});

test('the hint starts after the guide line, lines up with the file names, and the guide still ends at the last file', async ({ page }) => {
  await mountReports(page);
  const m = await page.evaluate(({ group, hint, firstName }) => {
    const g = document.querySelector(group) as HTMLElement;
    const gr = g.getBoundingClientRect();
    const rail = getComputedStyle(g, '::before');
    const guideX = gr.left + parseFloat(rail.left);
    const guideBottom = gr.top + parseFloat(rail.top) + parseFloat(rail.height);
    const label = document.querySelector(`${hint} .nav-hint-label`) as HTMLElement;
    const segs = g.querySelectorAll<HTMLElement>(':scope > .seg');
    const lastSeg = segs[segs.length - 1].getBoundingClientRect();
    const name = (document.querySelector(firstName) as HTMLElement).getBoundingClientRect();
    return {
      guideX, textLeft: label.getBoundingClientRect().left, nameLeft: name.left,
      guideBottom, lastCentre: lastSeg.top + lastSeg.height / 2,
    };
  }, { group: GROUP, hint: HINT, firstName: `${GROUP} .seg .seg-name` });
  expect(m.textLeft).toBeGreaterThan(m.guideX);
  expect(Math.abs(m.textLeft - m.nameLeft)).toBeLessThanOrEqual(1);
  // The rail counts the hint as a row: without it the guide stops a row short.
  expect(Math.abs(m.guideBottom - m.lastCentre)).toBeLessThanOrEqual(1);
});

test('beside a home note the hint still lines up with the file names', async ({ page }) => {
  // A folder with a home note draws it inline after the folder name, and its
  // other files are shifted right to line up with it; the hint row is the
  // folder's first line and must move with them.
  await mountFileTree(page, { derivations: [reportsDerivation({ decision: 'show', skipped: UNREADABLE })], height: 600, reportsHome: true });
  await page.click('.nav-bc-strip .seg.bc[data-path=""] .chev');
  await page.click(`${FOLDER} .chev`);
  const hint = '.nav-hint-row[data-derive-path="Reports"]';
  await expect(page.locator(hint)).toHaveCount(1);
  const m = await page.evaluate(({ hint }) => {
    const label = document.querySelector(`${hint} .nav-hint-label`) as HTMLElement;
    const file = document.querySelector('.nav-body .seg[data-path="Reports/summary-2019.pdf"] .seg-name') as HTMLElement;
    return { textLeft: label.getBoundingClientRect().left, nameLeft: file.getBoundingClientRect().left };
  }, { hint });
  expect(Math.abs(m.textLeft - m.nameLeft)).toBeLessThanOrEqual(1);
});

test('a narrow tree wraps the two actions under the count', async ({ page }) => {
  await mountReports(page, {}, 240);
  const geo = await page.locator(HINT).evaluate(el => {
    const label = el.querySelector('.nav-hint-label')!.getBoundingClientRect();
    const actions = el.querySelector('.nav-hint-actions')!.getBoundingClientRect();
    return { labelBottom: label.bottom, actionsTop: actions.top, right: el.getBoundingClientRect().right, actionsRight: actions.right };
  });
  expect(geo.actionsTop).toBeGreaterThanOrEqual(geo.labelBottom - 1);
  expect(geo.actionsRight).toBeLessThanOrEqual(geo.right + 1);
});

test('no hint row for keep, for show without problems, or for a count of zero', async ({ page }) => {
  for (const d of [{ decision: 'keep' as const }, { decision: 'show' as const }, { count: 0 }]) {
    await mountReports(page, d);
    await expect(page.locator(HINT)).toHaveCount(0);
  }
});

test('a shown folder with an unreadable file says so, and Why lists the file and the reason', async ({ page }) => {
  await mountReports(page, { decision: 'show', skipped: UNREADABLE });
  const hint = page.locator(HINT);
  await expect(hint.locator('.nav-hint-label')).toHaveText("1 PDF can't be read ·");
  await expect(hint.locator('button')).toHaveText(['Why?']);
  await hint.locator('button').click();
  const note = page.locator('.ctx-menu');
  await expect(note).toHaveCount(1);
  await expect(note).toContainText('summary-2019.pdf — password-protected');
});

test('two unreadable files are counted together and both listed, skipped then failed', async ({ page }) => {
  await mountReports(page, {
    decision: 'show', skipped: UNREADABLE,
    failed: [{ file: 'annual-2020.pdf', message: 'the file is damaged' }],
  });
  await expect(page.locator(`${HINT} .nav-hint-label`)).toHaveText("2 PDFs can't be read ·");
  await page.locator(HINT).getByRole('button', { name: 'Why?' }).click();
  const notes = page.locator('.ctx-menu .ctx-hint');
  await expect(notes).toHaveText(['summary-2019.pdf — password-protected', 'annual-2020.pdf — the file is damaged']);
});

test('Show as pages and Keep as files write the decision, then the state removes the row', async ({ page }) => {
  await mountReports(page);
  await page.locator(HINT).getByRole('button', { name: 'Show as pages' }).click();
  await expect(page.locator(HINT)).toHaveCount(0);
  expect((await calls(page, 'setFolderDerivation')).map(c => c.args)).toEqual([['Reports/', { show: 'pdf' }]]);
  // The state was read again after the write — the row left because it said so.
  const names = await page.evaluate(() => (window as unknown as { __calls: Call[] }).__calls.map(c => c.name));
  expect(names.lastIndexOf('derivationState')).toBeGreaterThan(names.indexOf('setFolderDerivation'));

  await mountReports(page);
  await page.locator(HINT).getByRole('button', { name: 'Keep as files' }).click();
  await expect(page.locator(HINT)).toHaveCount(0);
  expect((await calls(page, 'setFolderDerivation')).map(c => c.args)).toEqual([['Reports/', 'keep']]);
});

test('the folder menu offers Show or Stop showing, only for a folder with files to show', async ({ page }) => {
  const item = page.locator('.ctx-menu .ctx-item', { hasText: /as pages/ });
  const openMenu = async (path: string) => {
    await page.click(`.nav-body .seg[data-path="${path}"]`, { button: 'right' });
    await expect(page.locator('.ctx-menu')).toHaveCount(1);
  };

  await mountReports(page);
  await openMenu('Reports');
  await expect(item).toHaveText('Show PDFs as pages');
  await item.click();
  expect((await calls(page, 'setFolderDerivation')).map(c => c.args)).toEqual([['Reports/', { show: 'pdf' }]]);

  // The state now says "show": the same item reads Stop, and sets keep.
  await openMenu('Reports');
  await expect(item).toHaveText('Stop showing PDFs as pages');
  await item.click();
  expect((await calls(page, 'setFolderDerivation')).map(c => c.args).pop()).toEqual(['Reports/', 'keep']);

  // After keep it offers Show again.
  await openMenu('Reports');
  await expect(item).toHaveText('Show PDFs as pages');
  await page.keyboard.press('Escape');

  // A folder the state does not list has no item.
  await openMenu('posts/drafts');
  await expect(item).toHaveCount(0);
});

test('the menu item is absent when the folder has no files to show', async ({ page }) => {
  await mountReports(page, { count: 0 });
  await page.click(FOLDER, { button: 'right' });
  await expect(page.locator('.ctx-menu')).toHaveCount(1);
  await expect(page.locator('.ctx-menu .ctx-item', { hasText: /as pages/ })).toHaveCount(0);
});

test('Enter on a focused hint action runs that action and nothing the tree binds to Enter', async ({ page }) => {
  await mountReports(page);
  // A selected row is what the tree's own Enter would open or rename.
  await page.click(`${GROUP} .seg >> nth=0`);
  const openedCount = () => page.evaluate(() => (window as unknown as { __tree: { opened: string[] } }).__tree.opened.length);
  const before = await openedCount();
  await page.locator(HINT).getByRole('button', { name: 'Keep as files' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.locator(HINT)).toHaveCount(0);
  expect((await calls(page, 'setFolderDerivation')).map(c => c.args)).toEqual([['Reports/', 'keep']]);
  await expect(page.locator('input.moss-tree-rename-input')).toHaveCount(0);
  expect(await openedCount()).toBe(before);
});

test('Why? in a narrow panel stays inside the window', async ({ page }) => {
  // The panel IS the webview, so the window is as narrow as the tree.
  await page.setViewportSize({ width: 240, height: 600 });
  await mountReports(page, {
    decision: 'show', skipped: UNREADABLE,
    failed: [{ file: 'annual-report-with-a-long-name-2020.pdf', message: 'the file is damaged and cannot be opened at all' }],
  }, 240);
  await page.locator(HINT).getByRole('button', { name: 'Why?' }).click();
  const menu = page.locator('.ctx-menu');
  await expect(menu).toHaveCount(1);
  await page.evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))));
  const r = await menu.evaluate(el => {
    const b = el.getBoundingClientRect();
    return { left: b.left, right: b.right, top: b.top, bottom: b.bottom, w: window.innerWidth, h: window.innerHeight, sw: el.scrollWidth, cw: el.clientWidth };
  });
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/8-why-narrow.png` });
  expect(r.left).toBeGreaterThanOrEqual(0);
  expect(r.right).toBeLessThanOrEqual(r.w);
  expect(r.bottom).toBeLessThanOrEqual(r.h);
  expect(r.sw).toBeLessThanOrEqual(r.cw + 1);
});
