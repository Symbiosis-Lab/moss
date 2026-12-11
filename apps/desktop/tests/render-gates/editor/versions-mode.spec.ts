/**
 * RENDER GATE for Versions mode's title bar
 * (the title bar is a
 * navigation stack, not a relabeled breadcrumb). Every claim here is painted
 * state jsdom cannot see: computed opacity, computed `visibility`, and real
 * CSS-transition timing (the crumb fade + mode-layer fade settle
 * asynchronously, off any promise the test can await directly). A bounding rect proves
 * presence, not visibility, so this gate asserts computed style, never rects
 * alone, for anything the CSS cascade — not JS — is responsible for painting.
 *
 * The title bar replaces the breadcrumb wholesale rather than relabeling its root
 * crumb:
 *
 *   1. Entering Versions mode: the strip's own rect doesn't move; the title
 *      bar's back crumb (`mkBackCrumb`) lands pixel-for-pixel where the real
 *      root crumb's chevron and label sit; every original crumb is
 *      `visibility: hidden`; the mode layer is `opacity: 1`; the subject's
 *      bold last segment is the file's basename (no extension) at
 *      `font-weight >= 600`; the right-side chrome (`#nav-right`) is
 *      `opacity: 0`.
 *   2. A middle breadcrumb segment is inert by CSS, not a JS swallow branch.
 *   3. Opening a version: the back label reads "Versions", the subject is
 *      that row's own moment/label, Restore sits inside the strip's own
 *      box centred on it, and the surface has no header row of its own
 *      (no `.moss-versions__title-row`).
 *   4. Going back walks the stack the other way: "‹ Versions" returns to the
 *      list's own title bar; "‹ Editor" restores every crumb to
 *      `visibility: visible`/`opacity: 1` and removes the mode layer.
 *
 * The list screen's own caption row + "+" control keep their own gate: opening the field changes
 * neither the caption row's nor the toggle's rect.
 *
 *   npx playwright test -c playwright/versions-mode.config.ts
 *
 * Screenshots: one screenshot per state (editor, versions list,
 * "+" open, detail) lands in target/test-tmp/versions-mode/ (gitignored),
 * prefixed by engine.
 */
import { test, expect, type Page } from '../../support/browser-test';
import { mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';
import { ARTICLE, ARTICLE_URL, pageName } from '../mock-site';

const HERE = dirname(fileURLToPath(import.meta.url));
const SHOT_DIR = resolve(HERE, '../../../../../target/test-tmp/versions-mode');
mkdirSync(SHOT_DIR, { recursive: true });

const TOL = 0.5;

interface Rect { x: number; y: number; w: number; h: number }

function closeTo(a: number, b: number, tol = TOL): boolean {
  return Math.abs(a - b) <= tol;
}

function expectRect(actual: Rect | null, expected: Rect | null, label: string, tol = TOL): void {
  expect(actual, `${label}: expected a rect, got null`).not.toBeNull();
  expect(expected, `${label}: expected a rect, got null`).not.toBeNull();
  if (!actual || !expected) return;
  expect(closeTo(actual.x, expected.x, tol), `${label}.x: ${actual.x} vs ${expected.x}`).toBe(true);
  expect(closeTo(actual.y, expected.y, tol), `${label}.y: ${actual.y} vs ${expected.y}`).toBe(true);
  expect(closeTo(actual.w, expected.w, tol), `${label}.w: ${actual.w} vs ${expected.w}`).toBe(true);
  expect(closeTo(actual.h, expected.h, tol), `${label}.h: ${actual.h} vs ${expected.h}`).toBe(true);
}

async function elRect(page: Page, selector: string): Promise<Rect | null> {
  return page.evaluate((sel) => {
    const el = document.querySelector(sel);
    if (!el) return null;
    const b = el.getBoundingClientRect();
    return { x: +b.x.toFixed(2), y: +b.y.toFixed(2), w: +b.width.toFixed(2), h: +b.height.toFixed(2) };
  }, selector);
}

async function computed(page: Page, selector: string, prop: string): Promise<string | null> {
  return page.evaluate(
    ([sel, p]) => {
      const el = document.querySelector(sel);
      return el ? getComputedStyle(el).getPropertyValue(p) : null;
    },
    [selector, prop] as const,
  );
}

/** Right-clicks the leaf breadcrumb segment (the open file — page scope) and
 *  clicks "Versions…", then waits for the PAINTED end state: `is-mode` on
 *  the strip AND the mode layer's own computed opacity settled at 1 — not
 *  just the class, which flips synchronously while the 160ms fade is still
 *  running. */
async function enterVersionsMode(page: Page): Promise<void> {
  await page.locator('.nav-bc-strip > .seg.bc').last().click({ button: 'right' });
  await page.getByText('Versions…', { exact: false }).first().click();
  await page.waitForSelector('.moss-versions');
  await page.waitForFunction(() => {
    const strip = document.querySelector('.nav-bc-strip');
    const modeLayer = document.querySelector('.nav-bc-strip__mode');
    if (!strip?.classList.contains('is-mode') || !modeLayer) return false;
    return getComputedStyle(modeLayer).opacity === '1';
  }, { timeout: 3000 });
  await page.waitForTimeout(250); // the crumbs' own delayed-visibility flip
}

test.beforeEach(async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForSelector('.nav-bc-strip .seg', { timeout: 20000 });
  await page.waitForTimeout(300); // initial breadcrumb/spine allocation settles
});

test('entering Versions mode: the title bar replaces the breadcrumb, landing where the root crumb sat', async ({ page }, testInfo) => {
  const stripBefore = await elRect(page, '.nav-bc-strip');
  const rootChev = await elRect(page, '.nav-bc-strip > .seg.bc[data-path=""] .chev');
  const rootName = await elRect(page, '.nav-bc-strip > .seg.bc[data-path=""] .seg-name');
  await page.screenshot({ path: resolve(SHOT_DIR, `${testInfo.project.name}-editor.png`) });

  await enterVersionsMode(page);
  await page.screenshot({ path: resolve(SHOT_DIR, `${testInfo.project.name}-versions-list.png`) });

  // The strip's own box never moves.
  expectRect(await elRect(page, '.nav-bc-strip'), stripBefore, 'strip');

  // The back crumb's chevron lands exactly where the root crumb's did; its
  // label starts at the same x (width is content-dependent — "Notes" vs
  // "Editor" — and is deliberately not compared).
  const backChev = await elRect(page, '.nav-bc-strip__mode .chev');
  const backName = await elRect(page, '.nav-bc-strip__mode .seg-name');
  expectRect(backChev, rootChev, 'back crumb .chev vs root crumb .chev');
  expect(backName, 'back crumb .seg-name missing').not.toBeNull();
  expect(rootName, 'root crumb .seg-name missing').not.toBeNull();
  if (backName && rootName) expect(closeTo(backName.x, rootName.x)).toBe(true);

  // Every ORIGINAL crumb (direct child of the strip) is hidden by CSS.
  const crumbCount = await page.locator('.nav-bc-strip > .seg.bc').count();
  expect(crumbCount).toBeGreaterThan(0);
  for (let i = 0; i < crumbCount; i++) {
    const vis = await page.locator('.nav-bc-strip > .seg.bc').nth(i).evaluate((el) => getComputedStyle(el).visibility);
    expect(vis).toBe('hidden');
  }

  expect(await computed(page, '.nav-bc-strip__mode', 'opacity')).toBe('1');

  // The subject: "‹ Editor" and the file's own basename, bold — extension
  // kept since the title bar has no icon to
  // tell a file from a folder by.
  expect(await page.locator('.nav-bc-strip__mode .seg-name').textContent()).toBe('Editor');
  const subjectName = page.locator('.mode-subject-name');
  await expect(subjectName).toHaveText(`${pageName(ARTICLE)}.md`);
  const weight = Number(await computed(page, '.mode-subject-name', 'font-weight'));
  expect(weight).toBeGreaterThanOrEqual(600);

  // The path prefix reads as inert chrome, not a second breadcrumb: it uses
  // the same muted token as .ext-hint's non-interactive dim text, not the
  // crumb's own resting color (--moss-color-text-secondary).
  const subjectColor = await computed(page, '.mode-subject', 'color');
  const crumbColor = await computed(page, '.nav-bc-strip > .seg.bc', 'color');
  const mutedColor = await page.evaluate(() => {
    const probe = document.createElement('span');
    probe.style.color = 'var(--moss-color-muted)';
    document.querySelector('.nav-bc-strip')!.appendChild(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  });
  expect(subjectColor).toBe(mutedColor);
  expect(subjectColor).not.toBe(crumbColor);

  expect(await computed(page, '#nav-right', 'opacity')).toBe('0');
});

test('a middle breadcrumb segment is inert by CSS — a real click does nothing', async ({ page }) => {
  const seg = '.nav-bc-strip > .seg.bc[data-path="文字"]';
  // Its own open/collapse state is what the delegated row handler actually
  // toggles on a plain click (`clickRow` → `selectFolder` → `toggleRow` →
  // `handleToggleTop`, tree/controller.ts) — a strictly stronger witness
  // than "Versions mode is still up", which stays true either way (a
  // breadcrumb folder click never exits Versions mode by itself). Without
  // `pointer-events: none` this genuinely flips `aria-expanded`.
  const expandedBefore = await page.getAttribute(seg, 'aria-expanded');

  await enterVersionsMode(page);
  expect(await page.getAttribute(seg, 'aria-expanded')).toBe(expandedBefore);

  const box = await page.locator(seg).boundingBox();
  expect(box).not.toBeNull();
  if (!box) return;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await page.waitForTimeout(150);

  expect(await page.getAttribute(seg, 'aria-expanded')).toBe(expandedBefore);
  await expect(page.locator('.moss-versions')).toHaveCount(1);
  expect(await computed(page, '.nav-body', 'display')).toBe('none');
});

test('the save "+" extends the row sideways without changing the caption row or the toggle', async ({ page }, testInfo) => {
  await enterVersionsMode(page);

  const captionBefore = await elRect(page, '.moss-versions__caption-row');
  const toggleBefore = await elRect(page, '.moss-versions__save-toggle');

  await page.click('.moss-versions__save-toggle');
  await page.waitForSelector('.moss-versions__save-field');
  await page.waitForTimeout(200); // grow-in animation (120ms)
  await page.screenshot({ path: resolve(SHOT_DIR, `${testInfo.project.name}-plus-open.png`) });

  const captionAfter = await elRect(page, '.moss-versions__caption-row');
  const toggleAfter = await elRect(page, '.moss-versions__save-toggle');
  expectRect(captionAfter, captionBefore, 'caption-row (open vs closed)');
  expectRect(toggleAfter, toggleBefore, 'save-toggle (open vs closed)');

  const field = await elRect(page, '.moss-versions__save-field-slot');
  expect(field).not.toBeNull();
  expect(toggleAfter).not.toBeNull();
  if (field && toggleAfter) {
    expect(field.y).toBeGreaterThanOrEqual(toggleAfter.y - TOL);
    expect(field.y + field.h).toBeLessThanOrEqual(toggleAfter.y + toggleAfter.h + TOL);
    expect(field.x).toBeGreaterThan(toggleAfter.x + toggleAfter.w);
  }
});

test('opening a version: the title bar shows "‹ Versions" + the moment/label + Restore, no header row of the surface\'s own', async ({ page }, testInfo) => {
  await enterVersionsMode(page);

  await page.click('.moss-versions__row[data-id="r2"]');
  await page.waitForFunction(() => document.querySelector('.mode-subject-name')?.textContent?.includes('重写前'));
  await page.waitForTimeout(150);
  await page.screenshot({ path: resolve(SHOT_DIR, `${testInfo.project.name}-detail.png`) });

  expect(await page.locator('.nav-bc-strip__mode .seg-name').textContent()).toBe('Versions');
  await expect(page.locator('.mode-subject-name')).toHaveText('Sep 16, 05:05 · 重写前');
  expect(await page.locator('.moss-versions__title-row').count()).toBe(0);

  const strip = await elRect(page, '.nav-bc-strip');
  const restore = await elRect(page, '.moss-versions__restore');
  expect(strip).not.toBeNull();
  expect(restore).not.toBeNull();
  if (strip && restore) {
    // Restore's box lies inside the strip's own box…
    expect(restore.x).toBeGreaterThanOrEqual(strip.x - TOL);
    expect(restore.x + restore.w).toBeLessThanOrEqual(strip.x + strip.w + TOL);
    expect(restore.y).toBeGreaterThanOrEqual(strip.y - TOL);
    expect(restore.y + restore.h).toBeLessThanOrEqual(strip.y + strip.h + TOL);
    // …centred on it.
    const restoreCentreY = restore.y + restore.h / 2;
    const stripCentreY = strip.y + strip.h / 2;
    expect(closeTo(restoreCentreY, stripCentreY, 1)).toBe(true);
  }

  // "‹ Versions" returns to the list's own title bar.
  await page.click('.nav-bc-strip__mode .seg.bc');
  await page.waitForFunction(() => document.querySelector('.nav-bc-strip__mode .seg-name')?.textContent === 'Editor');
  expect(await page.locator('.moss-versions__caption').textContent()).toBe('Versions');

  // "‹ Editor" restores the breadcrumb and removes the mode layer.
  await page.click('.nav-bc-strip__mode .seg.bc');
  await page.waitForFunction(() => !document.querySelector('.nav-bc-strip')?.classList.contains('is-mode'));
  await page.waitForTimeout(200); // opacity/visibility transitions
  expect(await computed(page, '.nav-bc-strip > .seg.bc[data-path=""]', 'visibility')).toBe('visible');
  expect(await computed(page, '.nav-bc-strip > .seg.bc[data-path=""]', 'opacity')).toBe('1');
  expect(await computed(page, '.nav-bc-strip__mode', 'opacity')).toBe('0');
});
