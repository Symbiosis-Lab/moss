/**
 * Render gate: a hung construct's reserved gutter is a fixed, font-stable
 * width at narrow and wide panel widths and in CJK, and the selection
 * rectangle over a hung line survives a scroll. Self-contained
 * (page.setContent + inline <style>), no webServer.
 *
 *   npx playwright test --config=playwright/hung-markers.config.ts
 *
 * Runs in WebKit AND Chromium — same reasoning as caret-invariant-layout.config.ts.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  testMatch: /(hung-markers|list-hang|block-pick|margin-tiles)\.spec\.ts$/,
  fullyParallel: true,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-hung-markers',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
