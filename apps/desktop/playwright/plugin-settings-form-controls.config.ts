/**
 * Render gate for the plugin settings form's control vocabulary
 * (`app/settings/schema-field-renderer.ts` +
 * `@symbiosis-lab/moss-ui/ui/shared/ui/{setting-field-input,pill-select,toggle}.ts`).
 *
 * Served the same way as `settings-rail.config.ts`, for the same two reasons:
 *
 *   - NO SERVER AT ALL. The spec bundles the harness to an IIFE with esbuild
 *     (Tauri IPC stubbed at the boundary) and inlines the stylesheets off disk.
 *     Several worktrees run on this box at once, and a gate that attaches to
 *     another checkout's vite server goes green while proving nothing.
 *   - BOTH ENGINES. moss's app webviews are WebKit; the CSS is authored in
 *     chromium, and jsdom can see none of this — no layout engine, no cascade.
 *
 *   npx playwright test -c playwright/plugin-settings-form-controls.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /plugin-settings-form-controls\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-plugin-settings-form-controls',
  use: {
    viewport: { width: 900, height: 700 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
