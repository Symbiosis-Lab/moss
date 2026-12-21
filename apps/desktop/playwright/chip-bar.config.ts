/**
 * Playwright config for chip-bar LAYOUT guards that jsdom cannot verify
 * (real flexbox / line-box geometry). Runs in BOTH Chromium and WebKit against
 * a static HTTP server rooted at the worktree root; WebKit is included because
 * moss ships on WKWebView. Each spec loads the production editor.css.
 *
 * Specs:
 *  - chip-bar-asset-center.spec.ts — the 28px asset thumbnail is an inline-level
 *    box (`.chip-bar-asset`) with default `vertical-align: baseline` inside the
 *    `.chip-value` (inline-block) line box, so the inherited `line-height: 20px`
 *    reserves descender space and pushes it ~3.5px above the chip's center.
 *    Harness: playwright/fixtures/chip-bar-asset/live-css.html
 *  - chip-bar-overflow.spec.ts — the two-box layout invariant: the unified
 *    "+"/"+N" more-menu button (flex:0 0 auto, own box) can never be pushed off
 *    the bar by a chip wider than the clipping `.chip-track` .
 *    Harness: playwright/fixtures/chip-bar-overflow/live-css.html
 *
 * Run via: pnpm run test:chip-bar-layout
 * Test-artifact policy: outputDir inside repo under target/test-tmp/ (gitignored).
 */
import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";

// Configs live in playwright/; repo root is one level up. ESM-safe (the
// package is "type": "module", so __dirname is unavailable here).
const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");

export default defineConfig({
  testDir: "../tests/render-gates/editor",
  testMatch: /chip-bar-(asset-center|overflow)\.spec\.ts$/,
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-chip-bar",
  use: {
    baseURL: "http://localhost:5302",
    viewport: { width: 700, height: 200 },
    reducedMotion: "reduce",
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"], viewport: { width: 700, height: 200 } } },
    { name: "webkit", use: { ...devices["Desktop Safari"], viewport: { width: 700, height: 200 } } },
  ],
  webServer: {
    command: "npx vite --config playwright/vite.fixtures.config.ts --port 5302",
    cwd: repoRoot,
    url: "http://localhost:5302/playwright/fixtures/chip-bar-asset/live-css.html",
    reuseExistingServer: false,
    timeout: 30000,
  },
});
