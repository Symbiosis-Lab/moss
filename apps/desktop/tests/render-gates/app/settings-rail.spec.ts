import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the settings rail's catalog affordance (the plugins-and-themes
 * row) and the App Settings bridge.
 *
 * The rail says what it says with shape alone, and jsdom can see none of it: it
 * has no layout, so "full width", "32px" and "aligned" are all zero to it, and
 * no cascade, so "the selected catalog row wears the same fill as a selected
 * section" has no answer. Those ARE the design. The catalog row is a tab in
 * every way a user can act on — arrow keys reach it, it can be the selected
 * section — so it has to LOOK selectable the same way, and it only inherits
 * that fill and that box by not overriding them.
 *
 * The subject is the SHIPPED controller: the harness mounts `SettingsTabs` and
 * lets it build its own DOM, so a variant that stops emitting a class, or a
 * stylesheet that stops styling one, fails here rather than in a picture.
 *
 * Asked of both engines — moss's windows are WebKit, the CSS is authored in
 * Chromium.
 *
 *   npx playwright test -c playwright/settings-rail.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/** `@import`s would need a server; every sheet is inlined explicitly instead. */
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css'),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
];

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'settings-rail-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

const CATALOG = '.moss-settings-tabs-item--catalog';
const SECTION_ROW = '[data-section-id="analytics"]';
const BRIDGE = '.moss-settings-tabs-bridge';

async function mount(page: Page): Promise<void> {
  await page.setContent(
    '<!doctype html><html><head><meta charset="utf-8"><style>body{margin:0;padding:24px}</style></head><body></body></html>',
  );
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.waitForSelector('.moss-settings-rail');
}

const box = (page: Page, sel: string) =>
  page.locator(sel).evaluate((el) => {
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    return { left: r.left, right: r.right, width: r.width, height: r.height, bg: cs.backgroundColor };
  });

/** The rail's CONTENT column — inside its padding and its right hairline. */
const railContent = (page: Page) =>
  page.locator('.moss-settings-rail').evaluate((el) => {
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    return {
      left: r.left + parseFloat(cs.paddingLeft),
      right: r.right - parseFloat(cs.paddingRight) - parseFloat(cs.borderRightWidth),
    };
  });

test.beforeEach(async ({ page }) => {
  // Wide enough for the rail to stand beside the page.
  await page.setViewportSize({ width: 1100, height: 620 });
  await mount(page);
});

/* The catalog row shares the section rows' box. It once shipped as
   a 32px centred circle, and this gate asserted that — the argument being that a
   different silhouette says "not a section" without needing a divider. What it
   said instead was that selecting it does something other than select a section:
   the chosen row changed shape and width while every other chosen row did not.

   Geometry is the whole of it, so it can only be checked in an engine: the row's
   width comes from `align-self: stretch` against the rail's content column, and
   its selected fill comes from `.moss-settings-tabs-item.active` — which it can
   only inherit if it stops overriding the box. What still marks it as different
   in kind is its CONTENT: a bare glyph, no label. */
test('the catalog shares the section rows box', async ({ page }) => {
  const [rail, catalog, row] = [await railContent(page), await box(page, CATALOG), await box(page, SECTION_ROW)];

  // Spans the rail's content column, exactly like a section row.
  expect(catalog.width).toBeCloseTo(rail.right - rail.left, 0);
  expect(catalog.width).toBeCloseTo(row.width, 0);
  expect(catalog.height).toBeCloseTo(row.height, 0);

  // Still at least a 32px target (SC 2.5.8's floor).
  expect(catalog.height).toBeGreaterThanOrEqual(32);

  // Left edges line up: no row is inset or centred relative to the others.
  expect(Math.abs(catalog.left - (await box(page, SECTION_ROW)).left)).toBeLessThan(1);
});

test('the row never grows on hover — it only changes fill', async ({ page }) => {
  const rest = await box(page, CATALOG);
  await page.hover(CATALOG);
  await page.waitForTimeout(250); // past the 0.15s fill transition
  const hovered = await box(page, CATALOG);

  // A target that changes size mid-approach is the Fitts violation the design
  // vocabulary bans, and 24px is the floor it must never dip under.
  expect(hovered.width).toBeCloseTo(rest.width, 1);
  expect(hovered.height).toBeCloseTo(rest.height, 1);
  expect(hovered.bg).not.toBe(rest.bg);
});

test('a selected catalog wears the same fill a selected section does', async ({ page }) => {
  // Read the section's selected fill FIRST, while a section is the selected
  // one. Reading it after `selectCatalog()` would find `.active` on the circle
  // itself and compare it to itself — a test that passes with the circle
  // painted transparent.
  const selectedRow = await page.locator('[data-section-id="deployment"]').evaluate(
    (el) => getComputedStyle(el).backgroundColor,
  );
  expect(selectedRow).not.toBe('rgba(0, 0, 0, 0)'); // the harness starts here
  await page.evaluate(() => (window as unknown as { selectCatalog(): void }).selectCatalog());
  await page.waitForTimeout(250); // past the 0.15s fill transition — mid-flight it still reads transparent
  const catalog = await box(page, CATALOG);

  // It IS a tab — it selects a section of this modal — so "which section am I
  // in" must have one answer in one visual language. A bottom-mounted button
  // could not carry this, which is why the circle stayed in the rail.
  expect(catalog.bg).toBe(selectedRow);
});

/* Where the rail has no room beside the page it stands above it, and every
   section stays in view. */
test('at a narrow width every section is still on screen and selectable', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 700 });
  await page.evaluate(() => {
    (document.querySelector('.moss-modal--settings') as HTMLElement).style.width = '100%';
    document.body.style.padding = '0';
  });
  for (const id of ['deployment', 'services', 'analytics', 'email', 'channels']) {
    const item = page.locator(`[data-section-id="${id}"]`);
    await expect(item, id).toBeInViewport({ ratio: 1 });
    const r = await item.boundingBox();
    expect(r, id).not.toBeNull();
    expect(r!.height, id).toBeGreaterThanOrEqual(24);
    await item.click();
    expect(await page.evaluate(() => document.body.dataset.selected)).toBe(id);
  }
  await expect(page.locator(BRIDGE)).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
});

test('the App Settings bridge spans the rail and sits at its foot', async ({ page }) => {
  const [rail, bridge, row] = [await railContent(page), await box(page, BRIDGE), await box(page, SECTION_ROW)];

  // Full content width, like every row above it — shrink-wrapped it left a
  // ragged right edge that read as a mistake rather than a difference in kind.
  expect(bridge.width).toBeCloseTo(rail.right - rail.left, 0);
  expect(bridge.width).toBeCloseTo(row.width, 0);

  // Pinned to the bottom, and outside the tablist: a tablist's children are
  // tabs, and this one opens another window instead of selecting a section.
  const { gap, insideTablist } = await page.locator(BRIDGE).evaluate((el) => ({
    gap: el.closest('.moss-settings-rail')!.getBoundingClientRect().bottom - el.getBoundingClientRect().bottom,
    insideTablist: !!el.closest('[role="tablist"]'),
  }));
  expect(gap).toBeLessThan(20); // the rail's own 16px padding, nothing more
  expect(insideTablist).toBe(false);
});
