/**
 * Render gate for the script that puts an article into a network's editor
 * (`../../crates/moss-desktop/src/plugins/runtime/browser/fill/fill_editor.js`). No server: the
 * editor is set into the page and the script read off disk. WebKit is the
 * engine the panel runs; chromium is the one Linux CI has.
 *
 *   npx playwright test -c playwright/fill-editor.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /fill-editor\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-fill-editor',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
