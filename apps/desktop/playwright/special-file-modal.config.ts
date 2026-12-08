/**
 * Render gate for the special-file confirm dialog
 * (`node_modules/@symbiosis-lab/moss-ui/src/ui/editor/session/special-file-modal.ts`). No server: the spec
 * bundles the harness to an IIFE with the Tauri IPC stubbed and inlines the
 * stylesheets. Both engines, because the app webviews are WebKit.
 *
 *   npx playwright test -c playwright/special-file-modal.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /special-file-modal\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-special-file-modal',
  use: {
    viewport: { width: 900, height: 700 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
