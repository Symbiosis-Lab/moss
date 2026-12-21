import { test, expect, type Page } from '../../support/browser-test';
import { mountEditorChrome } from './harness/mount';

/**
 * RENDER GATE — the insert bar's format page stays inside its pill.
 *
 * The pill is a centred glass capsule with `overflow: hidden`, and its width is
 * fitted to its contents by hand (`fitWidth` in cm-insert-bar.ts) because the
 * page is absolutely positioned and would otherwise collapse it. Anything the
 * fit fails to account for is not a layout error that shows up as a wrong
 * number — it is scissored off the trailing end, silently.
 *
 * The fit must account for the page's inset at both ends (5px) and, beside the
 * doc-state cluster, the room the cluster takes. Only an engine can answer
 * this: where the row ends differs per engine, which is why this asserts in
 * chromium and webkit and why the widths below bracket the divider's own clamp
 * (390px, `MIN_PANEL_WIDTH`). jsdom reports 0 for every rect involved.
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts
 */

/** Measure the format page against the pill that contains it. */
const geometry = (page: Page) =>
  page.evaluate(() => {
    const q = <T extends Element>(s: string): T => document.querySelector(s) as T;
    const pill = q<HTMLElement>('.insert-bar-pill').getBoundingClientRect();
    const page_ = q<HTMLElement>('.insert-bar-page');
    const last = page_.lastElementChild!.getBoundingClientRect();
    const first = page_.firstElementChild!.getBoundingClientRect();
    return {
      pillLeft: pill.left,
      pillRight: pill.right,
      pageLeft: page_.getBoundingClientRect().left,
      pageRight: page_.getBoundingClientRect().right,
      firstLeft: first.left,
      lastRight: last.right,
      buttons: page_.children.length,
    };
  });

/**
 * Wait for the width fit to stop moving.
 *
 * `fitWidth` runs inside CM6's `requestMeasure`, so it lands a frame after the
 * mount or the cluster's arrival. Reading straight after samples whichever frame
 * won the race, which is how this gate first produced a different set of
 * failures on every run.
 */
async function settle(page: Page): Promise<void> {
  await page.waitForFunction(
    () =>
      new Promise<boolean>((done) => {
        const pill = document.querySelector('.insert-bar-pill') as HTMLElement;
        const a = pill.getBoundingClientRect().width;
        requestAnimationFrame(() =>
          requestAnimationFrame(() => done(pill.getBoundingClientRect().width === a && a > 0)),
        );
      }),
  );
}

// 390 is `MIN_PANEL_WIDTH` — the divider's own clamp (system/utils/geometry.rs,
// mirrored as MOBILE_WIDTH in divider.ts), so it is the narrowest pane a user
// can actually produce, not a hypothetical. 1100 is a roomy pane, where the
// remaining error was the constant 2px that the right inset accounts for.
for (const width of [1100, 560, 390]) {
  for (const cluster of [false, true]) {
    test(`the format page stays inside the pill at ${width}px${cluster ? ', beside a failed save' : ''}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await mountEditorChrome(page);
      if (cluster) await page.evaluate(() => window.__chrome.mountCluster('Failed: disk full'));
      await settle(page);
      const g = await geometry(page);

      // The premise: all eight buttons are really there, or "nothing overflows"
      // is true of nothing.
      expect(g.buttons).toBe(8);

      // The whole point. `overflow: hidden` means an overflow is invisible
      // rather than wrong-looking, so this is the assertion a bad fit fails.
      expect(g.lastRight).toBeLessThanOrEqual(g.pillRight + 0.5);
      expect(g.pageRight).toBeLessThanOrEqual(g.pillRight + 0.5);
      expect(g.firstLeft).toBeGreaterThanOrEqual(g.pillLeft - 0.5);

      // Inset by the same amount at both ends, the symmetry the fit's
      // arithmetic claims.
      const leftInset = g.pageLeft - g.pillLeft;
      const rightInset = g.pillRight - g.pageRight;
      expect(leftInset).toBeGreaterThan(0);
      expect(Math.abs(rightInset - leftInset)).toBeLessThanOrEqual(0.6);
    });
  }
}

/**
 * THE FIT HAS TO CONVERGE AT EVERY WIDTH, NOT JUST THE THREE ABOVE.
 *
 * `fitWidth` writes a width on the pill from numbers it measured in the same
 * pass, so an arithmetic error does not simply produce a wrong width — it can
 * produce a decision that flips every pass: clamp, unclamp, clamp. CM6 stops a
 * measure loop that restarts more than five times by ABANDONING it, so the bar
 * then ships a half-applied state, and that is how buttons came to be scissored
 * off inside a contiguous band of pane widths while every width this gate
 * sampled sat outside the band.
 *
 * So sweep the band instead of sampling it, and assert on the console warning
 * too: a bar that cannot settle says so there, whatever the geometry happens to
 * look like in the frame we sampled.
 */
test('the fit settles at every pane width in the band, with no measure-loop restarts', async ({
  page,
}) => {
  const warnings: string[] = [];
  page.on('console', (m) => {
    if (/Measure loop restarted/.test(m.text())) warnings.push(m.text());
  });

  // REMOUNT at each width rather than resizing one mount down through the band.
  // Resizing hides the bug: the second fit starts from a settled state at a
  // neighbouring width, where the stale measurement and the cached add-back
  // happen to agree. What the user does — open a document in a pane that is
  // already this wide — is a fresh mount, and that is where it flips.
  const clipped: string[] = [];
  for (let width = 500; width >= 396; width -= 8) {
    await page.setViewportSize({ width, height: 800 });
    await mountEditorChrome(page);
    await page.evaluate(() => window.__chrome.mountCluster('Failed: disk full'));
    await settle(page);
    const g = await geometry(page);
    if (g.pageRight > g.pillRight + 0.5 || g.lastRight > g.pillRight + 0.5) {
      clipped.push(
        `${width}px: page overhangs by ${(g.pageRight - g.pillRight).toFixed(1)}, ` +
          `last button by ${(g.lastRight - g.pillRight).toFixed(1)}`,
      );
    }
  }

  expect(clipped).toEqual([]);
  expect(warnings).toEqual([]);
});
