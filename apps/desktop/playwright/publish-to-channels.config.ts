/**
 * Prototype screens for publishing one post to many places. Needs a built moss
 * site served at PROTO_SITE (default http://127.0.0.1:8771); SHOTS=<dir> writes
 * every scene at both window sizes in both themes.
 *
 *   SHOTS=target/proto npx playwright test -c playwright/publish-to-channels.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /publish-to-channels\.spec\.ts$/,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/publish-to-channels',
  // AUDIT=<dir> adds Chromium: the layout audit renders every scene in both engines. CI runs
  // the app gates in Chromium (RENDER_GATES_APP_UI_PROJECT), so it gets the project too.
  projects: process.env.AUDIT || process.env.RENDER_GATES_APP_UI_PROJECT === 'chromium'
    ? [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }, { name: 'webkit', use: { ...devices['Desktop Safari'] } }]
    : [{ name: 'webkit', use: { ...devices['Desktop Safari'] } }],
});
