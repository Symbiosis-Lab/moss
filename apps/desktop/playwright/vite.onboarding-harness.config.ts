/**
 * Vite config for the onboarding card-handler harness.
 *
 * Serves `app/editor/onboarding-harness.html` on port 5202.
 * The harness exercises `folder-mode-handlers.ts`
 * end-to-end with mocked Tauri bindings — verifying the start-writing
 * and url-import paths produce the expected DOM + file mutations + Tauri
 * IPC calls.
 *
 * Mock strategy:
 *   - `@tauri-apps/api/event` → `__mocks__/tauri-event.ts` (pubsub via
 *     window.__mockListen/__mockEmit).
 *   - `@tauri-apps/api/core` → `__mocks__/tauri-core.ts` (no-op invoke).
 *   - imports that reach `app/bindings` or `app/engine` →
 *     a per-harness mock at `app/editor/__mocks__/onboarding-bindings.ts`
 *     that delegates to `window.__mockBindings.commands` set up by the
 *     harness HTML. Dedicated because the handlers call `onboardingStartWriting`,
 *     `openPluginsView`, `startNativeImportTask`,
 *     `listTree`, `parseFrontmatter`.
 *
 * Test-artifact policy: the
 * Playwright config that drives this harness pins `outputDir` to
 * `target/test-tmp/playwright-onboarding-handlers`. The harness itself
 * is in-memory; specs that need real folders use
 * `tests/e2e/helpers/moss-launcher.ts` instead.
 */
import { defineConfig } from "vite";
import { appCmPeers, mockAppModules } from "./mock-app-modules";
import { assetAliasList } from "./asset-alias-list";
import { resolve } from "path";

// This config lives in playwright/; repo root is one level up.
const mockBindingsPath = resolve(
  __dirname,
  "..",
  "app/editor/__mocks__/onboarding-bindings.ts",
);

export default defineConfig({
  root: resolve(__dirname, "..", "."),
  plugins: [mockAppModules(mockBindingsPath), appCmPeers()],
  resolve: {
    alias: [
      ...assetAliasList,
      {
        find: "@tauri-apps/api/event",
        replacement: resolve(
          __dirname,
          "..",
          "app/editor/__mocks__/tauri-event.ts",
        ),
      },
      {
        find: "@tauri-apps/api/core",
        replacement: resolve(
          __dirname,
          "..",
          "app/editor/__mocks__/tauri-core.ts",
        ),
      },
    ],
  },
  server: {
    port: 5202,
    strictPort: true,
  },
});
