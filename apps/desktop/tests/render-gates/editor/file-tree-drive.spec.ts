/**
 * Engine-level drive of the file tree's everyday gestures.
 *
 * WHY
 * ───
 * The tree's handlers live across files in `editor/tree/`, and the failure that risks is not a wrong
 * value but a gesture that no longer reaches its handler: a chevron whose
 * click lands on a row that no longer owns it, a keydown the document listener
 * no longer forwards, a context menu that opens on nothing. jsdom dispatches
 * events straight at the element a test names, so it cannot see a hit box the
 * real stylesheet moved; an engine can.
 *
 * Each test is one gesture family. The mock tree, the stubs and the mount are
 * shared with file-tree-gestures.spec.ts (harness/mount-file-tree.ts).
 *
 *   npx playwright test -c playwright/file-tree-gestures.config.ts
 */
import { test, expect, type Page } from '../../support/browser-test';
import { mountFileTree, confirmTrash, TREE_ROOT, DEEP_FILE } from './harness/mount-file-tree';
import { importBundled } from '../../../scripts/node-bundle.mjs';
const { navH } = await importBundled<typeof import('@symbiosis-lab/moss-ui/ui/editor/tree/spine-projection')>(
  "export { navH } from '@symbiosis-lab/moss-ui/ui/editor/tree/spine-projection';",
);

const row = (path: string) => `.nav-body .seg[data-path="${path}"]`;
const selectedRows = (page: Page) => page.locator('.nav-body .seg[aria-selected="true"]');
const bodyPaths = (page: Page) =>
  page.locator('.nav-body .seg[data-path]').evaluateAll(els => els.map(e => (e as HTMLElement).dataset.path));

test('a chevron expands a folder and collapses it again', async ({ page }) => {
  await mountFileTree(page);
  await expect(page.locator(row('posts/drafts/draft.md'))).toHaveCount(0);

  await page.click(`${row('posts/drafts')} .chev`);
  await expect(page.locator(row('posts/drafts/draft.md'))).toHaveCount(1);
  await expect(page.locator(row('posts/drafts'))).toHaveAttribute('aria-expanded', 'true');

  await page.click(`${row('posts/drafts')} .chev`);
  await expect(page.locator(row('posts/drafts/draft.md'))).toHaveCount(0);
  await expect(page.locator(row('posts/drafts'))).toHaveAttribute('aria-expanded', 'false');
});

test('a breadcrumb chevron opens only its own folder, and closes it again', async ({ page }) => {
  // mountFileTree opens `posts` through its breadcrumb chevron.
  await mountFileTree(page);
  await expect(page.locator(row('posts/post-03.md'))).toHaveCount(1);
  await expect(page.locator(row('assets'))).toHaveCount(0);
  await expect(page.locator(row('index.md'))).toHaveCount(0);

  await page.click('.nav-bc-strip .seg.bc[data-path="posts"] .chev');
  await expect(page.locator(row('posts/post-03.md'))).toHaveCount(0);
  await expect(page.locator(row('assets'))).toHaveCount(0);
});

test('a click selects one file; shift-click extends to a range; Escape clears', async ({ page }) => {
  await mountFileTree(page);

  await page.click(row('posts/post-03.md'));
  await expect(page.locator(row('posts/post-03.md'))).toHaveAttribute('aria-selected', 'true');
  await expect(selectedRows(page)).toHaveCount(1);

  await page.click(row('posts/post-06.md'), { modifiers: ['Shift'] });
  await expect(selectedRows(page)).toHaveCount(4);
  const selected = await selectedRows(page).evaluateAll(els => els.map(e => (e as HTMLElement).dataset.path));
  expect(selected).toEqual(['posts/post-03.md', 'posts/post-04.md', 'posts/post-05.md', 'posts/post-06.md']);

  await page.keyboard.press('Escape');
  await expect(selectedRows(page)).toHaveCount(0);
});

test('arrow keys move the roving focus through the body rows', async ({ page }) => {
  await mountFileTree(page);
  await page.click(row('posts/post-02.md'));
  await expect(page.locator(row('posts/post-02.md'))).toHaveAttribute('tabindex', '0');

  await page.keyboard.press('ArrowDown');
  await expect(page.locator(row('posts/post-03.md'))).toHaveAttribute('tabindex', '0');
  await expect(page.locator(row('posts/post-02.md'))).toHaveAttribute('tabindex', '-1');

  // The active file (post-01) is the breadcrumb anchor, not a body row, so
  // ArrowUp clamps at whatever the body lists first rather than wrapping
  // (one press more than the rows above post-03).
  const paths = await bodyPaths(page);
  for (let i = paths.indexOf('posts/post-03.md') + 1; i > 0; i--) await page.keyboard.press('ArrowUp');
  const first = paths[0]!;
  await expect(page.locator(row(first))).toHaveAttribute('tabindex', '0');
});

test('F2 opens an inline rename box on the focused row and Escape leaves the name alone', async ({ page }) => {
  await mountFileTree(page);
  await page.click(row('posts/post-04.md'));

  await page.keyboard.press('F2');
  const input = page.locator('input.moss-tree-rename-input');
  await expect(input).toHaveCount(1);
  // The box holds the stem only: the extension is not the user's to retype.
  await expect(input).toHaveValue('post-04');

  await page.keyboard.press('Escape');
  await expect(input).toHaveCount(0);
  await expect(page.locator(row('posts/post-04.md'))).toHaveCount(1);
  expect(await bodyPaths(page)).toContain('posts/post-04.md');
});

test('right-click on a folder opens its context menu; Escape closes it', async ({ page }) => {
  await mountFileTree(page);

  await page.click(row('posts/drafts'), { button: 'right' });
  const menu = page.locator('.ctx-menu');
  await expect(menu).toHaveCount(1);
  expect(await menu.locator('.ctx-item').count()).toBeGreaterThan(2);

  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
});

// ── The gestures that leave the tree ───────────────────────────────────
//
// The five below cover gestures that leave the tree:
// each one ends in a call the controller makes OUT of the tree — a host
// command, the sash arithmetic, or its own mount — and those seams
// are the easiest to cut by mistake. The bindings stub records every command
// call on window.__calls, because the mock tree never changes and the DOM
// alone cannot show that a rename or a drop happened.

type Call = { name: string; args: unknown[] };
type Harness = { opened: string[]; remount(): Promise<void> };
const calls = (page: Page, name: string) =>
  page.evaluate(n => (window as unknown as { __calls: Call[] }).__calls.filter(c => c.name === n), name);
const opened = (page: Page) => page.evaluate(() => (window as unknown as { __tree: Harness }).__tree.opened);
const remount = (page: Page) => page.evaluate(() => (window as unknown as { __tree: Harness }).__tree.remount());
const surfaceHeight = (page: Page) =>
  page.locator('#nav-surface').evaluate(el => parseFloat((el as HTMLElement).style.height));

test('dragging the sash up shrinks the surface 1:1 and double-clicking parks it at the breadcrumb', async ({ page, browserName }) => {
  await mountFileTree(page);
  const before = await surfaceHeight(page);
  expect(before).toBeGreaterThan(navH(4));

  const box = (await page.locator('#divider').boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x, y - 60, { steps: 4 });
  await page.mouse.up();
  expect(await surfaceHeight(page)).toBe(before - 60);

  // Park: the rows stay open in the model (clip, not close), only the height
  // drops to the breadcrumb strip. The sash reads the second press off
  // pointerdown's `detail`, which Chromium leaves at 0 on pointer events;
  // every webview moss ships in is WebKit, where it carries the click count.
  if (browserName === 'webkit') {
    await page.locator('#divider').dblclick();
    expect(await surfaceHeight(page)).toBe(navH(0));
    await expect(page.locator(row('posts/post-03.md'))).toHaveCount(1);
  }
});

test('a real drag of a file row onto a folder asks the host to move it there', async ({ page }) => {
  await mountFileTree(page);
  await page.dragAndDrop(row('posts/post-05.md'), row('posts/drafts'));
  await expect.poll(() => calls(page, 'moveEntries')).toEqual([
    { name: 'moveEntries', args: [[`${TREE_ROOT}/posts/post-05.md`], `${TREE_ROOT}/posts/drafts`] },
  ]);
});

test('Enter in the rename box asks the host to rename the file, refs included', async ({ page }) => {
  await mountFileTree(page);
  await page.click(row('posts/post-04.md'));
  await page.keyboard.press('F2');
  const input = page.locator('input.moss-tree-rename-input');
  await expect(input).toHaveValue('post-04');
  // The stem is pre-selected, so typing replaces it the way a user would.
  await page.keyboard.type('renamed');
  await page.keyboard.press('Enter');
  await expect(input).toHaveCount(0);
  await expect.poll(() => calls(page, 'renameEntryWithRefs')).toEqual([
    { name: 'renameEntryWithRefs', args: [`${TREE_ROOT}/posts/post-04.md`, `${TREE_ROOT}/posts/renamed.md`] },
  ]);
});

test('"New Page" in a folder menu opens the name box; Enter creates the file and opens it', async ({ page }) => {
  await mountFileTree(page);
  await page.click(row('posts/drafts'), { button: 'right' });
  await page.locator('.ctx-menu .ctx-item', { hasText: 'New Page' }).click();

  const input = page.locator('input.moss-tree-rename-input');
  await expect(input).toHaveValue('untitled.md');
  // The stem is pre-selected, so typing replaces it and keeps the extension.
  await page.keyboard.type('fresh');
  await page.keyboard.press('Enter');

  await expect.poll(() => calls(page, 'createFiles')).toEqual([
    { name: 'createFiles', args: [[{ dir: `${TREE_ROOT}/posts/drafts`, name: 'fresh.md', frontmatter: {} }]] },
  ]);
  await expect.poll(() => opened(page)).toEqual(['posts/drafts/fresh.md']);
});

test('after unmount and mount the gestures fire once, not twice', async ({ page }) => {
  await mountFileTree(page);
  await remount(page);
  await page.click('.nav-bc-strip .seg.bc[data-path="posts"] .chev');

  await page.click(row('posts/post-03.md'));
  await expect(page.locator(row('posts/post-03.md'))).toHaveAttribute('aria-selected', 'true');
  expect(await opened(page)).toEqual(['posts/post-03.md']);

  await page.keyboard.press('ArrowDown');
  await expect(page.locator(row('posts/post-04.md'))).toHaveAttribute('tabindex', '0');
  await expect(page.locator(row('posts/post-03.md'))).toHaveAttribute('tabindex', '-1');
});

// ── The breadcrumb as an edit host and as a follower ───────────────────

const leafPath = (page: Page) =>
  page.locator('.nav-bc-strip .seg.bc[aria-current="page"]').getAttribute('data-path');

/** Select the breadcrumb leaf (right-click, then dismiss the menu) and press Enter to rename it. */
async function renameBreadcrumbLeafByKey(page: Page, path: string): Promise<void> {
  await page.click(`.nav-bc-strip .seg.bc[data-path="${path}"]`, { button: 'right' });
  await page.keyboard.press('Escape');
  await page.keyboard.press('Enter');
  await expect(page.locator('input.moss-tree-rename-input')).toHaveCount(1);
}

// A layout that depends on glyph widths and panel width: sweep a BAND, not
// three samples. The input's floor must not be
// `min-width: min(12rem, 100%)`: that 100% resolves against the host
// seg's own box — it never subtracts the dot or the `.md` hint — so from
// 400px down the input would run past the seg, and in WebKit past the strip.
//
// Two leaves: a shallow one, where the input keeps an editable width across
// the whole band, and a six-crumb path with a 39-character name, where the
// iconified ancestors keep 12px each and the leaf gets what is left. There
// the `.md` hint must not be the part that yields — it is `span:last-child`
// while the input is mounted, so it would inherit that rule's `min-width: 0` and
// shrink to 2px with its glyphs spilling past the strip. The hint never
// shrinks; what the leaf cannot fit comes out of the input, which is honest
// but under 40px below 320px on that path (a limitation, recorded here).
const forceAnchor = (page: Page, path: string) =>
  page.evaluate(p => (window as unknown as { __tree: { tree: { highlight(p: string, o: { forceAnchor: boolean }): void } } })
    .__tree.tree.highlight(p, { forceAnchor: true }), `${TREE_ROOT}/${path}`);

for (const [leaf, editableFrom] of [['posts/post-01.md', 240], [DEEP_FILE, 320]] as const) {
  test(`the breadcrumb rename box stays inside the strip across panel widths (${leaf.split('/').length} crumbs)`, async ({ page }) => {
    await mountFileTree(page);
    await forceAnchor(page, leaf);
    await expect.poll(() => leafPath(page)).toBe(leaf);
    for (let w = 240; w <= 520; w += 20) {
      await page.evaluate(w => { document.getElementById('moss-tree-root')!.style.width = `${w}px`; }, w);
      await page.waitForTimeout(120);
      await renameBreadcrumbLeafByKey(page, leaf);

      const g = await page.evaluate(() => {
        const strip = document.querySelector<HTMLElement>('.nav-bc-strip')!;
        const input = document.querySelector<HTMLElement>('input.moss-tree-rename-input')!;
        const seg = input.closest<HTMLElement>('.seg')!;
        const hint = seg.querySelector<HTMLElement>('.ext-hint')!;
        const s = strip.getBoundingClientRect();
        return {
          contentRight: s.right - parseFloat(getComputedStyle(strip).paddingRight),
          input: input.getBoundingClientRect().right,
          inputWidth: input.getBoundingClientRect().width,
          hint: hint.getBoundingClientRect().right,
          hintWhole: hint.scrollWidth <= hint.clientWidth + 0.5,
          seg: seg.getBoundingClientRect().right,
        };
      });
      expect(g.input, `input at ${w}px`).toBeLessThanOrEqual(g.contentRight);
      expect(g.hint, `.md hint at ${w}px`).toBeLessThanOrEqual(g.seg);
      expect(g.hintWhole, `.md hint whole at ${w}px`).toBe(true);
      expect(g.seg, `seg at ${w}px`).toBeLessThanOrEqual(g.contentRight + 0.5);
      // Still an editable box, not a sliver.
      if (w >= editableFrom) expect(g.inputWidth, `width at ${w}px`).toBeGreaterThan(40);

      await page.keyboard.press('Escape');
      await expect(page.locator('input.moss-tree-rename-input')).toHaveCount(0);
    }
  });
}

// ── The tree's right-click, as the engine dispatches it ─────────────────
// `event.defaultPrevented` after every handler has run is the one fact that
// says whether the native webview menu would have opened; a jsdom test
// asserts on the event it built. Rows, the chevron, breadcrumb crumbs, the
// strip's bare end and the body's whitespace all belong to the tree; a
// rename box keeps the native editing menu (every surface
// owns its right-click, the native menu never leaks).
test('a real right-click is claimed everywhere in the tree except inside a rename box', async ({ page }) => {
  await mountFileTree(page);
  // Room below the last row, so the body has whitespace to right-click.
  await page.evaluate(() => { document.getElementById('nav-surface')!.style.height = '500px'; });
  await page.evaluate(() => {
    const seen: string[] = [];
    (window as unknown as { __ctx: string[] }).__ctx = seen;
    document.addEventListener('contextmenu', (e) => {
      seen.push(`${(e.target as HTMLElement).tagName}:${e.defaultPrevented}`);
    });
  });
  const menu = page.locator('.ctx-menu');
  const rightClick = async (target: string | { x: number; y: number }) => {
    if (typeof target === 'string') await page.click(target, { button: 'right' });
    else await page.mouse.click(target.x, target.y, { button: 'right' });
    await expect(menu).toHaveCount(1);
    await page.keyboard.press('Escape');
    await expect(menu).toHaveCount(0);
  };
  await rightClick(row('posts/post-03.md'));
  await rightClick(`${row('posts/drafts')} .chev`);
  await rightClick('.nav-bc-strip .seg.bc[data-path="posts"]');
  await rightClick('.nav-bc-strip .seg.bc[data-path=""]');
  const body = (await page.locator('.nav-body').boundingBox())!;
  await page.mouse.click(body.x + 60, body.y + body.height - 10, { button: 'right' });
  await expect(menu).toHaveCount(1);
  // Whitespace shows no target row, so this menu carries the destination.
  expect(await menu.locator('.ctx-item .ctx-label').allTextContents()).toEqual(['New Page', 'New Folder']);
  expect(await menu.locator('.ctx-hint').textContent()).toBe('Creates in posts');
  await page.keyboard.press('Escape');
  const leaf = (await page.locator('.nav-bc-strip .seg.bc[aria-current="page"]').boundingBox())!;
  const strip = (await page.locator('.nav-bc-strip').boundingBox())!;
  await rightClick({ x: Math.min(leaf.x + leaf.width + 15, 310), y: strip.y + strip.height / 2 });

  await page.click(row('posts/post-04.md'));
  await page.keyboard.press('F2');
  await page.click('input.moss-tree-rename-input', { button: 'right' });
  await expect(menu).toHaveCount(0);

  const seen = await page.evaluate(() => (window as unknown as { __ctx: string[] }).__ctx);
  expect(seen).toHaveLength(7);
  expect(seen.slice(0, 6).every(s => s.endsWith(':true'))).toBe(true);
  expect(seen[6]).toBe('INPUT:false');
});

test('Shift+F10 opens the focused row\'s menu under the row with the first item focused', async ({ page }) => {
  await mountFileTree(page);
  await page.click(row('posts/post-03.md'));
  await page.keyboard.press('Shift+F10');
  const menu = page.locator('.ctx-menu');
  await expect(menu).toHaveCount(1);
  await expect(menu.locator('.ctx-item').first()).toBeFocused();
  const m = (await menu.boundingBox())!;
  const r = (await page.locator(row('posts/post-03.md')).boundingBox())!;
  expect(m.y).toBeGreaterThanOrEqual(r.y + r.height - 1);
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await expect(page.locator(row('posts/post-03.md'))).toBeFocused();
});

// The shared input popover (Save as Template…, Import from URL, a template
// rename) closes itself on Enter, and the key must not travel on to the
// tree's document-level handler — which reads a focus-less document as its
// own and run Enter's rename on the selected row.
test('Enter in the Save as Template… popover saves the template and opens no rename box', async ({ page }) => {
  await mountFileTree(page);
  await page.click(row('posts/post-03.md'), { button: 'right' });
  await page.locator('.ctx-menu .ctx-item', { hasText: 'Save as Template…' }).click();
  const input = page.locator('.input-popover input');
  await expect(input).toBeFocused();
  await page.keyboard.type('Essay');
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(page, 'createTemplate')).toEqual([
    // The fourth argument is the page's translations to save with it; a one-language site has none.
    { name: 'createTemplate', args: [`${TREE_ROOT}/posts/post-03.md`, 'Essay', false, null] },
  ]);
  await expect(page.locator('.input-popover')).toHaveCount(0);
  await expect(page.locator('input.moss-tree-rename-input')).toHaveCount(0);
});

// Deleting the OPEN file moves the editor to the folder's home (or the
// folder-page CTA); the breadcrumb must go with it — the home as the leaf,
// or the folder when it has none — exactly as if the home had been clicked.
// The anchor must be re-pointed before the render, or the crumb
// of the deleted file stays on screen. Every delete entry
// point (key, menu, batch, the reference modal) lands in the same
// applyDeleteLocally, which menu.test.ts drives for a row's context menu in
// both the home and the no-home folder; the engine adds the real key route
// here, and the breadcrumb's own context menu below. A delete is one batch
// `deleteEntries` call — for one path too — and it is not sent until the
// confirm modal's Move to Trash is pressed.

test('Cmd+Backspace on the open file asks first, then re-anchors the breadcrumb on the folder home', async ({ page }) => {
  await mountFileTree(page);
  await page.click(row('posts/post-02.md'));
  await expect.poll(() => opened(page)).toEqual(['posts/post-02.md']);

  await page.keyboard.press('Meta+Backspace');
  await expect(page.locator('.moss-modal--delete-confirm.visible .moss-modal-title')).toHaveText('Move "post-02.md" to Trash?');
  expect(await calls(page, 'deleteEntries')).toEqual([]);
  await confirmTrash(page);
  await expect.poll(() => calls(page, 'deleteEntries')).toEqual([
    { name: 'deleteEntries', args: [[`${TREE_ROOT}/posts/post-02.md`]] },
  ]);
  await expect.poll(() => leafPath(page)).toBe('posts/index.md');
  expect(await opened(page)).toEqual(['posts/post-02.md', 'posts/index.md']);
  await expect(page.locator(row('posts/post-02.md'))).toHaveCount(0);
});

// Where the breadcrumb lands when the deleted thing is not a plain sibling:
// a folder holding the open file (its parent's home), the folder's own home
// (the folder — nothing is left to elect), and a root-level file (the root).
for (const [name, open, target, leaf] of [
  ['a folder that contains the open file', 'posts/drafts/draft.md', 'posts/drafts', 'posts/index.md'],
  ['the home file itself', 'posts/index.md', 'posts/index.md', 'posts'],
  ['the open file at the project root', 'index.md', 'index.md', ''],
] as const) {
  test(`deleting ${name} re-anchors the breadcrumb on ${leaf === '' ? 'the root' : leaf}`, async ({ page }) => {
    await mountFileTree(page);
    await forceAnchor(page, open);
    await expect.poll(() => leafPath(page)).toBe(open);
    await page.click(`.nav-bc-strip .seg.bc[data-path="${target}"]`, { button: 'right' });
    await page.locator('.ctx-menu .ctx-item', { hasText: 'Delete' }).click();
    await confirmTrash(page);
    await expect.poll(() => calls(page, 'deleteEntries')).toEqual([{ name: 'deleteEntries', args: [[`${TREE_ROOT}/${target}`]] }]);
    await expect.poll(() => leafPath(page)).toBe(leaf);
    await expect(page.locator(`.nav-bc-strip .seg.bc[data-path="${target}"]`)).toHaveCount(0);
  });
}

test('an expanded empty folder keeps its own row without an Empty folder child', async ({ page }) => {
  await mountFileTree(page);
  await page.click('.nav-body .seg[data-path="posts/archive"]');
  await expect(page.getByText('Empty folder', { exact: true })).toHaveCount(0);
  await expect(page.locator('.seg[data-path="posts/archive"]')).toHaveCount(1);
});

// The Mac menu's ⌘A and ⌘C never reach the tree's keydown: the web view gets the
// system's own `selectAll:` and `copy:`, which `execCommand` is the same action as.
const PAGE = 'Page text behind the file list';
const addPage = (page: Page) => page.evaluate((text) => {
  document.body.insertAdjacentHTML('beforeend', `<div id="page-text" contenteditable="true">${text}</div>`);
}, PAGE);
const selectedText = (page: Page) => page.evaluate(() => window.getSelection()!.toString());
const native = (page: Page, command: 'selectAll' | 'copy') => page.evaluate((c) => { document.execCommand(c); }, command);
/** What the system would copy: the selection left once the copy has run. */
const copied = (page: Page) => page.evaluate(() => {
  document.execCommand('copy');
  return window.getSelection()!.toString();
});

test("with a file row focused, the system's Select All takes no page text and a copy holds none", async ({ page }) => {
  await mountFileTree(page);
  await addPage(page);
  // The caret stays in the page when a row takes the focus, and Select All takes its editable.
  await page.click('#page-text');
  await page.click(row('posts/post-03.md'));
  await native(page, 'selectAll');
  expect(await selectedText(page)).toBe('');
  expect(await copied(page)).toBe('');
});

test('page text left selected is not what a copy takes once a row is focused', async ({ page }) => {
  await mountFileTree(page);
  await addPage(page);
  await page.click(row('posts/post-03.md'));
  await page.evaluate(() => window.getSelection()!.selectAllChildren(document.getElementById('page-text')!));
  await page.locator(row('posts/post-03.md')).evaluate((el: HTMLElement) => el.focus());
  expect(await copied(page)).toBe('');
});

test("the page's text and the rename field keep their own Select All", async ({ page }) => {
  await mountFileTree(page);
  await addPage(page);
  await page.click(row('posts/post-03.md'));
  await page.click('#page-text');
  await native(page, 'selectAll');
  expect(await selectedText(page)).toBe(PAGE);
  expect(await copied(page)).toBe(PAGE);

  await page.click(row('posts/post-04.md'));
  await page.keyboard.press('F2');
  const input = page.locator('#moss-tree-root input');
  await expect(input).toBeFocused();
  await input.evaluate((el: HTMLInputElement) => el.setSelectionRange(0, 0));
  await native(page, 'selectAll');
  expect(await input.evaluate((el: HTMLInputElement) => el.selectionEnd! - el.selectionStart!)).toBe((await input.inputValue()).length);
});

test("the menu's Select All selects every row shown, and Delete then asks", async ({ page }) => {
  await mountFileTree(page);
  await page.click(row('posts/post-03.md'));
  const shown = await bodyPaths(page);
  await page.evaluate(() => (window as unknown as { __tree: { tree: { selectAllRows(): boolean } } }).__tree.tree.selectAllRows());
  await expect(selectedRows(page)).toHaveCount(shown.length);
  await page.keyboard.press('Delete');
  await expect(page.getByText(`${shown.length} items`, { exact: false })).toBeVisible();
});
