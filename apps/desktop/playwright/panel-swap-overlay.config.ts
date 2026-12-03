import { defineConfig, devices } from "@playwright/test";

/**
 * Render gate for the runPanelSwap overlay.
 *
 * What this tests that jsdom cannot:
 *  1. Overlay covers the action-panel band (right edge of band, not the
 *     main preview column) with the correct geometry.
 *  2. Overlay does NOT cover the titlebar layer
 *     (z-index < --z-toast = 200).
 *  3. Overlay has pointer-events:none so titlebar buttons remain hittable.
 *  4. After the swap completes, the overlay is fully removed (no stuck element).
 *
 * Self-contained: no dev server required. The spec injects a minimal HTML
 * fixture that replays the overlay's DOM/CSS contract.
 *
 *   npx playwright test -c playwright/panel-swap-overlay.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`. Also worth running by
 * hand on any change to runPanelSwap / the overlay CSS in divider.ts.
 */
export default defineConfig({
  testDir: "../tests/render-gates/app",
  testMatch: /panel-swap-overlay\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  use: {
    ...devices["Desktop Chrome"],
  },
});
