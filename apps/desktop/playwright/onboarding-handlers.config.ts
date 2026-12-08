/**
 * Playwright config for the onboarding card-handler suite.
 *
 * Runs two specs against the onboarding harness Vite server (port 5202):
 *   - `tests/e2e/onboarding-start-writing.spec.ts`
 *   - `tests/e2e/onboarding-url-import.spec.ts`
 *
 * The matters spec at `tests/e2e/onboarding-matters.spec.ts` is NOT
 * served by this config — it runs against the moss-launcher fixture
 * (../../target/debug/moss binary) and only when MOSS_E2E_LAUNCHER=1.
 *
 * Test artifacts:
 *   - `outputDir` pinned to `target/test-tmp/playwright-onboarding-handlers`
 *   - Harness logs / Vite output also stay in `target/test-tmp/...`
 */
import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";

// Configs live in playwright/; repo root is one level up. ESM-safe (the
// package is "type": "module", so __dirname is unavailable here).
const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");

export default defineConfig({
  // Clear the timing-report JSONL log before any spec runs so the
  // aggregator at the end (zz-onboarding-timing-report.spec.ts) folds
  // only this run's samples — not stale ones from a previous run.
  globalSetup: "../tests/e2e/helpers/timing-report-global-setup.ts",
  testDir: "../tests/render-gates/onboarding",
  // Includes the timing-report aggregator spec. File is prefixed with
  // `zz-` so Playwright's alphabetical file ordering puts it LAST,
  // letting it fold samples the start-writing/url-import
  // specs recorded.
  testMatch: /(onboarding-(start-writing|url-import|starter-cards)|zz-onboarding-timing-report)\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-onboarding-handlers",
  use: {
    baseURL: "http://localhost:5202",
    trace: "retain-on-failure",
    viewport: { width: 900, height: 720 },
    reducedMotion: "reduce",
  },
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"] },
    },
    // WebKit is what the moss webview runs.
    {
      name: "webkit",
      use: { ...devices["Desktop Safari"] },
    },
  ],
  webServer: {
    command: "npx vite --config playwright/vite.onboarding-harness.config.ts",
    cwd: repoRoot,
    port: 5202,
    reuseExistingServer: false,
  },
});
