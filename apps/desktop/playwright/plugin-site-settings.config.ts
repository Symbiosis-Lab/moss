/**
 * Render gate for a plugin's site settings in its tab
 * (`app/settings/sections/plugin.ts` over
 * `@symbiosis-lab/moss-ui/ui/shared/ui/site-settings-form.ts`), served like
 * `plugin-settings-form-controls.config.ts`: no server, both engines.
 * `SITE_SETTINGS_SHOTS=<dir>` also writes the review screenshots there.
 *
 *   npx playwright test -c playwright/plugin-site-settings.config.ts
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/app',
  testMatch: /plugin-site-settings\.spec\.ts$/,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  workers: 1,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-plugin-site-settings',
  use: { viewport: { width: 1600, height: 1000 }, reducedMotion: 'reduce' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1600, height: 1000 } } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], viewport: { width: 1600, height: 1000 } } },
  ],
});
