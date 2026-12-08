/**
 * Render gate for the one menu surface (`.moss-menu` / `.moss-menu-row`): the
 * six kinds of menu, opened by the shipped code in both engines and both themes.
 *
 * The editor's three menus need the editor, so this starts the editor harness
 * on its own port; the app's three are bundled by the spec and need no server.
 *
 *   npx playwright test -c playwright/menu-surface.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /menu-surface\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-menu-surface',
  use: {
    baseURL: 'http://localhost:5211',
    viewport: { width: 1100, height: 800 },
    reducedMotion: 'reduce',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
  webServer: {
    command: 'npx vite --config playwright/vite.test-harness.config.ts',
    cwd: repoRoot,
    env: { MOSS_HARNESS_PORT: '5211' },
    port: 5211,
    reuseExistingServer: false,
  },
});
