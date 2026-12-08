import { defineConfig, devices } from "@playwright/test";

/**
 * Render gate for the first-publish morph's MOTION + FOCUS, and for the upload
 * readout's pixel claims. Self-contained: the spec bundles the real frontend
 * modules with esbuild and injects the real stylesheets, so no dev server runs.
 *
 *   npx playwright test -c playwright/first-publish-visual.config.ts
 *   SHOTS=1 npx playwright test -c playwright/first-publish-visual.config.ts
 *
 * WebKit, because the Tauri shell renders in WebKitGTK / WKWebView — and
 * because the focus rule under test ("a focused element that becomes
 * non-focusable is unfocused") is exactly the kind of thing jsdom fakes and
 * engines differ on.
 */
export default defineConfig({
  testDir: "../tests/render-gates/app",
  testMatch: /first-publish-visual\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  outputDir: "../../../target/test-tmp/first-publish-visual",
  // A named project, not a bare top-level device: the runner decides whether
  // CI (Chromium only, no WebKit installed) can run a gate by
  // looking for a project of the engine it has. With no `projects` at all it
  // ran this gate unfiltered and WebKit failed to launch 23 times.
  projects: [{ name: "webkit", use: { ...devices["Desktop Safari"] } }],
});
