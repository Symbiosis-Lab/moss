/**
 * Render gate for the main shell's own Windows caption.
 *
 * Same reasons as launcher-settings-geometry.config.ts: no server (the spec
 * bundles the shipped caption wiring in utils/fullscreen-class.ts with esbuild, Tauri IPC stubbed at
 * the boundary, and inlines the real stylesheets off disk), both engines
 * (moss's app webviews are WebKit; the CSS is authored in chromium).
 *
 *   npx playwright test -c playwright/main-shell-caption.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /main-shell-caption\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-main-shell-caption',
  use: {
    viewport: { width: 1280, height: 200 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
