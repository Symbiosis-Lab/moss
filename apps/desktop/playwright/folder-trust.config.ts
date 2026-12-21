/**
 * Render gate for the folder-trust dialog and the "Plugins off" chip
 * (`app/workflows/folder-trust/`). No server: the spec bundles the
 * harness to an IIFE with the Tauri IPC stubbed and inlines the stylesheets.
 * Both engines, because the app webviews are WebKit.
 *
 *   npx playwright test -c playwright/folder-trust.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /folder-trust\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-folder-trust',
  use: {
    viewport: { width: 900, height: 700 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
