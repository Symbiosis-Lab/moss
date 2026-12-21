/**
 * Render gate for the titlebar's ＋▾ create menu — see
 * tests/render-gates/editor/create-menu.spec.ts for why its placement and
 * its dismissal paths need an engine rather than jsdom.
 *
 * Both engines: WebKit is what the real moss webview runs, and a fixed-
 * position box pinned by `right:` against a resized viewport is exactly the
 * kind of thing the two can disagree about.
 *
 * Test-artifact policy: outputDir inside the repo under target/test-tmp/ (gitignored).
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  testMatch: /(?:^|\/)(create-menu|editor-grammar)\.spec\.ts$/,
  fullyParallel: true,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-create-menu',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
