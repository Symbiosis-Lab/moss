/**
 * Render gate for the launcher's App Settings form geometry
 * (`app/launcher/app-settings.ts` + `launcher.css`).
 *
 * Served the same way as `settings-rail.config.ts`, for the same two reasons:
 *
 *   - NO SERVER AT ALL. The spec bundles the harness to an IIFE with esbuild
 *     (Tauri IPC stubbed at the boundary) and inlines the stylesheets off disk.
 *     Several worktrees run on this box at once, and a gate that attaches to
 *     another checkout's vite server goes green while proving nothing.
 *   - BOTH ENGINES. moss's app webviews are WebKit; the CSS is authored in
 *     chromium, and both numbers under test are font-metric-dependent.
 *
 * The viewport IS the launcher window (480x460) — the spec sets it per test.
 *
 *   npx playwright test -c playwright/launcher-settings-geometry.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /launcher-settings-geometry\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-launcher-settings',
  use: {
    viewport: { width: 480, height: 460 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
