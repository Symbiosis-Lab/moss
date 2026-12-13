// Not a gate: the browserless stand-in that scripts/__tests__/render-gates-early-stop.test.mjs runs
// through render-gates.sh. FIXTURE_MODE picks how its tests fail.
import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: '../scripts/__tests__/fixtures/one-cause-stop',
  testMatch: /suite\.spec\.ts$/,
  workers: 1,
  captureGitInfo: { commit: false, diff: false }, // see define-gate-config.ts
  retries: process.env.FIXTURE_MODE === 'flaky' ? 1 : 0,
  outputDir: process.env.FIXTURE_OUT,
  projects: [{ name: 'fixture' }],
});
