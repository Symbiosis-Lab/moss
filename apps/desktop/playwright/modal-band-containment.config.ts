import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";

/**
 * Render gate: modal is fully contained within the visible preview band when
 * an action panel (Matters login browser-panel or editor) is open.
 *
 * Self-contained: the spec injects the real style.css + tokens.css via
 * page.setContent + addStyleTag, so NO dev/vite webServer is needed.
 *
 *   npx playwright test -c playwright/modal-band-containment.config.ts
 *
 * Catches the width-overflow regression that jsdom/string unit tests cannot
 * (a modal with `width: min(80%, 960px)` centered in a 660px visible band
 * overflows ~110px each side — left half occluded by the panel webview, right
 * edge clipped by the window). Per the css-layout-needs-real-render rule,
 * geometry is provable only by a real render.
 */
export default defineConfig({
  testDir: "../tests/render-gates/preview",
  testMatch: /modal-band-containment\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  projects: [
    { name: "chromium", use: devices["Desktop Chrome"] },
    { name: "webkit", use: devices["Desktop Safari"] },
  ],
});
