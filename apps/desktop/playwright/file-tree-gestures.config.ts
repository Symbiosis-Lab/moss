/**
 * Render gate for the file tree's gesture model — see
 * tests/render-gates/editor/file-tree-gestures.spec.ts for why these two
 * questions need an engine rather than jsdom.
 *
 * Both engines: WebKit is what the real moss webview runs, and the dblclick
 * pairing rule is exactly the kind of thing the two disagree about.
 *
 * Test-artifact policy: outputDir inside the repo under target/test-tmp/ (gitignored).
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  testMatch: /(?:^|\/)file-tree-(?:gestures|drive|derivations)\.spec\.ts$/,
  fullyParallel: true,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-file-tree-gestures',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
