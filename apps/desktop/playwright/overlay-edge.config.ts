/**
 * Render gate for floating boxes at the window edge: the shipped
 * PublicationManager and overlays, bundled with esbuild, no server; both engines.
 *
 *   npx playwright test -c playwright/overlay-edge.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /overlay-edge\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-overlay-edge',
  use: { viewport: { width: 600, height: 400 }, reducedMotion: 'reduce' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
