/**
 * Playwright config for the fence-body media-density gate.
 *
 * Its own config, narrowly `testMatch`ed, rather than a spec added to
 * `editor.config.ts` — that config selects the whole editor folder, fails 22 of
 * its 60 tests for reasons documented in its own header, and is deliberately
 * NOT in `scripts/render-gates.sh`. A spec parked there would never run. The
 * narrow-config shape is what `chip-bar` and `file-tree` already do, and both
 * of those ARE in the suite.
 *
 * Both engines: moss ships on WKWebView, and the claim under test is a line-box
 * height, which is font metrics — the one thing that reliably differs between
 * WebKit and Chromium.
 *
 * Spec: tests/render-gates/editor/media-density.spec.ts — a `:::` fence body's
 * image keeps its source line, one line tall, with a small picture below, and a
 * grid of them stays well short of a stack of full pictures.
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
  testMatch: /media-density\.spec\.ts$/,
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-media-density',
  use: {
    baseURL: 'http://localhost:5200',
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
    env: { MOSS_HARNESS_PORT: '5200' },
    port: 5200,
    // Always start our own server on our own port: reusing an existing one
    // means reusing another checkout's server on this port, silently.
    reuseExistingServer: false,
  },
});
