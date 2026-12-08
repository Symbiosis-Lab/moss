/**
 * Render gate for the scripts that watch a filled draft's page
 * (`watch_page.js`, and the `watch` and `load` steps of `fill_editor.js`, in
 * `../../crates/moss-desktop/src/plugins/runtime/browser`). WebKit is the engine the panel runs.
 *
 *   npx playwright test -c playwright/publish-watch.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /publish-(watch|load)\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-publish-watch',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
