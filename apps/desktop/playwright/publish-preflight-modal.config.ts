import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

/** Short-window geometry and CJK/path metrics need both shipped CSS engines. */
export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /publish-(preflight-modal-layout|pill-ring)\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-publish-preflight-modal',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
