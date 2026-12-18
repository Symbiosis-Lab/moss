/**
 * Real-engine gate for the file tree's gesture model.
 *
 * WHY AN ENGINE
 * ─────────────
 * Two questions jsdom cannot answer.
 *
 * The first is whether the engine's own click pairing still holds now that
 * rows carry no listeners of their own. A browser raises a click's `detail`
 * to 2 only when both presses land on the SAME element, and the tree relies
 * on that to tell the second click of a double-click apart: inert on a
 * folder, the inline rename on a file. jsdom sees only the events a test
 * synthesises — a hand-set `detail: 2` proves the policy, not the pairing
 * that feeds it — so a broken delegation or a destroyed row would look
 * identical there.
 *
 * The second is whether a row really survives the render its own click
 * triggers. EntryId-keyed reconciliation is what keeps it, so no
 * single-click defer is needed. A DOM object's identity is visible
 * in jsdom too — and is asserted there — but not against real CSS hit boxes
 * and a real pointer.
 *
 * Scroll survival is NOT gated here. The tree body's height is set by the
 * editor chrome that hosts it, not by the tree, so a harness that constrained
 * it would be asserting against its own stylesheet.
 *
 * Self-contained: no dev server, no moss binary, nothing left on a port for another
 * checkout to collide with.
 *
 *   npx playwright test -c playwright/file-tree-gestures.config.ts
 */
import { test, expect, type Page } from '../../support/browser-test';
import { mountFileTree } from './harness/mount-file-tree';

// A FOLDER row for the reconciliation question, deliberately: a plain click
// on a file no longer re-renders the tree, while expanding a folder still does — so the folder is where a
// destroyed row would swallow the second click of a double-click.
const FOLDER = '.nav-body .seg[data-path="posts/drafts"]';
const FOLDER_CHILDREN = '.nav-body .seg[data-path^="posts/drafts/"]';
const RENAME_INPUT = 'input.moss-tree-rename-input';

/**
 * Two real presses with a human gap, NOT page.dblclick(): the expand or the
 * open the first click triggers is asynchronous, so a pair with no gap lands
 * before the render and never exercises the interesting case. clickCount 2
 * is what a real second press carries, and the engine raises `detail` to 2
 * only because the row survived the render the first press triggered. If it
 * had not, the second arrives as a fresh detail-1 click.
 */
async function doubleClickWithGap(page: Page, selector: string, modifiers: string[] = []): Promise<void> {
  const box = (await page.locator(selector).boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  for (const m of modifiers) await page.keyboard.down(m);
  await page.mouse.down();
  await page.mouse.up();
  await page.waitForTimeout(150);
  await page.mouse.down({ clickCount: 2 });
  await page.mouse.up({ clickCount: 2 });
  for (const m of modifiers) await page.keyboard.up(m);
  await page.waitForTimeout(150);
}

const opened = (page: Page) =>
  page.evaluate(() => (window as unknown as { __tree: { opened: string[] } }).__tree.opened);

test('a real double-click on a folder opens it and leaves it open', async ({ page }) => {
  await mountFileTree(page);

  // On a folder the second press is inert: the click TOGGLES, so acting on
  // both presses would collapse what the first opened. (A file's second press is a rename instead.)
  await doubleClickWithGap(page, FOLDER);

  await expect(page.locator(`${FOLDER_CHILDREN}`)).not.toHaveCount(0);
  await expect(page.locator(RENAME_INPUT)).toHaveCount(0);
});

// A file's second press starts the inline rename — the same edit Enter, F2
// and the context menu open — and does NOT open the file a second time. The stem is pre-selected so typing replaces it.
test('a real double-click on a file row opens it once and starts the rename', async ({ page }) => {
  await mountFileTree(page);
  await doubleClickWithGap(page, '.nav-body .seg[data-path="posts/post-04.md"]');

  const input = page.locator(RENAME_INPUT);
  await expect(input).toHaveValue('post-04');
  expect(await input.evaluate(el => {
    const i = el as HTMLInputElement;
    return [i.selectionStart, i.selectionEnd];
  })).toEqual([0, 'post-04'.length]);
  expect(await opened(page)).toEqual(['posts/post-04.md']);
});

test('a real double-click on the breadcrumb file leaf starts the rename without re-opening it', async ({ page }) => {
  await mountFileTree(page);
  // The leaf IS the open file, so its first press is a no-op by design; the
  // second must still pair with it and rename.
  await doubleClickWithGap(page, '.nav-bc-strip .seg.bc[data-path="posts/post-01.md"]');

  await expect(page.locator(RENAME_INPUT)).toHaveValue('post-01');
  expect(await opened(page)).toEqual([]);
});

test('a row keeps its identity across the render its own click triggers', async ({ page }) => {
  await mountFileTree(page);

  const survived = await page.evaluate(async (sel) => {
    const before = document.querySelector<HTMLElement>(sel)!;
    // A marker the DOM carries but no attribute reset can restore: it exists
    // afterwards only if this exact object is still the row.
    (before as unknown as { __mark?: number }).__mark = 1;
    before.click();
    await new Promise(r => setTimeout(r, 150));
    const after = document.querySelector<HTMLElement>(`.seg[data-entry-id="${before.dataset.entryId}"]`);
    return { same: after === before, marked: (after as unknown as { __mark?: number })?.__mark === 1 };
  }, FOLDER);

  expect(survived).toEqual({ same: true, marked: true });
});

// A modified double-click is two selection gestures, never a rename: the
// engine still pairs the presses (detail 2), and the modifier is what the
// second press must be read against. Shift extends from the open file,
// Meta toggles the row in — both leave more than one row selected.
for (const mod of ['Shift', 'Meta']) {
  test(`a real ${mod}+double-click on a file row selects and never renames`, async ({ page }) => {
    await mountFileTree(page);
    await page.click('.nav-body .seg[data-path="posts/post-02.md"]');
    await doubleClickWithGap(page, '.nav-body .seg[data-path="posts/post-05.md"]', [mod]);
    await expect(page.locator(RENAME_INPUT)).toHaveCount(0);
    expect(await page.locator('.nav-body .seg[aria-selected="true"]').count()).toBeGreaterThan(1);
    expect(await opened(page)).toEqual(['posts/post-02.md']);
  });
}

// The first press of a pair on another row cancels the open rename (blur)
// and re-renders; the second must still pair on the surviving row and open
// the rename THERE, with nothing committed for the abandoned one.
test('a real double-click on another file row moves an open rename to it', async ({ page }) => {
  await mountFileTree(page);
  await page.click('.nav-body .seg[data-path="posts/post-04.md"]');
  await page.keyboard.press('F2');
  await expect(page.locator(RENAME_INPUT)).toHaveValue('post-04');
  await doubleClickWithGap(page, '.nav-body .seg[data-path="posts/post-06.md"]');
  await expect(page.locator(RENAME_INPUT)).toHaveValue('post-06');
  expect(await page.evaluate(() =>
    (window as unknown as { __calls: Array<{ name: string }> }).__calls.filter(c => c.name === 'renameEntryWithRefs'))).toEqual([]);
});

/** The name the strip shows for the page: its last crumb. */
const stripPage = (page: Page) => page.locator('.nav-bc-strip .seg.bc').last();

test('closing the tree by its chevron puts the open page in the strip, for the name, rename and delete', async ({ page }) => {
  await mountFileTree(page);
  await page.click('.nav-body .seg[data-path="posts/post-02.md"]');
  // While the tree is open the strip stays where it was.
  await expect(stripPage(page)).toHaveAttribute('data-path', 'posts/post-01.md');

  await page.click('.nav-bc-strip .seg.bc[data-path="posts"] .chev');
  await expect(page.locator('.nav-body .seg.leaf')).toHaveCount(0);
  await expect(stripPage(page)).toHaveAttribute('data-path', 'posts/post-02.md');

  await stripPage(page).click({ button: 'right' });
  await page.locator('[role="menuitem"]', { hasText: /^Delete/ }).click();
  await expect(page.locator('.moss-modal--delete-confirm .moss-modal-title')).toContainText('post-02.md');
  await page.click('.moss-modal--delete-confirm button[data-action="cancel"]');

  await page.locator('.nav-bc-strip .seg.bc[data-path="posts/post-02.md"]').dblclick();
  await expect(page.locator(RENAME_INPUT)).toHaveValue(/^post-02/);
});

test('dragging the tree shut puts the open page in the strip', async ({ page }) => {
  await mountFileTree(page);
  await page.click('.nav-body .seg[data-path="posts/post-02.md"]');
  await dragShut(page);
  await expect(stripPage(page)).toHaveAttribute('data-path', 'posts/post-02.md');
});

async function dragShut(page: Page) {
  const sash = (await page.locator('#divider').boundingBox())!;
  const x = sash.x + sash.width / 2;
  await page.mouse.move(x, sash.y + sash.height / 2);
  await page.mouse.down();
  await page.mouse.move(x, 1, { steps: 5 });
  await page.mouse.up();
}

const folder = 'posts/測試';
const toggle = `.nav-body .seg[data-path="${folder}"] .chev`;
const home = `.nav-body .home-inline[data-path="${folder}/測試.md"]`;

async function openPair(page: Page, others: string[]) {
  await mountFileTree(page, { width: 480, postFolder: { name: '測試', others } });
  await page.click(toggle);
  await expect(page.locator(home)).toBeVisible();
}

async function resizeTree(page: Page, width: number) {
  await page.locator('#moss-tree-root').evaluate((el, w) => { el.style.width = w + 'px'; }, width);
}

test('inline home alone has no child rail, while the sibling rail survives', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 360 });
  await openPair(page, []);
  const rails = () => page.locator('.nav-body [role="group"]').evaluateAll(groups =>
    groups.filter(el => {
      const css = getComputedStyle(el, '::before');
      return css.content !== 'none' && parseFloat(css.height) > 0;
    }).map(el => el.parentElement!.matches('.nav-body')));
  const body = page.locator('.nav-body');
  expect(await rails()).toEqual([true]);
  await body.evaluate(el => { el.scrollTop = 50; });
  expect(await body.evaluate(el => el.scrollTop)).toBeGreaterThan(0);
  await resizeTree(page, 320);
  expect(await rails()).toEqual([true]);
  await page.click(toggle);
  await expect(page.locator(home)).toHaveCount(0);
  await page.click(toggle);
  await expect(page.locator(home)).toBeVisible();
  expect(await rails()).toEqual([true]);
});

test('inline home dot, child rail and child markers share a column after resize', async ({ page }) => {
  await openPair(page, ['甲.md', '乙.md']);
  for (const width of [480, 320, 265, 250, 480]) {
    await resizeTree(page, width);
    const geometry = () => page.locator(home).evaluate(el => {
      const center = (icon: Element) => {
        const box = icon.getBoundingClientRect();
        return box.left + box.width / 2;
      };
      const group = el.parentElement!.nextElementSibling!;
      const rail = getComputedStyle(group, '::before');
      return {
        dot: center(el.querySelector('.dot')!),
        label: el.querySelector('.seg-name')!.getBoundingClientRect().left,
        children: [...group.querySelectorAll('.dot')].map(center),
        x: group.getBoundingClientRect().left + parseFloat(rail.left),
        height: parseFloat(rail.height),
      };
    });
    // ResizeObserver schedules the alignment after the flex layout pass.
    await expect.poll(async () => {
      const { dot, children, x } = await geometry();
      return Math.max(...[dot, ...children].map(marker => Math.abs(marker - x)));
    }, { message: `marker alignment at ${width}px` }).toBeLessThan(1);
    const { height, children, x, label } = await geometry();
    expect(height).toBeGreaterThan(0);
    expect(children).toHaveLength(2);
    expect(x).toBeLessThan(label);
  }
});

for (const target of ['.seg-name', '.chev']) {
  for (const children of [[], ['甲.md', '乙.md']]) {
    test(`parked child breadcrumb ${target} shows only its ${children.length} remaining rows`, async ({ page }) => {
      await openPair(page, children);
      await page.click(home);
      await dragShut(page);
      const surface = page.locator('#nav-surface');
      const height = () => surface.evaluate(async el => {
        // Releasing the divider restores the panel's height transition.
        await Promise.all(el.getAnimations().map(animation => animation.finished));
        return el.getBoundingClientRect().height;
      });
      const parked = await height();
      await page.click(`.nav-bc-strip .seg.bc[data-path="${folder}"] ${target}`);
      expect(await page.locator('.nav-body .seg').evaluateAll(rows => rows.map(el => el.getAttribute('data-path'))))
        .toEqual(children.map(name => `${folder}/${name}`));
      if (children.length) expect(await height()).toBeGreaterThan(parked);
      else expect(await height()).toBe(parked);
    });
  }
}

test('a parked child breadcrumb preserves expansion inside a sibling branch', async ({ page }) => {
  await openPair(page, []);
  await page.click(`${FOLDER} .chev`);
  await expect(page.locator(FOLDER_CHILDREN)).not.toHaveCount(0);
  await page.click(home);
  await dragShut(page);
  await page.click(`.nav-bc-strip .seg.bc[data-path="${folder}"] .chev`);
  await expect(page.locator(FOLDER)).toHaveCount(0);
  await page.click('.nav-bc-strip .seg.bc[data-path="posts"] .chev');
  await expect(page.locator(FOLDER)).toBeVisible();
  await expect(page.locator(FOLDER_CHILDREN)).not.toHaveCount(0);
});
