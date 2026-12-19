import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { resolveCmPeerAliases } from '../../../scripts/esbuild-cm-peers.mjs';

/**
 * RENDER GATE — the breadcrumb never runs under the titlebar buttons.
 *
 * `.nav-right` (＋, its caret, the layout toggle, the save-status anchor) is
 * absolutely positioned over the right end of the breadcrumb row, so it takes
 * space out of the row without taking it out of the row's width. The spine
 * allocator has to be told; `navReserve()` is what tells it.
 *
 * Only an engine can check this, for two reasons. The buttons' width is not a
 * constant — it is glyph metrics, flex gaps and a variable-width status anchor,
 * and it differs between WebKit and chromium. And the collision is a computed
 * geometry question about two boxes that never share a parent's flow.
 *
 * Both halves are asserted with the SHIPPED functions (`navReserve`,
 * `allocateSpine`, exported from tree/spine.ts and bundled by the harness),
 * fed by real measurements from the real markup — not a mirrored copy of the
 * arithmetic, which is exactly the drift a gate like this exists to prevent.
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/editor/file-tree.css"),
  // The save badge's own sheet. editor.css @imports it and stripImports drops
  // that, so without this line the badge renders as a bare block with an inline
  // label — and max-width does not apply to an inline box, so the truncation
  // asserted below would be measured against markup that never ships.
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/inline-status.css'),
];

// The app's own strip: it pads the page and names its width for the editor.
const panelScript = readFileSync(resolve(ROOT, '../../crates/moss-desktop/src/plugins/commands.rs'), 'utf8')
  .match(/pub const DIVIDER_EDGE_SCRIPT: &str = r#"([\s\S]*?)"#;/)![1];
const stripWidth = Number(panelScript.match(/var STRIP = '(\d+)px'/)![1]);

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'editor-chrome-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  alias: resolveCmPeerAliases(),
  write: false,
}).outputFiles[0].text;

/** The deepest path the fixture offers — the case most likely to collide. */
const DEEP = ['home', 'writing', 'essays', 'field-notes', 'a-fairly-long-file-name'];

async function mount(page: Page, panelWidth: string): Promise<void> {
  await page.setContent(
    '<!doctype html><html><head><meta charset="utf-8">' +
      '<style>html,body{margin:0;height:100%}#moss-editor-root{height:100vh;display:flex;flex-direction:column}</style>' +
      // own-titlebar: --moss-traffic-light-inset only resolves to 76px under this
      // class — without it "windowed" reads the non-macOS 0px branch
      // and the fullscreen test's own premise (`windowed.ftTl` > 0) never holds.
      '</head><body class="own-titlebar"></body></html>',
  );
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addStyleTag({
    content: '*,*::before,*::after{transition:none!important;animation:none!important}',
  });
  await page.addScriptTag({ content: bundle });
  await page.evaluate((w) => {
    document.getElementById('moss-editor-root')!.style.width = w;
  }, panelWidth);
  await expect(page.locator('.nav-right')).toHaveCount(1);
}

/**
 * Run the shipped allocator exactly the way `applySpineAllocation` does, from
 * measurements taken in this engine, and report where the leaf's right edge
 * lands in viewport coordinates — under both the current reservation and the
 * flat gutter it replaced.
 */
const allocate = (page: Page, names: string[]) =>
  page.evaluate((crumbs) => {
    const { mountCrumbs, allocateSpine, navReserve, segIconFloor, FT_PR_BASE, FT_NAV_GUTTER } =
      window.__chrome;
    mountCrumbs(crumbs);

    const grid = document.getElementById('nav-grid')!;
    const navRight = document.getElementById('nav-right')!;
    const strip = document.getElementById('nav-bc-strip')!;
    const segEls = Array.from(strip.querySelectorAll('.seg.bc')) as HTMLElement[];

    const cs = getComputedStyle(grid);
    const px = (name: string, fallback: number): number => {
      const v = parseFloat(cs.getPropertyValue(name));
      return Number.isFinite(v) ? v : fallback;
    };
    const gridRect = grid.getBoundingClientRect();
    const panelW = gridRect.width;
    const ftTl = px('--moss-traffic-light-inset', 76);
    const ftMin = px('--ft-seg-min', 72);
    const ftBase = px('--ft-base', 8);
    const navW = navRight.getBoundingClientRect().width;

    // Content widths, measured the way file-tree.ts measures them.
    for (const el of segEls) {
      el.style.flex = '0 0 auto';
      el.classList.remove('is-iconified');
    }
    const content = segEls.map((el) => Math.ceil(el.getBoundingClientRect().width));
    const input = content.map((c) => ({ content: c, floor: ftMin, icon: segIconFloor(ftBase) }));

    // APPLY the allocation to the real segments and read back where the last
    // crumb is actually PAINTED. Deriving the leaf edge arithmetically instead
    // (grid.left + inset + offset[N]) makes the assertion an algebraic identity
    // that follows from the constants, true for any fixture and any glyph
    // metrics — so it would hold with the layout broken. The engine has to be
    // the one that answers where the box ended up.
    const run = (ftPr: number) => {
      const L = Math.max(0, panelW - ftTl - ftPr);
      const r = allocateSpine(L, input, Infinity, panelW, { iconified: 0 });
      strip.style.setProperty('--ft-pr', `${ftPr}px`);
      for (let i = 0; i < segEls.length; i++) {
        segEls[i].style.flex = `0 0 ${r.width[i]}px`;
        segEls[i].classList.toggle('is-iconified', i < r.state.iconified);
      }
      // Force layout, then read the painted edge of the last crumb.
      return segEls[segEls.length - 1].getBoundingClientRect().right;
    };

    const leafRightReserved = run(navReserve(navW));
    const leafRightFlat = run(FT_PR_BASE);
    // Leave the strip in the shipping state rather than the mutant's.
    run(navReserve(navW));

    return {
      navW,
      panelW,
      navRightLeft: navRight.getBoundingClientRect().left,
      gutter: FT_NAV_GUTTER,
      ftTl,
      // What ships.
      leafRightReserved,
      // What shipped before: a flat gutter that knew nothing about the buttons.
      leafRightFlat,
    };
  }, names);

/**
 * THE INVARIANT.
 *
 * At the depth most likely to collide, the last crumb's right edge stops clear of
 * the buttons — and clear by the gutter, not merely touching them. An edge that
 * kisses the first button reads as a bug even though nothing overlaps, which is
 * why `FT_NAV_GUTTER` exists and why the margin is asserted rather than `<=`.
 */
test('a deep path keeps the leaf clear of .nav-right by the full gutter', async ({ page }) => {
  await mount(page, '520px');
  const a = await allocate(page, DEEP);

  expect(a.navW).toBeGreaterThan(0); // the buttons really did measure
  expect(a.leafRightReserved).toBeLessThanOrEqual(a.navRightLeft - a.gutter + 1);
});

/**
 * THE REGRESSION IT CATCHES.
 *
 * Without this the gate above could pass for the wrong reason — a panel wide
 * enough that nothing would have collided anyway. So assert that at these exact
 * numbers the flat gutter DOES overlap the buttons: this fixture is a real
 * instance of the bug, and reverting `navReserve` turns the test above red.
 */
test('the flat 14px gutter it replaced overlaps the buttons at the same width', async ({ page }) => {
  await mount(page, '520px');
  const a = await allocate(page, DEEP);

  expect(a.leafRightFlat).toBeGreaterThan(a.navRightLeft);
  // And the fix is strictly a retreat, never a nudge the other way.
  expect(a.leafRightReserved).toBeLessThan(a.leafRightFlat);
});

/**
 * RESERVING IS FREE WHEN THE CRUMBS ALREADY FIT.
 *
 * The whole design rests on this: the allocator never grows a segment past its
 * content, so a row with room to spare lays out identically whether or not the
 * buttons were reserved. If that stopped holding, the fix would be paying width
 * on every shallow path — the common case — to protect the rare deep one.
 */
test('a shallow path on a wide panel is laid out identically either way', async ({ page }) => {
  await mount(page, '900px');
  const a = await allocate(page, ['home', 'notes.md']);

  expect(a.leafRightReserved).toBeCloseTo(a.leafRightFlat, 0);
  expect(a.leafRightReserved).toBeLessThan(a.navRightLeft - a.gutter);
});

/**
 * FULLSCREEN MOVES THE ROW LEFT WITHOUT MOVING THE BUTTONS.
 *
 * `--moss-traffic-light-inset` collapses to 0 in fullscreen, so the row gains
 * ~76px at its START while `.nav-right` stays where it is. The reservation is
 * measured from the buttons, not derived from the inset, so it must survive that
 * — and the extra room must go to crumbs, not past the buttons.
 */
test('fullscreen: the row grows leftward and still clears the buttons', async ({ page }) => {
  await mount(page, '520px');
  const windowed = await allocate(page, DEEP);

  await page.evaluate(() => document.body.classList.add('fullscreen-mode'));
  const full = await allocate(page, DEEP);

  // The premise: fullscreen actually took effect. Without this the class could
  // stop collapsing the inset — a rename, a changed selector — and the test
  // would stay green while asserting nothing about fullscreen at all.
  expect(windowed.ftTl).toBeGreaterThan(0);
  expect(full.ftTl).toBe(0);

  expect(full.navRightLeft).toBeCloseTo(windowed.navRightLeft, 0); // buttons unmoved
  expect(full.leafRightReserved).toBeLessThanOrEqual(full.navRightLeft - full.gutter + 1);
});

/**
 * A FAILED SAVE MUST NOT MOVE THE TREE.
 *
 * `#moss-save-status` lives inside `.nav-right`, and a failed save leaves a badge
 * there that has no max-width and does not go away. In the button row's flow it
 * would widen the cluster and push the buttons left — and the reservation
 * measured from those buttons feeds `offset[]`, which is what tree-row
 * indentation is measured from. So a save failure would shift the ENTIRE file
 * tree sideways and leave it shifted, from a document state that has nothing to
 * do with the tree.
 *
 * editor.css takes the anchor out of flow for exactly this reason. The badge then
 * grows leftward OVER the crumbs, which is what it does today and is a separate
 * (real) problem — the fix for that is moving document status out of the titlebar,
 * not a reservation wide enough to hold it, which would spend the breadcrumb's
 * width on a state that is usually absent.
 *
 * Only an engine can answer this: it is whether an absolutely-positioned child
 * participates in its parent's shrink-wrap, which is layout, and jsdom reports 0
 * for every width involved.
 */
test('a persistent save badge does not move the breadcrumbs', async ({ page }) => {
  await mount(page, '520px');
  const before = await allocate(page, DEEP);

  const badgeW = await page.evaluate(() => {
    // The real badge, built the way inline-status.ts builds it — a fake span
    // would not exercise the shrink-to-fit that collapsed it to one word per
    // line, because that depends on the shipped class being an inline-flex.
    const badge = document.createElement('div');
    badge.className = 'moss-inline-status is-failed';
    const label = document.createElement('span');
    label.className = 'moss-inline-status__label';
    // A real backend error, not a slogan: the label is
    // t('status.failed') with the advisory's text substituted in, so its length
    // is whatever the OS said. Unbounded, it grows off the LEFT edge of the
    // clipping nav surface and takes "Save failed:" with it, leaving the tail of
    // a path as the whole message.
    label.textContent =
      'Save failed: could not write file because the folder is read-only and iCloud has evicted it';
    badge.appendChild(label);
    document.getElementById('moss-save-status')!.appendChild(badge);
    const r = badge.getBoundingClientRect();
    return { w: r.width, h: r.height, left: r.left };
  });
  const after = await allocate(page, DEEP);

  // The premise: the badge is really there and really is wide. The height bound
  // is the second half of it — out of flow against a narrow containing block the
  // label shrink-wraps to one word per LINE, which is a badge nobody can read
  // even though it moved nothing.
  expect(badgeW.w).toBeGreaterThan(80);
  expect(badgeW.h).toBeLessThan(28);
  // And it truncates at its own end rather than running off the panel's, where
  // the clip would eat the front of the sentence instead of the back.
  expect(badgeW.left).toBeGreaterThanOrEqual(0);
  // The buttons did not move, so the reservation did not change...
  expect(after.navRightLeft).toBeCloseTo(before.navRightLeft, 0);
  expect(after.navW).toBeCloseTo(before.navW, 0);
  // ...and neither did the crumbs, which is the thing that would have been
  // visible: every tree row is indented from this number.
  expect(after.leafRightReserved).toBeCloseTo(before.leafRightReserved, 0);
});

test('with the divider strip on, the bars reach the window edge and the scroller stays beside it', async ({ page }) => {
  await page.setViewportSize({ width: 500, height: 700 });
  await mount(page, '');
  await page.addScriptTag({ content: panelScript });
  const measure = () => page.evaluate(() => {
    const right = (q: string) => document.querySelector(q)!.getBoundingClientRect().right;
    return {
      bar: right('.nav-surface'),
      hairline: right('.nav-bc-strip'),
      scroller: right('.cm-scroller'),
      // A folder's listing has no .cm-scroller; the pane itself scrolls.
      pane: right('.moss-editor-cm'),
      buttons: right('.nav-right'),
      sideways: document.documentElement.scrollWidth,
    };
  });
  expect(await measure()).toMatchObject({ bar: 500, hairline: 500, scroller: 500 });
  await page.evaluate(() =>
    (window as unknown as { __moss_divider_enabled(on: boolean): void }).__moss_divider_enabled(true));
  const on = await measure();
  const beside = 500 - stripWidth;
  expect(on).toMatchObject({ bar: 500, hairline: 500, scroller: beside, pane: beside, sideways: 500 });
  expect(on.buttons).toBeLessThanOrEqual(beside);
});
