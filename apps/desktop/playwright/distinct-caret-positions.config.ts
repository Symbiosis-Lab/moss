/**
 * Render gate: every caret position inside a link, task, inline picture and
 * comment resolves to its own horizontal coordinate. Self-contained (the real
 * CmEditor is esbuild-bundled and served by setContent), no webServer.
 *
 *   npx playwright test --config=playwright/distinct-caret-positions.config.ts
 *
 * Runs in WebKit AND Chromium — same reasoning as
 * caret-invariant-layout.config.ts.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  testMatch: /distinct-caret-positions\.spec\.ts$/,
  fullyParallel: true,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-distinct-caret-positions',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
