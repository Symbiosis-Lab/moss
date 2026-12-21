/**
 * Render gate for the tooltip/toast/progress-panel layering fix.
 *
 * Same no-server IIFE approach as channel-lamp/domain-row: the spec bundles
 * the harness to an IIFE with esbuild and inlines the branch's real
 * stylesheets off disk — no dev server, immune to another checkout's vite
 * server going green while proving nothing. Both engines: moss's app
 * webviews are WebKit (WKWebView / WebKitGTK); chromium is where the CSS is
 * authored.
 *
 *   npx playwright test -c playwright/tooltip-layer-occlusion.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /tooltip-layer-occlusion\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-tooltip-layer-occlusion',
  use: {
    viewport: { width: 700, height: 500 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
