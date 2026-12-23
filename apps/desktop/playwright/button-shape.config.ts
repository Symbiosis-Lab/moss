/**
 * Render gate for the shape rule: every button in the app
 * shell is a capsule (radius = half its own rendered height/width). jsdom has
 * no layout engine, so "half of this element's actual box" has no answer
 * there — this is a render-gate-only claim by construction.
 *
 * NO SERVER AT ALL. The spec opens three documents directly off disk
 * (`file://`): the main design-system showcase (`index.html`, which links
 * the real `style.css` — the main shell's stylesheet) and two small fixture
 * documents in the same directory, `editor-buttons.html` and
 * `launcher-buttons.html`, which link the real `editor.css` and
 * `launcher.css` exactly the way `editor.html`/`launcher.html` do. Those two
 * webviews never load `style.css` at all, so a button whose radius rule
 * lives only in editor.css or launcher.css (chip-bar, insert-bar, the
 * versions panel, find-pill, the launcher gear/CTA) was invisible to a gate
 * that only opened the showcase — see the spec's own header for the fuller
 * account. No bundling or stylesheet-inlining step is needed the way the
 * no-server IIFE gates (domain-row, settings-rail) do; these are plain
 * `<link rel="stylesheet">` documents.
 *
 * BOTH ENGINES. moss's app webviews are WebKit; chromium is where the CSS is
 * authored, and a corner-radius rule that only clamps correctly in one of
 * them is a rule that is about to ship broken.
 *
 *   npx playwright test -c playwright/button-shape.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /button-shape\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-button-shape',
  use: {
    viewport: { width: 1100, height: 900 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
