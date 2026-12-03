/**
 * Render gate: the starter picker's wash shows pigment through the middle of a leg between two real starter
 * posters, not a nearly clear canvas that reads as a fade. Runs the shipped StarterFrame, driver and
 * watercolour engine against the app's stylesheet; the spec serves the page and the posters itself.
 *
 *   npx playwright test -c playwright/starter-wash-pigment.config.ts
 *
 * WebKit is the app's engine; Chromium is what Linux CI runs.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/preview',
  testMatch: /starter-wash-pigment\.spec\.ts$/,
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  reporter: 'list',
  // CI traced a 1500ms wash at 28s wall time (18.9s to first frame); budget for software rendering and readback stalls.
  timeout: 180_000,
  outputDir: '../../../target/test-tmp/playwright-starter-wash-pigment',
  use: { trace: { mode: 'retain-on-failure', screenshots: false, snapshots: true, sources: true } },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
