import './localhost-no-proxy';
import { defineConfig, devices } from "@playwright/test";

/**
 * Render gate for modal vertical spacing (the .moss-stack system).
 * Self-contained: the spec injects the real tokens.css + primitives.css +
 * style.css via page.setContent + addStyleTag, so NO dev/vite webServer is
 * needed.
 *
 *   npx playwright test -c playwright/modal-spacing.config.ts
 *
 * Catches the zero-gap collisions that jsdom/string unit tests cannot see
 * (a child class with no margin rule rendering flush against its neighbour —
 * the "Publishing as … · change" bug).
 */
export default defineConfig({
  testDir: "../tests/render-gates/app",
  testMatch: /modal-spacing-geometry\.spec\.ts$/,
  fullyParallel: true,
  reporter: "list",
  use: {
    ...devices["Desktop Chrome"],
  },
});
