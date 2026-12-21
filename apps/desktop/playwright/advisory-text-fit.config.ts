/**
 * Render gate: text fit for the advisory window (notices rail), the status
 * line's rung-1 receipt, and the live toast's inline host link
 * (`tests/render-gates/app/advisory-text-fit.spec.ts`).
 *
 * Served the way `channel-lamp` and `domain-row` are, and for the same two
 * reasons:
 *
 *   - NO SERVER AT ALL. The spec composes the real strings in node (the real
 *     i18n table, the real wording module, the real `groupNotices` splitter)
 *     and inlines the stylesheets off disk into `page.setContent`. Several
 *     worktrees run on this box at once; listening on no port is immune to
 *     attaching to another checkout's server.
 *   - BOTH ENGINES. "Does this sentence fit in three lines of a 280px rail"
 *     is a text-metrics question — glyph widths differ per engine and per
 *     locale (CJK metrics most of all), moss ships on WebKit, and the CSS is
 *     authored in chromium.
 *
 *   npx playwright test -c playwright/advisory-text-fit.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /advisory-text-fit\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-advisory-text-fit',
  use: {
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
