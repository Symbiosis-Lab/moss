/**
 * NOT in the gate suite (`scripts/render-gates.sh`) — 1 of its 17 tests fails:
 * a persist-handle expected `<= 9` measures `13.33`. Check
 * the current geometry before re-baselining the number.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";

/**
 * Render gate for the preview progress surface (pill + hairline/seam + panel).
 * Self-contained: the spec injects the real style.css + tokens.css via
 * page.setContent + addStyleTag, so NO dev/vite webServer is needed.
 *
 *   npx playwright test -c playwright/preview-surface.config.ts
 *
 * Catches the layout/stacking regressions that jsdom/string unit tests cannot
 * (equal pill/panel width, seam-above-panel z-order, spine/rail alignment).
 */
export default defineConfig({
  testDir: "../tests/render-gates/preview",
  testMatch: /(preview-surface-geometry|comment-owner-control)\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  use: {
    ...devices["Desktop Chrome"],
  },
});
