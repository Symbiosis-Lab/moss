/**
 * The dual-carrier falsifier — HTTP leg.
 *
 * This gate answers ONE question that no other layer can: does moss's real
 * editor boot in a plain browser, with no Tauri shell, driving the running HTTP
 * command carrier — and does a keystroke it takes reach the vault file on disk?
 * Every other editor test either runs in the desktop shell (e2e/tauri-driver)
 * or mocks the command layer (the vite test-harness). This one boots the
 * SHIPPING `editor-main.ts` (esbuild-bundled, unmocked) against a REAL
 * `moss build --serve` process and asserts the saved bytes. If the editor ever
 * reaches for a Tauri-only surface on its boot path, or a boot/save command
 * falls outside the HTTP carrier's allowlists, this goes red.
 *
 * No `webServer`: the spec spawns `moss build <vault> --serve` itself so it can
 * read the per-session token from the file announced in the child output
 * (a `webServer` block gives no handle to that output, and the token never
 * appears in a URL or log). The editor bundle is
 * served same-origin with the carrier via `page.route()` so its relative
 * `fetch('/__moss/...')` calls hit the real server; only that one synthetic
 * page path is intercepted, everything else falls through to the carrier.
 *
 * Chromium only: the claim under test is "the HTTP carrier boots the editor
 * headless", which is engine-agnostic. Engine-specific paint questions belong to
 * the render gates that run in both chromium and webkit.
 *
 * Run via: pnpm run test:carrier-falsifier
 * Needs a built binary: MOSS_BIN=../../target/release/moss (or ../../target/debug/moss),
 * and for the moss-server leg MOSS_SERVER_BIN=../../target/release/moss-server
 * (or ../../target/debug/moss-server; cargo build -p moss-server).
 * Test-artifact policy: outputDir inside repo under target/test-tmp/ (gitignored).
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/carrier',
  fullyParallel: false,
  workers: 1,
  // A cold `moss build` + a 2.4 MB esbuild bundle + browser boot: give the one
  // test real headroom. The assertion itself is a sub-second disk read.
  timeout: 120_000,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-carrier-falsifier',
  use: {
    trace: 'retain-on-failure',
  },
  // Three legs. The first two share one spec: the same HTTP-carrier falsifier
  // runs against the app binary's headless `moss build --serve` AND moss-cli's
  // (the acceptance proof for the relocation). Which binary
  // a project spawns is the project name; the spec resolves it
  // (`resolveMossBin`). Running both in one invocation is what catches a fork
  // between the two binaries' serve paths. The third project runs a separate
  // spec against moss-server, the Tauri-free binary that hosts the editor
  // itself rather than relying on a test-side `page.route()` shim for it.
  projects: [
    {
      name: 'app-binary',
      testMatch: /editor-boots-over-http\.spec\.ts$/,
      use: { ...devices['Desktop Chrome'] },
    },
    {
      name: 'moss-cli',
      testMatch: /editor-boots-over-http\.spec\.ts$/,
      use: { ...devices['Desktop Chrome'] },
    },
    {
      name: 'moss-server',
      testMatch: /editor-boots-from-moss-server\.spec\.ts$/,
      use: { ...devices['Desktop Chrome'] },
    },
    // The browser file-operation flows, each against a real moss-server.
    ...['create-page', 'rename-undo', 'move-pages', 'delete-pages', 'insert-image', 'open-root', 'problem-marks', 'outside-write'].map((flow) => ({
      name: `flow-${flow}`,
      testMatch: new RegExp(`flow-${flow}\\.spec\\.ts$`),
      use: { ...devices['Desktop Chrome'] },
    })),
  ],
});
