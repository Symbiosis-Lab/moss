/**
 * Render gate for the channel picker
 * (`app/settings/sections/plugin-catalog.ts` beside the toolbar from
 * `app/index.html`), served like `plugin-site-settings.config.ts`:
 * no server, both engines. `CHANNEL_PICKER_SHOTS=<dir>` also writes the
 * review screenshots there.
 *
 *   npx playwright test -c playwright/channel-picker.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /channel-picker\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-channel-picker',
  use: { viewport: { width: 1600, height: 1000 }, reducedMotion: 'reduce' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1600, height: 1000 } } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], viewport: { width: 1600, height: 1000 } } },
  ],
});
