import { defineConfig, devices } from "@playwright/test";

/**
 * Render gate for the floating chrome's backdrop-driven appearance.
 * Self-contained: the spec injects the real tokens.css + style.css via
 * page.setContent + addStyleTag, sets data-chrome-theme by hand, and asserts
 * computed colors. WebKit is the engine that matters (mirrors WKWebView).
 *
 *   npx playwright test -c playwright/chrome-backdrop.config.ts
 */
export default defineConfig({
  testDir: "../tests/render-gates/preview",
  testMatch: /chrome-backdrop\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-chrome-backdrop",
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
});
