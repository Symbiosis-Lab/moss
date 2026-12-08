import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";

/**
 * Render gate for editor↔preview theme sync (moon toggle SSOT).
 * Self-contained: the spec injects the real built iframe-bridge.js into a child
 * frame, so NO dev/vite webServer is needed.
 *
 *   npx playwright test -c playwright/theme-sync.config.ts
 *
 * Proves on a real Chromium render the two postMessage halves the bridge owns:
 *   DOWN — an inbound moss-set-theme flips the iframe's COMPUTED background.
 *   UP   — a moss-theme-change CustomEvent in the frame is relayed to the parent.
 * (The Tauri editor leg + full-app integration are proven live via Peekaboo.)
 */
export default defineConfig({
  testDir: "../tests/render-gates/preview",
  testMatch: /theme-sync\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  use: {
    ...devices["Desktop Chrome"],
  },
});
