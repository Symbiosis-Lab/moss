/**
 * Render gate for the editor reading measure (--moss-editor-measure) and its
 * derived inset. Self-contained: the spec injects the real tokens.css +
 * editor-tokens.css + editor.css via page.setContent + addStyleTag, so NO
 * dev/vite webServer is needed.
 *
 *   npx playwright test -c playwright/editor-measure.config.ts
 *
 * Runs in WebKit (the real moss webview is WKWebKit) AND Chromium. Catches what
 * jsdom cannot: max()/calc() resolution against three different containing
 * blocks, and the resulting painted column geometry.
 *
 * Test-artifact policy: outputDir inside the repo under target/test-tmp/ (gitignored).
 */
import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "../tests/render-gates/editor",
  testMatch: /editor-measure\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-editor-measure",
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
});
