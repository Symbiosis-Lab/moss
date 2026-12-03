/**
 * Render gates for the breathing drop: the drop moss draws over the browser
 * panel's page while it closes or hands the panel on (`panel_drop.js`) and the
 * editor while it closes (`app/editor/closing-drop.ts`). No server:
 * the specs inline what they load, so they can never attach to another
 * checkout's server. Both engines.
 *
 *   npx playwright test -c playwright/signin-countdown.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /(signin-countdown|editor-closing)\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-signin-countdown',
  use: {
    viewport: { width: 1000, height: 700 },
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
