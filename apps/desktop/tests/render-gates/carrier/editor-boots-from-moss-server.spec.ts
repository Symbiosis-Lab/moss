/**
 * FALSIFIER — the editor boots from `moss-server` itself, with no shim.
 *
 * `editor-boots-over-http.spec.ts` proves the shipping editor is drivable
 * over the HTTP command carrier that `moss build --serve` already exposes,
 * but it gets the editor page there via `page.route()` — a test-side stand-in
 * for the hosting this binary is supposed to do for real. This spec removes
 * that stand-in: it starts the real `moss-server <folder>` binary and opens
 * `/__moss/editor/` with no interception of any kind. If the binary's own
 * routes don't serve a working page — wrong content type, a stale bundle, a
 * token injected after the module script already ran — this is the one place
 * that shows up.
 *
 * Everything past the navigation (boot, a keystroke reaching the vault file,
 * the `SitePromoted` event arriving) is the same claim the HTTP-carrier spec
 * makes, via the shared `assertEditorBootsAndSaves` — see that file for why
 * only this layer can see the event join end to end.
 */
import { test } from '../../support/browser-test';
import { join } from 'node:path';
import * as fs from 'node:fs';
import {
  spawnMossServer,
  resolveMossServerBin,
  type Server,
  buildEventProbe,
  assertEditorBootsAndSaves,
  watchForErrors,
} from './shared-boot-assertions';

let server: Server;
let probe: string;

test.beforeAll(async () => {
  const bin = resolveMossServerBin();
  if (!fs.existsSync(bin)) {
    throw new Error(
      `moss-server binary not found at ${bin}. Build it (cargo build -p moss-server) ` +
        `or set MOSS_SERVER_BIN.`,
    );
  }
  server = await spawnMossServer(bin);
  // The event-seam probe is still test-only instrumentation (nothing shipping
  // subscribes and parks frames on `window`); unlike the carrier spec it is
  // injected via addInitScript rather than served as a sibling resource,
  // since this spec intercepts no network request at all.
  probe = await buildEventProbe();
});

test.afterAll(async () => {
  if (server?.proc && !server.proc.killed) server.proc.kill('SIGTERM');
  if (server?.vault) fs.rmSync(server.vault, { recursive: true, force: true });
});

test('the real editor boots from moss-server with no shim and a keystroke reaches the vault file', async ({
  page,
}) => {
  const { errors, badResponses } = watchForErrors(page);

  const mdAbs = join(server.vault, 'index.md');
  // No page.route() of any kind, and no addInitScript for the token either:
  // every resource — the shell HTML, the two bundles, every `/__moss/*` call
  // the editor makes — comes from the real moss-server process, which wrote
  // `window.__MOSS_HTTP_TOKEN__` into the page itself before its own module
  // script runs.
  await page.goto(
    `http://localhost:${server.port}/__moss/editor/?source=${encodeURIComponent(mdAbs)}`,
    { waitUntil: 'load' },
  );

  // Added as a real script tag AFTER navigation, not via addInitScript: an
  // addInitScript runs before every page script, including the server's own
  // token-setting one, so the probe's `listen()` would read the token global
  // before moss-server's response had set it and fall through to the
  // deliberately-404ing `/__moss/token` endpoint (see invoke.ts). Added here,
  // it runs once the page (and the token) already exist — still well before
  // the save this test triggers next, which is the only ordering the probe
  // actually needs.
  await page.addScriptTag({ content: probe, type: 'module' });

  await assertEditorBootsAndSaves({
    page,
    mdAbs,
    initialContent: 'Hello from moss-server',
    errors,
    badResponses,
  });
});
