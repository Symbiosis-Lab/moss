/**
 * Playwright config for the file-tree fixed-indent layout regression guard.
 *
 * Runs in BOTH Chromium and WebKit (360x560) against a static HTTP server
 * rooted at the worktree root. WebKit is essential: the original subgrid bug
 * was WebKit-ONLY (scroll-container collapsed column tracks, ~40px shear)
 * and went undetected because Chromium rendered correctly in all fix rounds.
 *
 * Spec: app/editor/__tests__/e2e/file-tree-layout.spec.ts
 * Harness: playwright/fixtures/file-tree-fixed-indent/live-css.html
 *   → loads real editor.css (all production rules, including file-tree.css)
 *   → DOM uses real class names (.nav-grid, .nav-bc-strip, .seg, .chev, .dot)
 *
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
  testMatch: /file-tree-layout\.spec\.ts$/,
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-file-tree",
  use: {
    baseURL: "http://localhost:5301",
    viewport: { width: 360, height: 560 },
    reducedMotion: "reduce",
  },
  projects: [
    {
      name: "chromium",
      use: {
        ...devices["Desktop Chrome"],
        viewport: { width: 360, height: 560 },
      },
    },
    {
      name: "webkit",
      use: {
        ...devices["Desktop Safari"],
        viewport: { width: 360, height: 560 },
      },
    },
  ],
  webServer: {
    command: "npx vite --config playwright/vite.fixtures.config.ts --port 5301",
    cwd: repoRoot,
    url: "http://localhost:5301/playwright/fixtures/file-tree-fixed-indent/live-css.html",
    reuseExistingServer: false,
    timeout: 30000,
  },
});
