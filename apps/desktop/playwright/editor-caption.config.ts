/**
 * Render gate for the editor webview's own Windows caption.
 *
 * Same reasons as main-shell-caption.config.ts: no server (the spec inlines
 * the real stylesheets off disk and lifts the real markup out of
 * editor.html), both engines (moss's app webviews are WebKit; the CSS is
 * authored in chromium).
 *
 *   npx playwright test -c playwright/editor-caption.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  testMatch: /editor-caption\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-editor-caption',
  use: {
    viewport: { width: 1280, height: 200 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
