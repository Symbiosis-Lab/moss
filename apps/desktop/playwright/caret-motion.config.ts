/**
 * Render gates on the REAL editor: caret motion (source-colours.spec.ts and link-hit-range.spec.ts ride along: same harness) — ArrowRight/ArrowLeft/Home/End
 * and ArrowDown/ArrowUp are reversible and every step moves the drawn caret.
 * Self-contained (the harness is esbuild-bundled and served by setContent), so
 * no webServer and no MOSS_BIN. Chromium AND WebKit: the moss webview is
 * WKWebView, and caret geometry around widgets differs between engines.
 *
 *   npx playwright test --config=playwright/caret-motion.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  testMatch: /(caret-motion|source-colours|link-hit-range|block-move|format-keys|first-line-delete|expand-derived|csv-editor|picture-tools|select-all|cut)\.spec\.ts$/,
  fullyParallel: true,
  // Serial: with four workers on a CI runner, link-hit-range's right-to-left
  // pointer probe reads no hand cursor; at one worker it has always passed.
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-caret-motion',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
