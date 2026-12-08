/**
 * Part of the gate suite (`scripts/render-gates.sh`). The spec has two test-side
 * requirements: it injects
 * `node_modules/@symbiosis-lab/moss-ui/src/ui/styles/editor-tokens.css` (whose tokens the inset's
 * max() is built from; without it the inset is invalid at computed-value time and the
 * measurements read 0), and it must not assert the flat 16px spine at a pane wider
 * than the reading measure, where the cap correctly centres the column
 * instead. It runs at a 420px split-panel width, where the
 * spine IS the inset.
 *
 * Render gate for the editor content spine (chip / CM6 text / breadcrumb left
 * alignment). Self-contained: the spec injects the real tokens.css + editor.css
 * + file-tree.css via page.setContent + addStyleTag, so NO dev/vite webServer is
 * needed.
 *
 *   npx playwright test -c playwright/content-alignment.config.ts
 *
 * Runs in WebKit (the real moss webview is WKWebKit) AND Chromium.
 *
 * Test-artifact policy: outputDir inside the repo under target/test-tmp/ (gitignored).
 */
import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "../tests/render-gates/editor",
  testMatch: /content-alignment\.spec\.ts$/,
  // Serial, like every other promoted gate: with both projects in flight the
  // webkit `beforeEach` timed out on 2 of 3 local runs (webkit alone passes in
  // 1.4s). A gate that blocks a merge must not flake.
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-content-alignment",
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
});
