/**
 * Render gates for the composer in the harness page (vite.composer-harness.config.ts):
 * leaving subscribers out of one send (the TO menu, the checklist level and the
 * confirm step), and a publish's composer showing the published text. Both
 * engines; the harness stubs every command, so nothing is sent.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  testMatch: /(?:^|\/)composer-(exclusion|published-text)\.spec\.ts$/,
  fullyParallel: true,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-composer-exclusion',
  use: { baseURL: 'http://127.0.0.1:5237' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
  webServer: {
    command: 'npx vite --config playwright/vite.composer-harness.config.ts --host 127.0.0.1 --port 5237',
    cwd: repoRoot,
    url: 'http://127.0.0.1:5237/composer-harness.html',
    reuseExistingServer: false,
  },
});
