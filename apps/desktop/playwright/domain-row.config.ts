/**
 * Render gate for the Domain row (`app/workflows/domain/`).
 *
 * Two deliberate choices about how it is served:
 *
 *   - NO SERVER AT ALL. The spec bundles the harness to an IIFE with esbuild
 *     and inlines the three stylesheets off disk. `busy-affordance.config.ts`
 *     documents why a shared vite port is a hazard here — several worktrees run
 *     on this box at once, and a gate that attaches to another checkout's
 *     server goes green while proving nothing. The cheapest way to be immune to
 *     that is to listen on no port at all, which is also a second faster.
 *   - BOTH ENGINES. moss's app webviews are WebKit (WKWebView / WebKitGTK);
 *     chromium ships nowhere, but it is where the CSS is authored, and a rule
 *     that holds in only one of them is a rule that is about to break.
 *
 *   npx playwright test -c playwright/domain-row.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /domain-row\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-domain-row',
  use: {
    viewport: { width: 900, height: 900 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
