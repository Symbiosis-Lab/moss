/**
 * Render gate for the nav-pill hairline-hover invariant: whenever the hairline fill is visible, the seam hover/focus
 * target must be visible too and must reveal non-empty text.
 *
 * Served the same way `channel-lamp` is, and for the same two reasons:
 *
 *   - NO SERVER AT ALL. The spec bundles the harness to an IIFE with esbuild
 *     and inlines the stylesheets off disk. A gate that attaches to another checkout's vite server goes
 *     green while proving nothing; listening on no port is immune to that.
 *   - BOTH ENGINES. moss's app webviews are WebKit (WKWebView / WebKitGTK);
 *     chromium ships nowhere, but it is where the CSS is authored, and a rule
 *     that holds in only one of them is a rule that is about to break.
 *
 *   npx playwright test -c playwright/hairline-hover.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/preview',
  testMatch: /hairline-hover\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-hairline-hover',
  use: {
    viewport: { width: 600, height: 400 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
