import { test, expect, type Page } from '../../support/browser-test';
import { mountEditorChrome } from './harness/mount';

/**
 * RENDER GATE — the insert bar stays pinned to the bottom of the editor pane.
 *
 * A `position: fixed` bar would pin to the VIEWPORT and so
 * ignore the pane it belongs to. It is `position: absolute` inside
 * `#moss-editor-cm`, which is the right owner but buys a dependency on that
 * box: an absolutely-positioned child scrolls away with its containing block's
 * content, and `#moss-editor-cm` carries `overflow-y: auto`. The layout only
 * works because the box never actually overflows — CM6's `.cm-editor` is
 * `height: 100%` and does its own scrolling in `.cm-scroller`.
 *
 * That is an assumption about a box we do not fully own, so this asserts it
 * instead of trusting it, and asserts it against a 400-line document — the case
 * where being wrong is visible. jsdom cannot answer any of it: every rect it
 * reports is zero, and it implements no scrolling at all.
 *
 * The subject is shipped code — a real EditorView carrying the real
 * `insertBarExtension` (see harness/editor-chrome-harness.ts).
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts
 */

const geom = (page: Page) =>
  page.evaluate(() => {
    const pane = document.getElementById('moss-editor-cm')!;
    const scroller = document.querySelector('.cm-scroller') as HTMLElement;
    const bar = document.querySelector('.insert-bar') as HTMLElement;
    const p = pane.getBoundingClientRect();
    const b = bar.getBoundingClientRect();
    return {
      paneScrollH: pane.scrollHeight,
      paneClientH: pane.clientHeight,
      paneScrollTop: pane.scrollTop,
      scrollerScrollH: scroller.scrollHeight,
      scrollerClientH: scroller.clientHeight,
      scrollerScrollTop: scroller.scrollTop,
      paneBottom: p.bottom,
      paneTop: p.top,
      paneCenterX: p.left + p.width / 2,
      barBottom: b.bottom,
      barCenterX: b.left + b.width / 2,
      barWidth: b.width,
    };
  });

test.beforeEach(async ({ page }) => {
  await mountEditorChrome(page);
});

/**
 * THE PANE DOES NOT SCROLL; THE SCROLLER DOES.
 *
 * This is the load-bearing half. If `#moss-editor-cm` ever became the scrolling
 * box, an `overflow-y: auto` ancestor plus an absolute child means the bar
 * scrolls up out of view — with no symptom until a document is long enough.
 */
test('the overflow lives in .cm-scroller, not in the pane that positions the bar', async ({
  page,
}) => {
  const g = await geom(page);
  // A 400-line document really is taller than the viewport, or this proves nothing.
  expect(g.scrollerScrollH).toBeGreaterThan(g.scrollerClientH + 100);
  // And yet the pane itself has nothing to scroll.
  expect(g.paneScrollH).toBe(g.paneClientH);
});

test('the bar sits at the bottom of the pane, and stays there after scrolling to the end', async ({
  page,
}) => {
  const before = await geom(page);
  const viewportH = page.viewportSize()!.height;
  // The premise: the pane ends well above the window does, so "pinned to the
  // pane" and "pinned to the viewport" are different places.
  expect(viewportH - before.paneBottom).toBeGreaterThan(100);
  // Inside the pane, near its bottom edge (editor.css offsets it by `bottom`).
  expect(before.paneBottom - before.barBottom).toBeGreaterThanOrEqual(0);
  expect(before.paneBottom - before.barBottom).toBeLessThan(40);

  await page.evaluate(() => {
    const s = document.querySelector('.cm-scroller') as HTMLElement;
    s.scrollTop = s.scrollHeight;
  });
  await page.waitForTimeout(50);

  const after = await geom(page);
  expect(after.scrollerScrollTop).toBeGreaterThan(0); // we really did scroll
  expect(after.paneScrollTop).toBe(0); // and the pane did not move
  expect(after.barBottom).toBeCloseTo(before.barBottom, 0);
});

/**
 * THE PILL CENTRES ON THE PANE, NOT THE WINDOW.
 *
 * `position: fixed` centred it on the viewport, which was indistinguishable
 * from correct while the editor filled the window and wrong the moment it did
 * not. The action panel is a split pane in the shipping app, so this is the
 * normal case, not an edge one.
 */
test('the pill centres on the editor pane even when the pane is narrower than the window', async ({
  page,
}) => {
  await page.evaluate(() => {
    // Shrink the pane the way the split divider does, then let the bar refit.
    document.getElementById('moss-editor-root')!.style.width = '60%';
    window.dispatchEvent(new Event('resize'));
  });
  await page.waitForTimeout(80);

  const g = await geom(page);
  const viewportCenterX = page.viewportSize()!.width / 2;
  // The premise: the pane is now off-centre in the window, so the two candidate
  // centres are far apart and the test can tell them apart at all.
  expect(Math.abs(g.paneCenterX - viewportCenterX)).toBeGreaterThan(50);
  expect(g.barCenterX).toBeCloseTo(g.paneCenterX, 0);
  // Which is to say: NOT the viewport's centre, the way `position: fixed` had it.
  expect(Math.abs(g.barCenterX - viewportCenterX)).toBeGreaterThan(50);
});
