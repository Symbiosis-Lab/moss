/**
 * Gate for what a publish does with the newsletter on: the composer opens for
 * a page the site shows and stays shut for a draft
 * (`tests/render-gates/app/email-arming.spec.ts`). No server: the spec bundles
 * the harness with esbuild, as `channel-lamp` does.
 *
 *   npx playwright test -c playwright/email-arming.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /email-arming\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-email-arming',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
