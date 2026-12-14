/**
 * Render gate for the settings rail — the plugins-and-themes circle and the
 * App Settings bridge (`app/settings/settings-tabs.ts`).
 *
 * Served the same way as `domain-row.config.ts`, for the same two reasons:
 *
 *   - NO SERVER AT ALL. The spec bundles the harness to an IIFE with esbuild
 *     and inlines the stylesheets off disk. A gate that attaches to another checkout's vite server goes
 *     green while proving nothing; listening on no port is immune and faster.
 *   - BOTH ENGINES. moss's app webviews are WebKit; chromium is where the CSS
 *     is authored, and a rule that holds in only one of them is about to break.
 *
 *   npx playwright test -c playwright/settings-rail.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /(settings-rail|settings-width|deployment-states|search-ai-tab|subscribers-reply-to|newsletter-service)\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-settings-rail',
  use: {
    viewport: { width: 900, height: 620 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
