/**
 * Playwright config for the cloud-download waiting screen's LAYOUT guard.
 *
 * The screen's whole design rests on one pixel claim: the progress meter's top
 * edge sits on a line the blueprint-grid canvas actually strokes, at
 * y = k × GRID_SPACING from the overlay's top. jsdom cannot see it —
 * getBoundingClientRect returns zeros there — and the failure mode is silent,
 * because a meter floating three pixels off a grid line still looks deliberate.
 * So it is asserted here, in a real engine, against the production modules.
 *
 * Runs in BOTH chromium and webkit: moss ships on WKWebView, and the meter's
 * leading-edge falloff uses `mask-image`, which needs the `-webkit-` twin.
 *
 * Run via: pnpm run test:waiting-screen-layout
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
  testDir: "../tests/render-gates/preview",
  testMatch: /waiting-screen-(grid|location|failed)\.spec\.ts$/,
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-waiting-screen",
  use: {
    baseURL: "http://localhost:5303",
    viewport: { width: 1100, height: 760 },
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
  webServer: {
    command: "npx vite --config playwright/vite.waiting-screen-harness.config.ts",
    cwd: repoRoot,
    port: 5303,
    reuseExistingServer: false,
    timeout: 60000,
  },
});
