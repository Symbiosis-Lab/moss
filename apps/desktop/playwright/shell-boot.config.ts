/**
 * Render gate: the whole desktop shell, booted from the shipped `main.ts` and
 * `index.html` with only the Tauri IPC replaced, in both engines.
 *
 * What it asserts that the shell's jsdom suite cannot: the corner pencil is
 * not drawn beside the open editor; the edit button and the address pill keep
 * clear of each other; and under a waiting screen a background toast waits while
 * the answer to the person's own action is drawn at once, on top of that screen.
 *
 * Self-contained: no MOSS_BIN, no site build, no webServer.
 *
 *   npx playwright test -c playwright/shell-boot.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /shell-boot\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-shell-boot',
  use: { viewport: { width: 1200, height: 800 }, reducedMotion: 'reduce' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1200, height: 800 } } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], viewport: { width: 1200, height: 800 } } },
  ],
});
