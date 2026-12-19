/**
 * Render gate for the shared busy affordance (`.moss-is-busy`).
 *
 * Serves the onboarding harness because it already mounts the real folder-mode
 * cards with the real `runAction` handlers behind them — the spec needs a real
 * trigger in a real cascade, nothing more.
 *
 * Two deliberate choices about *how* it is served:
 *
 *   - Its own port (5204), started fresh every run. The harness's own Vite
 *     config pins 5202, which `onboarding-handlers.config.ts` also uses, and
 *     several worktrees run on this box at once — so `reuseExistingServer` on
 *     5202 can attach to another config's or another checkout's server and
 *     assert against CSS that is not the CSS under review. A gate that can go
 *     green while proving nothing is worse than one that is slow, and a Vite
 *     start costs about a second. `--strictPort` makes a collision an error
 *     instead of a silent hop to another port.
 *   - Both engines. moss's app webviews are WebKit (WKWebView / WebKitGTK);
 *     chromium ships nowhere, and this is the one gate whose subject is the
 *     app's own cascade.
 *
 *   npx playwright test -c playwright/busy-affordance.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import "./localhost-no-proxy";
import { defineConfig, devices } from "@playwright/test";
import { fileURLToPath } from "node:url";
import { dirname, resolve } from "node:path";

// Configs live in playwright/; repo root is one level up. ESM-safe (the
// package is "type": "module", so __dirname is unavailable here).
const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");

export default defineConfig({
  testDir: "../tests/render-gates/app",
  testMatch: /busy-affordance\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-busy-affordance",
  use: {
    baseURL: "http://localhost:5204",
    viewport: { width: 900, height: 720 },
    reducedMotion: "reduce",
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
  webServer: {
    command:
      "npx vite --config playwright/vite.onboarding-harness.config.ts --port 5204 --strictPort",
    cwd: repoRoot,
    port: 5204,
    reuseExistingServer: false,
    timeout: 60000,
  },
});
