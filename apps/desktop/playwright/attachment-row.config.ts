/**
 * Playwright config for the attachment-row geometry gate.
 *
 * Served like `settings-rail.config.ts`, for the same two reasons:
 *
 *   - NO SERVER AT ALL. The spec bundles its harness to an IIFE with esbuild
 *     and inlines the stylesheets off disk. Several worktrees run on this box
 *     at once, and a gate that attaches to another checkout's vite server goes
 *     green while proving nothing.
 *   - BOTH ENGINES. moss's app webviews are WebKit; the CSS is authored in
 *     Chromium, and a rule that holds in only one of them is about to break.
 *
 *   npx playwright test -c playwright/attachment-row.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /attachment-row-geometry\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-attachment-row',
  use: {
    viewport: { width: 900, height: 620 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
