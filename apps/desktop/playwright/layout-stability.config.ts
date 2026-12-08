/**
 * The layout-stability watch (`tests/render-gates/app/harness/stability.ts`), proved on lists
 * built to break it. Both engines: the app's webviews are WebKit, and WebKit has no layout-shift
 * entries, which is why the watch samples boxes itself.
 *
 *   npx playwright test -c playwright/layout-stability.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /layout-stability\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-layout-stability',
  use: { viewport: { width: 600, height: 300 } },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
