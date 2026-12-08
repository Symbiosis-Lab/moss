/**
 * The editor harness (`test-harness.html`, mock bindings) for the specs no
 * other config runs. Every other spec in this folder has a config of its own,
 * often with a fixture this Vite server (rooted at `app/editor/`)
 * does not serve, so the selection is a list, not the folder.
 * `render-gates.sh --check` fails a spec there that no config, or two, select.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

// Configs live in playwright/; repo root is one level up. ESM-safe (the
// package is "type": "module", so __dirname is unavailable here).
const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  testMatch: /\/(chips|darkmode|layout|nav|smoke|toolbar|tree-editor-drop)\.spec\.ts$/,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  workers: process.env.CI ? 1 : undefined,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-editor',
  use: {
    baseURL: 'http://localhost:5205',
    trace: 'retain-on-failure',
  },
  projects: [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'] },
    },
  ],
  webServer: {
    command: 'npx vite --config playwright/vite.test-harness.config.ts',
    cwd: repoRoot,
    env: { MOSS_HARNESS_PORT: '5205' },
    port: 5205,
    reuseExistingServer: false,
  },
});
