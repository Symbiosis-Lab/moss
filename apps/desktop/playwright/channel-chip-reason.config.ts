/**
 * Render gate for a channel chip that cannot take the page: the shipped
 * PublicationManager, bundled with esbuild, no server; both engines.
 *
 *   npx playwright test -c playwright/channel-chip-reason.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /channel-chip-reason\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-channel-chip-reason',
  use: { viewport: { width: 600, height: 400 }, reducedMotion: 'reduce' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
