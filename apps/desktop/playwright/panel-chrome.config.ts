/**
 * Render gate for the browser panel's toolbar: the address keeps its
 * registrable end, and the identity stays centred and clear of the traffic
 * lights. No server; the spec bundles the shipped toolbar module and inlines
 * the real stylesheets. Both engines (the app's webviews are WebKit).
 *
 *   npx playwright test -c playwright/panel-chrome.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /panel-chrome\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-panel-chrome',
  use: {
    viewport: { width: 900, height: 120 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
