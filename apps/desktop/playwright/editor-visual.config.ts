import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

// Configs live in playwright/; repo root is one level up. ESM-safe (the
// package is "type": "module", so __dirname is unavailable here).
const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');

// Drives the real editor test-harness (full markdown stack) to assert the
// shortcode block rendering is glitch-free. The harness is served by
// playwright/vite.test-harness.config.ts, this gate's own port below so it
// never collides with another gate or another worktree's dev server.
export default defineConfig({
  testDir: '../tests/render-gates/editor-visual',
  // comment-screenshots.spec.ts is a capture script, not a gate: it contains
  // zero `expect()` calls and exists to write PNGs for a PR description. It
  // therefore cannot fail, and running it in CI would burn a browser session
  // to produce artifacts nobody collects. Run it by hand when you need the
  // images: npx playwright test -c playwright/editor-visual.config.ts \
  //   tests/render-gates/editor-visual/comment-screenshots.spec.ts
  testIgnore: /comment-screenshots\.spec\.ts$/,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  workers: process.env.CI ? 1 : undefined,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-editor-visual',
  use: {
    baseURL: 'http://localhost:5203',
    trace: 'retain-on-failure',
  },
  projects: [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'] },
    },
    // The desktop editor runs in WebKit, and which srcset candidate loads is
    // the engine's choice.
    {
      name: 'webkit',
      use: { ...devices['Desktop Safari'] },
      testMatch: /(image-rung-choice|near-name-row|hero-reference-hit|hold|comment-moderation|reveal-position)\.spec\.ts$/,
    },
  ],
  webServer: {
    command: 'npx vite --config playwright/vite.test-harness.config.ts',
    cwd: repoRoot,
    env: { MOSS_HARNESS_PORT: '5203' },
    port: 5203,
    // Always start our own server on our own port: reusing an existing one
    // means reusing another checkout's server on this port, silently.
    reuseExistingServer: false,
  },
});
