import { test, expect } from "../../support/browser-test";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));

/**
 * RENDER GATE: mobile device-preview frame must clear the floating titlebar.
 *
 * Invariant: in mobile-preview mode the phone frame leaves the designed gap below the
 * floating titlebar. `.moss-titlebar` is `position:absolute; top:0; height:48px` — out
 * of flow, so `.moss-preview-container` (flex:1) fills the FULL window height *behind*
 * it, and the frame's `top:50%` centering intrudes into the 48px band for any window
 * shorter than ~940px. The fix is a `--moss-safe-center-y` token (vertical sibling of
 * `--moss-safe-center-x`).
 *
 * Why this is a RENDER test and not jsdom: jsdom has no layout engine, so it
 * cannot compute that `top:50%` of the container resolves behind the titlebar.
 * Only a real render at a real viewport height exposes the overlap. The matrix
 * of heights below also documents the height-dependence (the bug hides on tall
 * windows — which is why it doesn't reproduce on a maximized dev instance).
 *
 *   npx playwright test -c playwright/mobile-titlebar-clearance.config.ts
 *
 * Runs in CI via `pnpm run test:render-gates`; also worth running by hand on
 * any change to the mobile-mode preview centering or the titlebar layout.
 */

const ROOT = resolve(HERE, "../../.."); // -> moss repo root
const tokensCss = readFileSync(resolve(ROOT, "node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"), "utf8");
const appCss = readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), "utf8").replace(
  /@import\s+['"][^'"]*tokens\.css['"];/,
  "",
);

const TITLEBAR_HEIGHT = 48; // --moss-titlebar-height
// The fix yields an exact 8px gap when max-height is active; 6 = 8 − 2px of
// subpixel/rounding slack, so we still require real breathing room.
const MIN_GAP = 6;

// Faithful app-shell skeleton: flex column, absolute titlebar (out of flow),
// flex:1 preview container in mobile-mode holding the phone frame + overlay.
const FIXTURE = `<!doctype html><html><head><meta charset="utf-8">
<style>html,body{height:100%;margin:0}</style>
</head><body>
  <div class="moss-app">
    <div class="moss-titlebar moss-glass-surface" id="moss-titlebar"></div>
    <div class="moss-preview-container mobile-mode" id="moss-preview-container">
      <iframe id="moss-preview-iframe" title=""></iframe>
      <div id="moss-preview-overlay" class="moss-preview-overlay visible"></div>
      <div id="moss-fake-scrollbar" class="moss-fsb-active" style="display:block"><div id="moss-fake-scrollbar-thumb"></div></div>
    </div>
  </div>
</body></html>`;

// Window heights that real users hit. Only the tallest currently clears the
// titlebar pre-fix — that asymmetry IS the "doesn't reproduce in dev" report.
const HEIGHTS = [680, 760, 850, 920, 1000];

for (const h of HEIGHTS) {
  test(`mobile phone frame clears the titlebar at ${h}px window height`, async ({ page }) => {
    await page.setViewportSize({ width: 1200, height: h });
    await page.setContent(FIXTURE);
    await page.addStyleTag({ content: tokensCss });
    await page.addStyleTag({ content: appCss });
    await page.addStyleTag({
      content: "*,*::before,*::after{transition:none!important;animation:none!important}",
    });

    const m = await page.evaluate(() => {
      const tb = document.getElementById("moss-titlebar")!.getBoundingClientRect();
      const frame = document.getElementById("moss-preview-iframe")!.getBoundingClientRect();
      const overlay = document.getElementById("moss-preview-overlay")!.getBoundingClientRect();
      const scrollbar = document.getElementById("moss-fake-scrollbar")!.getBoundingClientRect();
      return {
        titlebarBottom: tb.bottom,
        frameTop: frame.top,
        overlayTop: overlay.top,
        scrollbarTop: scrollbar.top,
      };
    });

    expect(m.titlebarBottom).toBeCloseTo(TITLEBAR_HEIGHT, 0);
    // The phone frame's top edge must sit at least MIN_GAP below the titlebar.
    expect(
      m.frameTop,
      `phone frame top (${m.frameTop}px) must clear titlebar bottom (${m.titlebarBottom}px) + ${MIN_GAP}px at ${h}px window`,
    ).toBeGreaterThanOrEqual(m.titlebarBottom + MIN_GAP);
    // The progress/welcome overlay uses the same centering rule — it must clear too.
    expect(
      m.overlayTop,
      `overlay top (${m.overlayTop}px) must clear titlebar bottom (${m.titlebarBottom}px) + ${MIN_GAP}px at ${h}px window`,
    ).toBeGreaterThanOrEqual(m.titlebarBottom + MIN_GAP);
    // The fake scrollbar must START at/below the titlebar bottom (never extend
    // up into the translucent glass and cover it). A mobile-mode override that
    // pulled it to `top: 2px` covered the titlebar — same false "titlebar not
    // painted over the iframe" premise as the frame bug.
    expect(
      m.scrollbarTop,
      `fake scrollbar top (${m.scrollbarTop}px) must not extend above titlebar bottom (${m.titlebarBottom}px) at ${h}px window`,
    ).toBeGreaterThanOrEqual(m.titlebarBottom - 0.5);
  });
}
