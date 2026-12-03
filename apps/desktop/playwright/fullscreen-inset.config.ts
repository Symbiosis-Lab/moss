/**
 * Render gate for the consolidated traffic-light inset (--moss-traffic-light-inset)
 * and its fullscreen collapse. Self-contained: the spec injects the real
 * tokens.css + style.css + editor.css + file-tree.css + email-composer.css via
 * page.setContent + addStyleTag, so NO dev/vite webServer is needed.
 *
 *   npx playwright test -c playwright/fullscreen-inset.config.ts
 *
 * Runs in WebKit (the real moss webview is WKWebKit) AND Chromium. Catches what
 * jsdom cannot: var()/custom-property resolution + computed geometry across the
 * shell and editor surfaces, and the composer-in-a-sibling-subtree blocker.
 *
 * Test-artifact policy: outputDir inside the repo under target/test-tmp/ (gitignored).
 */
import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "../tests/render-gates/editor",
  testMatch: /fullscreen-inset\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-fullscreen-inset",
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
});
