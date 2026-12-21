/**
 * NOT in the gate suite (`scripts/render-gates.sh`) — 4 of its 44 tests
 * fail, cause unknown.
 *
 * Playwright config for the toast LOCKED-LAYOUT guards that jsdom cannot
 * verify (real grid/flex geometry). Runs in BOTH Chromium and WebKit against
 * a static HTTP server rooted at the worktree root; WebKit is included
 * because moss ships on WKWebView.
 *
 * Spec: tests/render-gates/app/toast-layout.spec.ts — asserts the
 * 3-column-grid invariants of styles/shared/toast.css (message width is track
 * arithmetic, actions on their own row, progress spans the body, no phantom
 * space, nothing overflows) at launcher-narrow and desktop viewports.
 * Harness: playwright/fixtures/toast-layout/live-css.html
 *
 * Run via: pnpm run test:toast-layout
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
  testDir: "../tests/render-gates/app",
  testMatch: /toast-layout\.spec\.ts$/,
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-toast-layout",
  use: {
    baseURL: "http://localhost:9375",
    reducedMotion: "reduce",
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
  webServer: {
    command: "/usr/bin/python3 -m http.server 9375",
    cwd: repoRoot,
    url: "http://localhost:9375/playwright/fixtures/toast-layout/live-css.html",
    reuseExistingServer: false,
    timeout: 30000,
  },
});
