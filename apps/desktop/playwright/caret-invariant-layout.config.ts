/**
 * Render gate: moving the caret must never shift any `.cm-line`'s layout.
 * Self-contained: injects the real tokens.css + editor-tokens.css +
 * editor.css + cm-markdown-style.css + cm-block-embeds.css via page.setContent,
 * so no dev/vite webServer is needed.
 *
 *   npx playwright test --config=playwright/caret-invariant-layout.config.ts
 *
 * Runs in WebKit (the real moss webview is WKWebView) AND Chromium — this
 * fixture needs no real CmEditor/CodeMirror instance, only hand-authored DOM
 * plus the real shipped CSS, so nothing here is Chromium-only the way the
 * Vite-served editor.config.ts harness is.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  testMatch: /caret-invariant-layout\.spec\.ts$/,
  fullyParallel: true,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-caret-invariant-layout',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
