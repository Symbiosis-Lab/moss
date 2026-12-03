/**
 * Render gate for the nested-site threshold screen.
 *
 * Two claims only an engine can check: the screen fits a 520px window in
 * every locale (text metrics are per-engine and per-locale; jsdom reports zero
 * for every rect), and the first card is what actually holds focus, so Return
 * commits it.
 *
 * Serves a vite harness that mounts the REAL ThresholdScreenSurface over the
 * REAL app stylesheet — no site build, no binary. Its own port (5306),
 * started fresh every run, `--strictPort` so a collision with another
 * checkout's server is an error rather than a silent hop.
 *
 * Both engines: moss's app webviews are WebKit; chromium is the second
 * opinion.
 *
 *   npx playwright test -c playwright/threshold-screen.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

// Configs live in playwright/; repo root is one level up. ESM-safe (the
// package is "type": "module", so __dirname is unavailable here).
const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /threshold-screen\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-threshold-screen',
  use: {
    baseURL: 'http://localhost:5306',
    // The waiting screen's existing gate width.
    viewport: { width: 520, height: 720 },
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
  webServer: {
    command:
      'npx vite --config playwright/vite.threshold-harness.config.ts --port 5306 --strictPort',
    cwd: repoRoot,
    port: 5306,
    reuseExistingServer: false,
    timeout: 60000,
  },
});
