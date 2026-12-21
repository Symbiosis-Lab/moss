import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";

// Standalone render gate for the editor pane-state blueprint-grid background.
// No webServer: the spec drives geometry/stacking via page.setContent against
// the branch's real editor.css (same lightweight pattern as
// preview-surface.config.ts). Run locally:
//   npx playwright test -c playwright/pane-state-grid.config.ts
export default defineConfig({
  testDir: "../tests/render-gates/pane-state-grid",
  fullyParallel: true,
  reporter: "list",
  outputDir: "../../../target/test-tmp/playwright-pane-state-grid",
  use: {
    ...devices["Desktop Chrome"],
  },
});
