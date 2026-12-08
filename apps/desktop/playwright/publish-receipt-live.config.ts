/**
 * Render gate for the publish receipt's Live row / state mark
 * (`app/workflows/deploy/publish-receipt.ts`).
 *
 *   - NO SERVER AT ALL, same reasoning as `channel-lamp`/`domain-row`: the
 *     spec bundles the harness to an IIFE with esbuild and inlines the
 *     stylesheets off disk, so a worktree sibling's own vite server can
 *     never make this gate go green while proving nothing.
 *   - BOTH ENGINES: moss's own windows are WebKit (WKWebView / WebKitGTK);
 *     chromium is where the CSS is authored.
 *   - NO forced `reducedMotion: 'reduce'` (unlike channel-lamp/domain-row) —
 *     this gate's whole subject is the pending ring's spin and the
 *     checking→live transition, both gated on `prefers-reduced-motion:
 *     no-preference`; the one test that cares about the reduced-motion side
 *     emulates it itself, mid-test.
 *
 *   npx playwright test -c playwright/publish-receipt-live.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /publish-receipt-live\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-publish-receipt-live',
  use: {
    viewport: { width: 600, height: 500 },
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
