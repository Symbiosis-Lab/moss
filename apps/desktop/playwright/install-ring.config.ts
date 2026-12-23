/**
 * Render gate for the plugin tile's install ring
 * (`node_modules/@symbiosis-lab/moss-ui/src/ui/components/install-ring.ts`).
 *
 * Served the way `channel-lamp` and `domain-row` are, and for the same two
 * reasons:
 *
 *   - NO SERVER AT ALL. The spec bundles the harness to an IIFE with esbuild
 *     and inlines the stylesheets off disk. Several worktrees run on this box
 *     at once, and a gate that attaches to another checkout's vite server goes
 *     green while proving nothing; listening on no port is immune to that, and
 *     a second faster besides.
 *   - BOTH ENGINES. moss's app webviews are WebKit (WKWebView / WebKitGTK);
 *     chromium ships nowhere, but it is where the CSS is authored, and a rule
 *     that holds in only one of them is a rule that is about to break. It
 *     matters more here than usual: the whole reason `d` is rewritten from JS
 *     is that CSS `d: path()` is unshipped in stable Safari, so a regression
 *     back to a CSS morph would animate in chromium and jump-cut in the app.
 *
 * Reduced motion is deliberately NOT emulated. Its sibling configs set it
 * because they photograph static states; this gate measures the frames
 * BETWEEN two states, and under `reduce` the ring draws end poses directly —
 * there would be nothing left to measure.
 *
 *   npx playwright test -c playwright/install-ring.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /install-ring\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-install-ring',
  use: {
    viewport: { width: 600, height: 400 },
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
