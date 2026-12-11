/**
 * Real-engine gate for the titlebar's ＋▾ create menu.
 *
 * WHY AN ENGINE
 * ─────────────
 * The menu's whole contract is where it lands: under the caret, its right
 * edge on the caret's, inside the panel at every width the panel can have.
 * The primitive positions it with `right: innerWidth - anchor.right` and then
 * clamps against a real layout — every one of those numbers is 0 in jsdom, so
 * a menu pinned to the wrong edge, or hanging past a narrow panel, is green
 * there. The dismissal paths are engine questions too: the caret's own click
 * must reach its toggle before the document-level outside-click dismisser
 * sees the same press, and a broken ordering shows as a close-then-reopen
 * that only a real event sequence exposes.
 *
 * Mounts the SHIPPED FileTree + CreateFlow in the real `.nav-right` chrome
 * over a stubbed Tauri boundary (harness/mount-create-menu.ts). Self-
 * contained: no dev server, no moss binary.
 *
 *   npx playwright test -c playwright/create-menu.config.ts
 */
import { test, expect, type Page } from '../../support/browser-test';
import { mountCreateMenu } from './harness/mount-create-menu';
import { confirmTrash } from './harness/mount-file-tree';

const CARET = '#editor-create-caret';
const MENU = '.ctx-menu';

const rect = (page: Page, sel: string) =>
  page.locator(sel).evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom };
  });

const calls = (page: Page, name: string) =>
  page.evaluate(
    (n) => (window as unknown as { __calls: Array<{ name: string }> }).__calls.filter((c) => c.name === n),
    name,
  );

const labels = (page: Page) =>
  page.locator(`${MENU} .ctx-item .ctx-label`).evaluateAll((els) => els.map((e) => e.textContent));

/**
 * Click the caret and wait for the menu to be fully armed. The primitive
 * defers its outside-click listener and its viewport clamp by one tick (so
 * the opening press cannot dismiss what it opened), and an engine can run the
 * next test step inside that tick — no pointer ever does.
 */
async function openMenu(page: Page): Promise<void> {
  await page.click(CARET);
  await expect(page.locator(MENU)).toHaveCount(1);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => setTimeout(r, 0))));
}

// The action panel's working range: its minimum, the default, and wide.
for (const width of [240, 280, 320, 400, 520]) {
  test(`at ${width}px the menu hangs under the caret, right-aligned, inside the panel`, async ({ page }) => {
    await mountCreateMenu(page, { width });
    await openMenu(page);

    const caret = await rect(page, CARET);
    const menu = await rect(page, MENU);
    expect(Math.abs(menu.right - caret.right)).toBeLessThanOrEqual(1);
    expect(menu.top).toBeGreaterThanOrEqual(caret.bottom);
    expect(menu.left).toBeGreaterThanOrEqual(0);
    expect(menu.right).toBeLessThanOrEqual(width);
    expect(menu.bottom).toBeLessThanOrEqual(600);
  });
}

test('the menu lists New Page and New Folder, and no Import from URL', async ({ page }) => {
  await mountCreateMenu(page);
  await openMenu(page);
  const items = await labels(page);
  expect(items).toContain('New Page');
  expect(items).toContain('New Folder');
  expect(items).not.toContain('Import from URL');
});

test('Escape closes it', async ({ page }) => {
  await mountCreateMenu(page);
  await openMenu(page);
  await page.keyboard.press('Escape');
  await expect(page.locator(MENU)).toHaveCount(0);
});

test('ArrowDown then Enter on the first item creates a page', async ({ page }) => {
  await mountCreateMenu(page);
  await openMenu(page);
  // A mouse-opened menu takes no focus; the first ArrowDown moves the roving
  // focus onto the first item, and Enter activates it.
  await page.keyboard.press('ArrowDown');
  await expect(page.locator(`${MENU} .ctx-item`).first()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator(MENU)).toHaveCount(0);
  await expect.poll(() => calls(page, 'createFiles')).toHaveLength(1);
});

test('a click outside closes it', async ({ page }) => {
  await mountCreateMenu(page);
  await openMenu(page);
  // Bottom-left of the panel: the menu is pinned top-right, so a press here
  // is outside it and its anchor, and lands on nothing that handles it.
  await page.mouse.click(10, 560);
  await expect(page.locator(MENU)).toHaveCount(0);
});

test('clicking the caret while open closes it, without reopening', async ({ page }) => {
  await mountCreateMenu(page);
  // Count every menu the document ever gains: a close-then-reopen would show
  // as a second mount even if the final count were 0.
  await page.evaluate(() => {
    const w = window as unknown as { __opens: number };
    w.__opens = 0;
    new MutationObserver((muts) => {
      for (const m of muts) for (const n of m.addedNodes) {
        if (n instanceof HTMLElement && n.classList.contains('ctx-menu')) w.__opens++;
      }
    }).observe(document.body, { childList: true });
  });
  await openMenu(page);
  await page.click(CARET);
  await expect(page.locator(MENU)).toHaveCount(0);
  await page.waitForTimeout(100);
  await expect(page.locator(MENU)).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { __opens: number }).__opens)).toBe(1);
});

// ── Drill-in levels ──
// What only an engine sees: the menu's rect across a level swap (the level
// is re-rendered in place, then re-positioned and re-clamped in a rAF), the
// CSS chevrons, real key events driving push/pop, and dismissal at depth.
// Which rows exist and what they dispatch is create-flow.test.ts's (jsdom).

const TEMPLATES = [
  { id: 'tpl-essay', name: 'Essay', kind: 'page' as const, created_at: '2026-09-05', folder: null, langs: [] },
  { id: 'tpl-long', name: 'A rather long section template name', kind: 'folder' as const, created_at: '2026-09-05', folder: null, langs: [] },
];
const LONG_LABEL = 'A rather long section template name (folder)';
const MANAGE = `${MENU} .ctx-item[aria-haspopup]`;
const BACK = `${MENU} .ctx-back`;

/** A level swap re-positions in the next frame; wait it out. */
const settle = (page: Page) =>
  page.evaluate(() => new Promise((r) => requestAnimationFrame(() => setTimeout(r, 0))));

test('with templates at 280px the root menu stays pinned to the caret and clear of the left edge', async ({ page }) => {
  await mountCreateMenu(page, { width: 280, templates: TEMPLATES });
  await openMenu(page);
  const caret = await rect(page, CARET);
  const menu = await rect(page, MENU);
  expect(Math.abs(menu.right - caret.right)).toBeLessThanOrEqual(1);
  expect(menu.left).toBeGreaterThanOrEqual(8);
  expect(await labels(page)).toContain(LONG_LABEL);
});

test('Manage Templates… swaps the rows in place under a back row and keeps both edges', async ({ page }) => {
  await mountCreateMenu(page, { width: 280, templates: TEMPLATES });
  await openMenu(page);
  const before = await rect(page, MENU);
  await page.click(MANAGE);
  await settle(page);
  await expect(page.locator(MENU)).toHaveCount(1);
  expect(await labels(page)).toEqual(['Manage Templates…', 'Essay', LONG_LABEL]);
  await expect(page.locator(BACK)).toHaveCount(1);
  const after = await rect(page, MENU);
  expect(Math.abs(after.right - before.right)).toBeLessThanOrEqual(1);
  expect(Math.abs(after.top - before.top)).toBeLessThanOrEqual(1);
  expect(after.left).toBeGreaterThanOrEqual(8);
});

test('the chevrons are real pseudo-elements, not nodes', async ({ page }) => {
  await mountCreateMenu(page, { width: 280, templates: TEMPLATES });
  await openMenu(page);
  const after = await page.locator(MANAGE).evaluate((el) => getComputedStyle(el, '::after').content);
  expect(after).toContain('›');
  expect(await page.locator(`${MANAGE} > *`).count()).toBe(1); // the label only
  await page.click(MANAGE);
  const before = await page.locator(BACK).evaluate((el) => getComputedStyle(el, '::before').content);
  expect(before).toContain('‹');
});

test('keyboard: ArrowRight drills, ArrowLeft returns focus to the parent row, Escape pops then closes', async ({ page }) => {
  await mountCreateMenu(page, { width: 280, templates: TEMPLATES });
  await openMenu(page);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('End');
  await expect(page.locator(MANAGE)).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await settle(page);
  expect(await labels(page)).toEqual(['Manage Templates…', 'Essay', LONG_LABEL]);
  await expect(page.locator(`${MENU} .ctx-item`).nth(1)).toBeFocused(); // Essay, past the back row
  await page.keyboard.press('ArrowLeft');
  await settle(page);
  await expect(page.locator(MANAGE)).toBeFocused();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter'); // Essay → its Rename / Folder… / Delete level
  expect(await labels(page)).toEqual(['Essay', 'Rename', 'Folder…', 'Delete']);
  await page.keyboard.press('Escape');
  expect(await labels(page)).toEqual(['Manage Templates…', 'Essay', LONG_LABEL]);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(page.locator(MENU)).toHaveCount(0);
  await expect(page.locator(CARET)).toBeFocused();
});

test('drilling to a template and back twice returns the same rows and rect', async ({ page }) => {
  await mountCreateMenu(page, { width: 280, templates: TEMPLATES });
  await openMenu(page);
  const rootLabels = await labels(page);
  const rootRect = await rect(page, MENU);
  for (let i = 0; i < 2; i++) {
    await page.click(MANAGE);
    await page.click(`${MENU} .ctx-item[aria-haspopup]:not(.ctx-back)`); // first template
    await settle(page);
    expect(await labels(page)).toEqual(['Essay', 'Rename', 'Folder…', 'Delete']);
    await page.click(BACK);
    await page.click(BACK);
    await settle(page);
    expect(await labels(page)).toEqual(rootLabels);
    expect(await rect(page, MENU)).toEqual(rootRect);
  }
});

// A level taller than the panel: twelve templates in a 300px-tall panel is
// 500px of rows. The vertical clamp keeps the BOTTOM inside the reserve, so
// without a height cap the top goes to -208px and the first rows are unreachable
// — the box has to cap its height and scroll for the clamp to mean anything.
// Mounted at that height rather than resized into it: a resize after the
// mount drops the page's focus in Chromium and every focus read goes inactive.
test('a level taller than the panel scrolls inside the 8px reserve, at every depth', async ({ page }) => {
  const twelve = Array.from({ length: 12 }, (_, i) =>
    ({ id: `tpl-${i}`, name: `Template ${i}`, kind: 'page' as const, created_at: '2026-09-05', folder: null, langs: [] }));
  await mountCreateMenu(page, { width: 280, height: 300, templates: twelve });
  await openMenu(page);
  const H = 300;
  const box = () => page.locator(MENU).evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, scrolls: el.scrollHeight > el.clientHeight };
  });
  const root = await box();
  expect(root.top).toBeGreaterThanOrEqual(8);
  expect(root.bottom).toBeLessThanOrEqual(H - 8);
  expect(root.scrolls).toBe(true);
  // The last row is reachable: ArrowUp wraps to it and the scroll follows.
  await page.keyboard.press('ArrowUp');
  await expect(page.locator(MANAGE)).toBeFocused();
  expect(await page.locator(MANAGE).evaluate((el) => {
    const r = el.getBoundingClientRect();
    const m = el.parentElement!.getBoundingClientRect();
    return r.top >= m.top - 0.5 && r.bottom <= m.bottom + 0.5;
  })).toBe(true);
  await page.keyboard.press('Enter');
  await settle(page);
  const level1 = await box();
  expect(level1.top).toBeGreaterThanOrEqual(8);
  expect(level1.bottom).toBeLessThanOrEqual(H - 8);
  await page.click(BACK);
  await settle(page);
  expect(await box()).toEqual(root);
});

test('a click outside closes it at depth two', async ({ page }) => {
  await mountCreateMenu(page, { width: 280, templates: TEMPLATES });
  await openMenu(page);
  await page.click(MANAGE);
  await page.click(`${MENU} .ctx-item[aria-haspopup]:not(.ctx-back)`);
  await settle(page);
  expect(await labels(page)).toEqual(['Essay', 'Rename', 'Folder…', 'Delete']);
  await page.mouse.click(10, 560);
  await expect(page.locator(MENU)).toHaveCount(0);
});

// ── The caret as a keyboard button, and focus across mouse use ──────────
// Enter or Space on the focused caret is a click the engine synthesizes with
// `detail === 0`, which is the one signal create-flow reads to open with
// roving focus on the first item; jsdom dispatches whatever detail a test
// writes. The mouse side is the primitive's mousedown default action, which
// no jsdom test can observe either.

for (const key of ['Enter', 'Space']) {
  test(`${key} on the focused caret opens with the first item focused; Escape returns focus to the caret`, async ({ page }) => {
    await mountCreateMenu(page, { templates: TEMPLATES });
    await page.focus(CARET);
    await page.keyboard.press(key);
    await expect(page.locator(MENU)).toHaveCount(1);
    await expect(page.locator(`${MENU} .ctx-item`).first()).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(page.locator(MENU)).toHaveCount(0);
    await expect(page.locator(CARET)).toBeFocused();
  });
}

test('mouse use never moves focus: drill, pop and hover leave it where the caret click put it', async ({ page }) => {
  await mountCreateMenu(page, { templates: TEMPLATES });
  await openMenu(page);
  const focusedTag = () => page.evaluate(() => document.activeElement?.id ?? document.activeElement?.tagName);
  const after = await focusedTag();
  await page.click(MANAGE);
  await page.click(`${MENU} .ctx-item[aria-haspopup]:not(.ctx-back)`);
  await page.click(BACK);
  await page.hover(`${MENU} .ctx-item >> nth=1`);
  expect(await focusedTag()).toBe(after);
  expect(await page.locator(`${MENU} .ctx-item:focus`).count()).toBe(0);
});

test('a tree right-click closes the ＋▾ menu, and the caret opens again afterwards', async ({ page }) => {
  await mountCreateMenu(page, { templates: TEMPLATES });
  await openMenu(page);
  await page.click(MANAGE);
  await page.click('.nav-bc-strip .seg.bc[data-path="posts"]', { button: 'right' });
  await expect(page.locator(MENU)).toHaveCount(1);
  expect(await labels(page)).toContain('Import from URL');
  await page.keyboard.press('Escape');
  await expect(page.locator(MENU)).toHaveCount(0);
  // The flow's own handle was released by the close, so this press opens
  // rather than "toggling shut" a menu that is already gone.
  await openMenu(page);
  expect(await labels(page)).toContain('Manage Templates…');
});

// The line a person reads when an import ends is the tree's toast, worded
// from the two counts the command returns. Importing a site again writes
// few pages or none, and a handler that read the written count alone said
// nothing at all for a folder that already had every page.
for (const { name, imported, line } of [
  { name: 'all-kept', imported: { total_pages: 0, kept_pages: 47 }, line: 'The folder already has all 47 pages' },
  { name: 'imported-and-kept', imported: { total_pages: 3, kept_pages: 44 }, line: 'Imported 3 pages · 44 already in the folder' },
]) {
  test(`a repeated Import from URL says "${line}"`, async ({ page }, testInfo) => {
    await mountCreateMenu(page, { imported });
    await page.click('.nav-bc-strip .seg.bc[data-path="posts"]', { button: 'right' });
    await page.locator(`${MENU} .ctx-item`, { hasText: 'Import from URL' }).click();
    await page.locator('.input-popover input').fill('https://writer.example/');
    await page.keyboard.press('Enter');
    const toast = page.locator('#moss-toast-container .moss-toast');
    await expect(toast).toBeVisible();
    await expect(toast).toContainText(line);
    await expect(toast).toHaveCSS('opacity', '1'); // slid in: the screenshot shows the line
    await page.screenshot({ path: testInfo.outputPath(`repeated-import-${name}.png`) });
    expect(await calls(page, 'startNativeImportTask')).toHaveLength(1);
  });
}

// The destination note reads the breadcrumb leaf, which a delete re-anchors
// (file-tree-drive.spec.ts); the note has to say so the next time the menu
// opens. `posts` has a home, `posts/drafts` has none.
test('after the open file is deleted the "Creates in" note names the new leaf', async ({ page }) => {
  await mountCreateMenu(page, { templates: TEMPLATES });
  const note = () => page.locator(`${MENU} .ctx-hint`).last().textContent();
  const deleteCount = () => calls(page, 'deleteEntries').then((c) => c.length);
  await page.click('.nav-bc-strip .seg.bc[data-path="posts"] .chev');
  await page.click('.nav-body .seg[data-path="posts/post-02.md"]');
  await page.keyboard.press('Meta+Backspace');
  await confirmTrash(page);
  await expect.poll(deleteCount).toBe(1);
  await openMenu(page);
  expect(await note()).toBe('Creates in posts');
  await page.keyboard.press('Escape');

  await page.click('.nav-body .seg[data-path="posts/drafts"] .chev');
  await page.click('.nav-body .seg[data-path="posts/drafts/draft.md"]');
  await page.keyboard.press('Meta+Backspace');
  await confirmTrash(page);
  await expect.poll(deleteCount).toBe(2);
  await openMenu(page);
  expect(await note()).toBe('Creates in drafts');
});
