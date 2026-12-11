/**
 * Two-box overflow regression guard for the frontmatter chip-bar.
 *
 * Promoting a chip wider than the available track must not push the unified "+" / "+N"
 * more-menu button off the right edge of the .chip-bar, where `overflow:hidden` would
 * clip it and make the more menu unreachable.
 *
 * The layout is two boxes: chips live in a clipping `.chip-track`
 * (flex:1 1 auto; min-width:0; overflow:hidden); the `.chip-unified-btn` is a
 * SEPARATE sibling box (flex:0 0 auto). The flexbox engine resolves the
 * button's intrinsic width FIRST and gives the rest to the track, so chip
 * content — however wide — can never push the button out of the bar.
 *
 * That guarantee is a CSS layout property. jsdom has no layout/flex engine, so
 * the unit test (chip-bar.test.ts) can only assert the DOM *structure* (button
 * is a sibling of the track, chips are inside it) and the JS demotion *policy*.
 * This test runs in a REAL browser (Chromium + WebKit — moss ships on WKWebView)
 * against the production editor.css and the exact two-box DOM ChipBar builds,
 * and asserts the actual geometry: at every width — including a track narrower
 * than the single widest chip — the button's right edge stays within the bar.
 *
 * Harness: playwright/fixtures/chip-bar-overflow/live-css.html (loads real editor.css)
 * Config:  playwright/chip-bar.config.ts  (Chromium + WebKit)
 * Run via: pnpm run test:chip-bar-layout
 */
import { test, expect } from '../../support/browser-test';

const URL = '/playwright/fixtures/chip-bar-overflow/live-css.html';

// Widths sweep from comfortable down to narrower than the widest single chip,
// forcing the pathological "one chip wider than the whole track" condition.
const HOST_WIDTHS = [600, 360, 220, 120];

test('the more-menu button stays inside the bar at every width (two-box layout)', async ({ page }) => {
  await page.goto(URL);
  await page.waitForSelector('.chip-bar .chip-unified-btn');

  for (const w of HOST_WIDTHS) {
    await page.evaluate((width) => {
      (document.getElementById('host') as HTMLElement).style.width = width + 'px';
    }, w);

    const m = await page.evaluate(() => {
      const bar = document.querySelector('.chip-bar') as HTMLElement;
      const track = document.querySelector('.chip-track') as HTMLElement;
      const btn = document.querySelector('.chip-unified-btn') as HTMLElement;
      const barR = bar.getBoundingClientRect();
      const trackR = track.getBoundingClientRect();
      const btnR = btn.getBoundingClientRect();
      return {
        barRight: barR.right,
        trackRight: trackR.right,
        btnLeft: btnR.left,
        btnRight: btnR.right,
        btnWidth: btnR.width,
      };
    });

    // (a) The load-bearing invariant: the button's right edge never crosses the
    // bar's right edge. This is the assertion jsdom cannot make — it is the CSS
    // flexbox guarantee that makes the bug class impossible.
    expect(m.btnRight, `btn right within bar at width ${w}`).toBeLessThanOrEqual(m.barRight + 0.5);

    // (b) The button is rendered (real width) and lives in its own box at/after
    // the track's right edge — it is never inside the clipping track.
    expect(m.btnWidth, `btn rendered at width ${w}`).toBeGreaterThan(0);
    expect(m.btnLeft, `btn past track at width ${w}`).toBeGreaterThanOrEqual(m.trackRight - 0.5);
  }
});
