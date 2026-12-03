/**
 * Render gate: an image from another origin uploaded to WebGL through a canvas throws a SecurityError
 * unless it was requested with `crossorigin` (and the server allows it). That is what stopped the starter
 * picker's wash in the installed app's WKWebView. Self-contained: the spec starts its own
 * localhost servers, no webServer.
 *
 *   npx playwright test --config=playwright/wash-poster-taint.config.ts
 *
 * Runs in WebKit AND Chromium: the app's webview is WKWebView and the error text differs per engine.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/preview',
  testMatch: /wash-poster-taint\.spec\.ts$/,
  fullyParallel: true,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-wash-poster-taint',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
