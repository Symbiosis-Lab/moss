import { defineConfig, devices } from "@playwright/test";

/**
 * Render gate: mobile device-preview frame must clear the floating titlebar.
 *
 * What this tests that jsdom cannot: that the phone frame's `top:50%` centering
 * resolves behind the `position:absolute` titlebar (the container spans the full
 * window height), so the frame overlaps the titlebar on short windows. Only a
 * real render at a real viewport height exposes it.
 *
 *   npx playwright test -c playwright/mobile-titlebar-clearance.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 *
 * Known gap: the testMatch below also names `shell-frame-mobile-padding`,
 * a spec that does not exist anywhere in the tree — so the intended second
 * half of this gate's coverage is absent. Playwright does not complain about
 * an unmatched alternative, which is why it went unnoticed.
 */
export default defineConfig({
  testDir: "../tests/render-gates/app",
  testMatch: /(mobile-titlebar-clearance|shell-frame-mobile-padding)\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  use: {
    ...devices["Desktop Chrome"],
  },
});
