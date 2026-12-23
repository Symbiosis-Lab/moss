/**
 * Render gate for the starter picker's poster -> live hand-off: the live page
 * must sit where the poster draws it, at any frame size. Serves the real essays
 * starter preview (the registry fixture, unzipped by the spec) from a throwaway
 * server the spec starts itself, in both engines (the app's webviews are
 * WebKit; chromium is where the CSS is authored).
 *
 *   npx playwright test -c playwright/starter-frame-layout.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/preview',
  testMatch: /starter-frame-layout\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-starter-frame-layout',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
