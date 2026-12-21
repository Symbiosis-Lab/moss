/**
 * Playwright config for the Versions-mode chrome-reuse render gate.
 *
 * Its own config, narrowly `testMatch`ed — the shape `file-tree.config.ts`
 * and `media-density.config.ts` already use, rather than a spec added to
 * `editor.config.ts` (deliberately NOT in the suite; see its own header).
 *
 * Both engines: the claims under test include font-metric-dependent text
 * width (the root breadcrumb label's crossfade) and real CSS transitions
 * (opacity fades, a chevron rotation), which is exactly what differs between
 * WebKit and Chromium — and WebKit is what the real moss webview runs.
 * `reducedMotion` is deliberately left at its default ("no-preference"): the
 * whole subject here is real animation settling to the right end state, not
 * the reduced-motion jump-cut, so it is checked on painted state: computed
 * opacity, visibility, transform or pixels, never bounding rects alone.
 *
 * Spec: tests/render-gates/editor/versions-mode.spec.ts
 *
 *   npx playwright test -c playwright/versions-mode.config.ts
 *
 * Test-artifact policy: outputDir inside the repo under target/test-tmp/
 * (gitignored); screenshots land in target/test-tmp/versions-mode/.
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
  testMatch: /versions-mode\.spec\.ts$/,
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-versions-mode',
  use: {
    baseURL: 'http://localhost:5201',
    trace: 'retain-on-failure',
    viewport: { width: 900, height: 640 },
    // The detail-screen gate asserts an absolute wall-clock string
    // ("Sep 16, 05:05") against a fixture published at a fixed UTC instant.
    // formatDate() (node_modules/@symbiosis-lab/moss-ui/src/ui/i18n/index.ts) deliberately renders in the
    // runtime's local zone — correct for a real user — so the assertion is
    // only meaningful pinned to the zone it was written against: EDT
    // turns 09:05Z into the expected 05:05.
    timezoneId: 'America/New_York',
  },
  projects: [
    // `devices['Desktop Chrome'/'Desktop Safari']` each carry their own
    // 1280x720 viewport, which SPREADS OVER (not under) the top-level
    // `use.viewport` above — silently widening the real viewport past 900px,
    // where `--ft-tl` (traffic-light-inset) resolves differently. Pin it
    // back explicitly in both projects.
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 900, height: 640 } } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], viewport: { width: 900, height: 640 } } },
  ],
  webServer: {
    command: 'npx vite --config playwright/vite.test-harness.config.ts',
    cwd: repoRoot,
    env: { MOSS_HARNESS_PORT: '5201' },
    port: 5201,
    // Always start our own server on our own port: reusing an existing one
    // means reusing another checkout's server on this port, silently.
    reuseExistingServer: false,
  },
});
