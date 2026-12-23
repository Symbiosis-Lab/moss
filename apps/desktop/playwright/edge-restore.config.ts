import { defineConfig, devices } from "@playwright/test";

/**
 * Render gate: the collapsed-pane edge affordance.
 *
 * What this tests that jsdom cannot: the affordance paints NOTHING at rest and
 * everything on hover, so its entire contract is computed style — opacity 0 at
 * rest and 1 after hover plus the 150ms dwell, the `--moss-color-muted` fill
 * that has to clear 3:1 over the user's own site, a strip that never grows
 * mid-approach, and a reduced-motion block that drops the fade while KEEPING
 * the dwell. jsdom implements no cascade at all.
 *
 * Both engines, on purpose: moss's app webviews are WebKit (WKWebView /
 * WebKitGTK) and chromium ships nowhere, but the two disagree often enough on
 * transition shorthand resolution and pseudo-element computed styles that a
 * one-engine gate would prove half of it.
 *
 * Self-contained: no MOSS_BIN, no site build, no webServer — the branch's real
 * stylesheets are injected into `page.setContent`.
 *
 *   npx playwright test -c playwright/edge-restore.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
export default defineConfig({
  testDir: "../tests/render-gates/app",
  testMatch: /edge-restore\.spec\.ts$/,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-edge-restore",
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
});
