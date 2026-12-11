/**
 * Layout regression guard for the fixed-indent file-tree model.
 *
 * WHY THIS EXISTS
 * ───────────────
 * A CSS-subgrid tree layout sheared ~40px relative to the breadcrumb in WebKit
 * (only) once its overflow:auto scroll container scrolled; Chromium rendered it
 * correctly. The fixed-indent model avoids subgrid, and this gate runs both engines.
 *
 * WHAT IS CHECKED
 * ───────────────
 * SPINE INVARIANT: breadcrumb-seg[d] icon x == tree-row[d] icon x at depths
 * 0, 1, and 2. Both should be at --ft-tl + --ft-base + d*--ft-indent.
 *
 * HAIRLINE: .nav-bc-strip border-bottom spans the full panel width (both left
 * and right edges of .nav-surface).
 *
 * INLINE PAIR: .seg-pair (folder + home file on one row) renders on one row.
 *
 * SCROLL STATE: .nav-body must actually overflow before any measurement.
 * The WebKit subgrid shear only appeared once scrolled — measuring a
 * non-overflowing body would not catch a regression.
 *
 * Run via: pnpm run test:file-tree-layout
 * Config:  playwright/file-tree.config.ts  (Chromium + WebKit, 360x560)
 */
import { test, expect } from '../../support/browser-test';
import { importBundled } from '../../../scripts/node-bundle.mjs';
const { segIconFloor } = await importBundled<typeof import('@symbiosis-lab/moss-ui/ui/editor/tree/spine')>(
  "export { segIconFloor } from '@symbiosis-lab/moss-ui/ui/editor/tree/spine';",
);

const URL = '/playwright/fixtures/file-tree-fixed-indent/live-css.html';

test('spine aligns at depths 0/1/2 and hairline is full-bleed, with the body scrolling', async ({ page }) => {
  await page.goto(URL);
  await page.waitForSelector('.nav-body .seg');

  // Force the scroll state (the WebKit subgrid bug only appeared once scrolled).
  const scrolls = await page.evaluate(() => {
    const b = document.querySelector('.nav-body') as HTMLElement;
    b.scrollTop = 40;
    return b.scrollHeight > b.clientHeight;
  });
  expect(scrolls, 'nav-body must overflow to exercise the scroll-container case').toBe(true);

  const m = await page.evaluate(() => {
    // Returns the horizontal center of the first icon (.chev or .dot) inside el.
    const cx = (el: Element | null): number | null => {
      const a = el?.querySelector('.chev, .dot');
      if (!a) return null;
      const r = a.getBoundingClientRect();
      return (r.left + r.right) / 2;
    };

    // Breadcrumb segments in DOM order (index === depth).
    const bcSegs = [...document.querySelectorAll('.nav-bc-strip .seg.bc')];
    const bcByDepth = (d: number) => cx(bcSegs[d] ?? null);

    // First tree row at depth d that is NOT inside a .seg-pair (so we measure
    // standalone rows, not the inline-pair folder which has extra flex context).
    const treeByDepth = (d: number) => {
      const row = [...document.querySelectorAll('.nav-body .seg')].find(
        r =>
          (r as HTMLElement).getAttribute('data-depth') === String(d) &&
          !r.closest('.seg-pair')
      );
      return cx(row ?? null);
    };

    const surf = document.querySelector('.nav-surface')!.getBoundingClientRect();
    const strip = document.querySelector('.nav-bc-strip')!.getBoundingClientRect();

    // Inline pair elements.
    const pair = document.querySelector('.seg-pair');
    const pairFolder = pair?.querySelector('.seg:not(.home-inline)') as HTMLElement | null;
    const pairHome = pair?.querySelector('.seg.home-inline') as HTMLElement | null;

    return {
      d0: { bc: bcByDepth(0), tree: treeByDepth(0) },
      d1: { bc: bcByDepth(1), tree: treeByDepth(1) },
      d2: { bc: bcByDepth(2), tree: treeByDepth(2) },
      // Hairline: strip must be flush with the panel surface on both sides.
      stripLeft: strip.left - surf.left,
      stripRight: surf.right - strip.right,
      // Inline pair: both elements must share the same top coordinate.
      pairSameRow:
        pairFolder && pairHome
          ? Math.abs(
              pairFolder.getBoundingClientRect().top -
                pairHome.getBoundingClientRect().top
            )
          : null,
    };
  });

  // ── Spine invariant ────────────────────────────────────────────────────
  // bc-seg[d] chevron/dot x must equal tree-row[d] chevron/dot x.
  for (const d of ['d0', 'd1', 'd2'] as const) {
    expect(m[d].bc, `${d} bc icon measured`).not.toBeNull();
    expect(m[d].tree, `${d} tree icon measured`).not.toBeNull();
    expect(
      Math.abs((m[d].bc as number) - (m[d].tree as number)),
      `${d} spine delta (bc icon x vs tree icon x)`
    ).toBeLessThanOrEqual(1);
  }

  // ── Hairline full-bleed ────────────────────────────────────────────────
  // .nav-bc-strip border-bottom must span from the left to right edge of
  // .nav-surface (≤1px tolerance for sub-pixel layout).
  expect(Math.abs(m.stripLeft), 'hairline reaches left edge of panel').toBeLessThanOrEqual(1);
  expect(Math.abs(m.stripRight), 'hairline reaches right edge of panel').toBeLessThanOrEqual(1);

  // ── Inline folder-note pair on one row ────────────────────────────────
  expect(m.pairSameRow, 'inline pair elements found').not.toBeNull();
  expect(m.pairSameRow as number, 'inline pair folder and home file on same row').toBeLessThanOrEqual(1);
});

/**
 * Tree state row (sash model): "collapsed is not a state" — an open
 * folder level with nothing to show must render a visible placeholder, not
 * zero pixels. jsdom can assert the row EXISTS (file-tree-state-rows.test.ts)
 * but not that it PAINTS: computed visibility, non-zero height, and readable
 * (non-transparent) text are cascade facts only a real engine can check.
 */
test('Tree state row is actually visible, not zero-height or transparent', async ({ page }) => {
  await page.goto(URL);
  await page.waitForSelector('.nav-state-row');

  const m = await page.evaluate(() => {
    const el = document.querySelector('.nav-state-row') as HTMLElement;
    const cs = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    return {
      display: cs.display,
      visibility: cs.visibility,
      opacity: parseFloat(cs.opacity),
      color: cs.color,
      height: r.height,
      text: el.textContent?.trim() ?? '',
    };
  });

  expect(m.display).not.toBe('none');
  expect(m.visibility).not.toBe('hidden');
  expect(m.opacity).toBeGreaterThan(0);
  expect(m.height).toBeGreaterThan(0);
  expect(m.text.length).toBeGreaterThan(0);
  // A fully transparent computed color would be readable-by-DOM but
  // invisible-by-eye — the exact failure mode this row must prevent.
  expect(m.color).not.toMatch(/rgba?\([^)]*,\s*0\s*\)$/);
});

test('spine aligns at ALLOCATED per-depth widths (adaptive), body scrolling, no h-scroll', async ({ page }) => {
  // The adaptive mode drives a VARIABLE prefix-offset array O[] = [0,90,150,250]
  // (uneven per-depth widths) on both the breadcrumb segs (inline flex-basis)
  // and the tree rows (--ft-offset) — the production single-shared-array model.
  // The spine MUST still align Δ≤1px at these variable widths, the hairline
  // stay full-bleed, and the breadcrumb strip MUST NOT scroll horizontally.
  await page.goto(URL + '?mode=adaptive');
  await page.waitForSelector('.nav-body .seg');

  const scrolls = await page.evaluate(() => {
    const b = document.querySelector('.nav-body') as HTMLElement;
    b.scrollTop = 40;
    return b.scrollHeight > b.clientHeight;
  });
  expect(scrolls, 'nav-body must overflow to exercise the scroll-container case').toBe(true);

  const m = await page.evaluate(() => {
    const cx = (el: Element | null): number | null => {
      const a = el?.querySelector('.chev, .dot');
      if (!a) return null;
      const r = a.getBoundingClientRect();
      return (r.left + r.right) / 2;
    };
    const bcSegs = [...document.querySelectorAll('.nav-bc-strip .seg.bc')];
    const treeByDepth = (d: number) => {
      const row = [...document.querySelectorAll('.nav-body .seg')].find(
        r => (r as HTMLElement).getAttribute('data-depth') === String(d) && !r.closest('.seg-pair')
      );
      return cx(row ?? null);
    };
    const surf = document.querySelector('.nav-surface')!.getBoundingClientRect();
    const strip = document.querySelector('.nav-bc-strip') as HTMLElement;
    const stripRect = strip.getBoundingClientRect();
    return {
      d0: { bc: cx(bcSegs[0] ?? null), tree: treeByDepth(0) },
      d1: { bc: cx(bcSegs[1] ?? null), tree: treeByDepth(1) },
      d2: { bc: cx(bcSegs[2] ?? null), tree: treeByDepth(2) },
      stripLeft: stripRect.left - surf.left,
      stripRight: surf.right - stripRect.right,
      // Breadcrumb strip must never scroll horizontally (full-bleed, non-scrolling).
      hScroll: strip.scrollWidth > strip.clientWidth + 1,
    };
  });

  // Spine invariant at the ALLOCATED (variable) per-depth widths.
  for (const d of ['d0', 'd1', 'd2'] as const) {
    expect(m[d].bc, `${d} bc icon measured`).not.toBeNull();
    expect(m[d].tree, `${d} tree icon measured`).not.toBeNull();
    expect(
      Math.abs((m[d].bc as number) - (m[d].tree as number)),
      `${d} spine delta at adaptive width`
    ).toBeLessThanOrEqual(1);
  }
  // Hairline still full-bleed under variable widths.
  expect(Math.abs(m.stripLeft), 'hairline reaches left edge').toBeLessThanOrEqual(1);
  expect(Math.abs(m.stripRight), 'hairline reaches right edge').toBeLessThanOrEqual(1);
  // No horizontal breadcrumb scroll (degenerate-overflow guard).
  expect(m.hScroll, 'breadcrumb strip does not scroll horizontally').toBe(false);
});

/**
 * An icon-only ancestor has to actually fit its icon.
 *
 * When the panel is too narrow for every crumb to stay legible, the allocator
 * demotes ancestors root-first: it drops `.is-iconified` on them and pins them
 * to `segIconFloor(--ft-base)` px. That floor is a hand-count of the chevron's
 * box — 18px circle + 3px gap + the seg's own end padding + a pixel of slack —
 * and nothing in jsdom can check it, since jsdom lays nothing out. It is
 * IMPORTED from the shipped module rather than copied: a copy
 * here could say 26 while the prose beside it said 22, which is exactly the drift
 * `segIconFloor` was exported to end. If the chevron ever grows,
 * the demoted crumb clips its own icon and the row becomes a line of half-moons.
 *
 * Also pins the two cascade facts the demotion rests on: the label is gone, and
 * the legible floor (`--ft-seg-min`, which the demotion exists to reclaim) is
 * no longer holding the crumb open.
 */
test('a demoted breadcrumb fits its chevron and shows no label', async ({ page }) => {
  await page.goto(URL);
  await page.waitForSelector('.nav-bc-strip .seg.bc');

  // Read the live inset, then let the SHIPPED function decide the floor — the
  // gate must not carry its own copy of that arithmetic.
  const ftBase = await page.evaluate(() => {
    const grid = document.querySelector('.nav-grid') as HTMLElement;
    return parseFloat(getComputedStyle(grid).getPropertyValue('--ft-base')) || 8;
  });

  const m = await page.evaluate((floor) => {
    const seg = document.querySelector('.nav-bc-strip .seg.bc') as HTMLElement;
    seg.classList.add('is-iconified');
    seg.style.flex = `0 0 ${floor}px`;

    const label = seg.querySelector('.seg-name') as HTMLElement;
    const chev = seg.querySelector('.chev, .dot') as HTMLElement;
    const segBox = seg.getBoundingClientRect();
    const chevBox = chev.getBoundingClientRect();
    return {
      labelDisplay: getComputedStyle(label).display,
      minInlineSize: getComputedStyle(seg).minInlineSize,
      segWidth: segBox.width,
      chevOverhang: chevBox.right - segBox.right,
      segClips: seg.scrollWidth > seg.clientWidth + 1,
    };
  }, segIconFloor(ftBase));

  expect(m.labelDisplay, 'the label is hidden, not merely clipped').toBe('none');
  expect(parseFloat(m.minInlineSize), 'the legible floor is released').toBe(0);
  expect(m.segWidth, 'the crumb honours the narrow width it was given').toBeLessThan(40);
  expect(m.chevOverhang, 'the chevron fits inside the demoted crumb').toBeLessThanOrEqual(0);
  expect(m.segClips, 'nothing is left overflowing the demoted crumb').toBe(false);
});
