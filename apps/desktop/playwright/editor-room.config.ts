/**
 * Playwright config for the editor-room gate: the room below a file's last
 * line, given only while the file overflows the editor.
 *
 * Its own narrow config, as media-density's: `editor.config.ts` is not in
 * `scripts/render-gates.sh`, so a spec parked there would never run.
 *
 * Both engines: the regression this pins is WebKit's scrollbar narrowing the
 * reading measure on a note that fits.
 *
 * Spec: tests/render-gates/editor/editor-room.spec.ts.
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
  testMatch: /editor-room\.spec\.ts$/,
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-editor-room',
  use: {
    baseURL: 'http://localhost:5212',
    trace: 'retain-on-failure',
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
  webServer: {
    command: 'npx vite --config playwright/vite.test-harness.config.ts',
    cwd: repoRoot,
    env: { MOSS_HARNESS_PORT: '5212' },
    port: 5212,
    // Always start our own server on our own port: reusing an existing one
    // means reusing another checkout's server on this port, silently.
    reuseExistingServer: false,
  },
});
