/**
 * FALSIFIER — the editor boots standalone over the HTTP command carrier.
 *
 * The claim being risked: moss's real editor is drivable with no Tauri shell.
 * A plain browser loads the SHIPPING `editor-main.ts` (esbuild-bundled, NOT
 * mocked), points it at a REAL `moss build --serve` process via the platform
 * seam's HTTP carrier, opens a real vault file, takes a keystroke, and that
 * keystroke lands in the file on disk.
 *
 * What each moving part proves:
 *   - boot reads a real file  → `/__moss/read/editor_bootstrap` (token-gated) works,
 *     and the editor renders the source body it returned.
 *   - a keystroke saves       → `/__moss/mutate/save_editor_content` (token-gated)
 *     works, and the bytes reach the vault.
 *   - it needed no shell      → the bundle imports the Tauri APIs only through the
 *     platform seam; if any boot-path code reached a raw `@tauri-apps/*` call the
 *     browser cannot satisfy, the editor would never reach a typeable state and
 *     `.cm-content` would never appear.
 *
 * The token is read from the file the server publishes and injected as
 * `window.__MOSS_HTTP_TOKEN__` (same channel a coding agent uses). It is never
 * put in a URL, a log line, or an assertion message.
 */
import { test } from '../../support/browser-test';
import { spawn, type ChildProcess } from 'node:child_process';
import { join, resolve } from 'node:path';
import * as fs from 'node:fs';
import * as os from 'node:os';
import { discoverCarrierToken } from '../../support/carrier-token';
import { buildBrowserEditor, OUT_DIR as BROWSER_DIST } from '../../../scripts/build-browser-editor.mjs';
import {
  WORKTREE,
  until,
  buildEventProbe,
  assertEditorBootsAndSaves,
  watchForErrors,
} from './shared-boot-assertions';

/**
 * Which binary serves the carrier — decided by the Playwright project (the
 * config runs this spec once per binary; a fork between the two serve paths
 * fails exactly one leg and names it). Per leg, prefer an explicit env
 * override (CI reuses the release artifact), else release if present, else
 * debug.
 */
function resolveMossBin(projectName: string): string {
  // Resolved against the worktree, not cwd: the server is spawned with
  // `cwd: vault` (a temp dir), so a relative MOSS_BIN would ENOENT there.
  if (projectName === 'moss-cli') {
    if (process.env.MOSS_CLI_BIN) return resolve(WORKTREE, process.env.MOSS_CLI_BIN);
    const release = join(WORKTREE, '../../target/release/moss-cli');
    if (fs.existsSync(release)) return release;
    return join(WORKTREE, '../../target/debug/moss-cli');
  }
  if (process.env.MOSS_BIN) return resolve(WORKTREE, process.env.MOSS_BIN);
  const release = join(WORKTREE, '../../target/release/moss');
  if (fs.existsSync(release)) return release;
  return join(WORKTREE, '../../target/debug/moss');
}

interface Server {
  proc: ChildProcess;
  port: number;
  vault: string;
  token: string;
}

/** Scaffold a one-page vault and spawn `moss build <vault> --serve --no-plugins`. */
async function spawnServer(bin: string): Promise<Server> {
  // realpathSync, not the raw mkdtemp path: on macOS os.tmpdir() is under
  // `/var`, which is itself a symlink to `/private/var`. The server
  // canonicalizes the vault root it's given (moss-build's vault_root.rs, with
  // the same symlink noted there), so a `file_path` built from the
  // uncanonicalized path fails `describe_source_role`'s literal strip_prefix
  // check against it ("File '/var/…' is not inside project '/private/var/…'"),
  // even though both name the same file. Linux's /tmp has no such symlink, so
  // this only ever showed up here.
  const vault = fs.realpathSync(fs.mkdtempSync(join(os.tmpdir(), 'moss-carrier-falsifier-')));
  fs.writeFileSync(
    join(vault, 'index.md'),
    ['---', 'title: Boot', '---', 'Hello from the carrier falsifier.', ''].join('\n'),
  );

  // `--watch` is what gives the event carrier a live producer: a save reaches
  // disk, the watcher rebuilds, and the rebuild's progress becomes SSE frames.
  // Without it the stream is real but permanently silent, and a silent stream
  // is indistinguishable from a broken one.
  const proc = spawn(bin, ['build', vault, '--serve', '--watch', '--no-plugins'], {
    cwd: vault,
    env: { ...process.env, MOSS_PREVIEW_PORT_BASE: '63700' },
    stdio: ['ignore', 'pipe', 'pipe'],
  });

  const readToken = discoverCarrierToken(proc.stdout!, proc.stderr!);
  let out = '';
  let ready = false;
  proc.stdout!.on('data', (b) => {
    out += b.toString();
    if (out.includes('Press Ctrl+C to stop the server')) ready = true;
  });
  proc.stderr!.on('data', (b) => {
    out += b.toString();
    if (out.includes('Press Ctrl+C to stop the server')) ready = true;
  });

  await until(() => (ready ? true : undefined), 60_000, 'the server ready line');
  const m = out.match(/Access at http:\/\/localhost:(\d+)/);
  if (!m) throw new Error(`server ready but no port line in output:\n${out}`);
  const port = Number(m[1]);

  const token = await until(readToken, 10_000, 'the announced HTTP carrier token file');

  return { proc, port, vault, token };
}

interface EditorBundle {
  html: string;
  js: string;
  css: string;
  /** The event-seam probe — see `buildEventProbe`. */
  probe: string;
}

/**
 * The editor page, served same-origin with the carrier: the shipping
 * `editor.html` with its stylesheet and module rewritten to
 * `page.route()`-served sibling resources (esbuild-flattened bundles). Kept as
 * separate resources rather than inlined so a `</script>`/`</style>` substring
 * in the 2.4 MB bundle cannot terminate an inline tag early. The browser makes
 * zero requests outside these two resources and `/__moss/*`.
 */
async function buildEditorPage(): Promise<EditorBundle> {
  const editorDir = join(WORKTREE, 'app/editor');

  // The real build lives in scripts/build-browser-editor.mjs — the same
  // browser-mode bundle a server binary will ship. Read back what it wrote to
  // BROWSER_DIST rather than bundling inline, so this spec and that script can
  // never drift on what "the browser build" means.
  const { jsPath, cssPath } = await buildBrowserEditor({ outDir: BROWSER_DIST });
  const jsCode = fs.readFileSync(jsPath, 'utf8');
  const cssCode = fs.readFileSync(cssPath, 'utf8');

  const raw = fs.readFileSync(join(editorDir, 'editor.html'), 'utf8');
  // The browser bundle fills the host record itself, so the desktop's line goes,
  // as moss-server drops it (../../crates/moss-server/src/editor_routes.rs).
  const desktopHost = '<script type="module" src="../platform/desktop-host.ts"></script>';
  if (!raw.includes(desktopHost)) throw new Error(`editor.html no longer carries ${desktopHost}`);
  const html = raw
    .replace(desktopHost, '')
    .replace('href="editor.css"', `href="${BUNDLE_CSS_PATH}"`)
    .replace(
      'src="editor-main.ts"',
      `src="${BUNDLE_JS_PATH}"></script>\n    <script type="module" src="${BUNDLE_PROBE_PATH}"`,
    );
  return { html, js: jsCode, css: cssCode, probe: await buildEventProbe() };
}

const FALSIFIER_PATH = '/__carrier_falsifier__';
const BUNDLE_JS_PATH = '/__carrier_falsifier_bundle.js';
const BUNDLE_CSS_PATH = '/__carrier_falsifier_bundle.css';
const BUNDLE_PROBE_PATH = '/__carrier_falsifier_probe.js';

let server: Server;
let bundle: EditorBundle;

test.beforeAll(async ({}, testInfo) => {
  const bin = resolveMossBin(testInfo.project.name);
  if (!fs.existsSync(bin)) {
    throw new Error(
      `moss binary not found at ${bin}. Build it (cargo build from ../../crates/moss-desktop/, ` +
        `or cargo build -p moss-cli) or set MOSS_BIN / MOSS_CLI_BIN.`,
    );
  }
  server = await spawnServer(bin);
  bundle = await buildEditorPage();
});

test.afterAll(async () => {
  if (server?.proc && !server.proc.killed) server.proc.kill('SIGTERM');
  if (server?.vault) fs.rmSync(server.vault, { recursive: true, force: true });
});

test('the real editor boots over the HTTP carrier and a keystroke reaches the vault file', async ({
  page,
}) => {
  // Every uncaught exception and console error is a candidate defect: a raw
  // `@tauri-apps/*` call the browser cannot satisfy surfaces as a pageerror
  // (this is how the `getCurrentWindow().isFullscreen`/edge-restore `listen`
  // leaks were first caught), and a boot command outside the carrier's
  // allowlists surfaces as a 404 console error. A clean boot produces neither.
  // Chromium's console line for a failed fetch is "Failed to load resource:
  // the server responded with a status of 404" — with no URL, which is the one
  // thing a reader needs, since the whole point of a 404 here is WHICH command
  // fell outside the allowlists. Collected separately so the assertion below
  // keeps its exact subject and only its message gets richer.
  const { errors, badResponses } = watchForErrors(page);

  // Inject the session token the same way a coding agent does — before any page
  // script runs, so the editor's first token-gated fetch already has it.
  await page.addInitScript((tok) => {
    (window as unknown as { __MOSS_HTTP_TOKEN__?: string }).__MOSS_HTTP_TOKEN__ = tok;
  }, server.token);

  // Serve the synthetic editor page + its two bundles; every other request (the
  // editor's own `/__moss/*` fetches) falls through to the real carrier.
  await page.route(`**${FALSIFIER_PATH}*`, (route) =>
    route.fulfill({ contentType: 'text/html; charset=utf-8', body: bundle.html }),
  );
  await page.route(`**${BUNDLE_JS_PATH}`, (route) =>
    route.fulfill({ contentType: 'text/javascript; charset=utf-8', body: bundle.js }),
  );
  await page.route(`**${BUNDLE_CSS_PATH}`, (route) =>
    route.fulfill({ contentType: 'text/css; charset=utf-8', body: bundle.css }),
  );
  await page.route(`**${BUNDLE_PROBE_PATH}`, (route) =>
    route.fulfill({ contentType: 'text/javascript; charset=utf-8', body: bundle.probe }),
  );

  const mdAbs = join(server.vault, 'index.md');
  await page.goto(
    `http://localhost:${server.port}${FALSIFIER_PATH}?source=${encodeURIComponent(mdAbs)}`,
    { waitUntil: 'load' },
  );

  // Only this layer can see the event join end to end: the producer→frame
  // half is pinned by `event_stream_delivers_a_published_event_to_a_browser`
  // (a real server, but it publishes the event itself) and the frame→handler
  // half by `platform/__tests__/listen-sse.test.ts` (a real module, but a
  // synthesized stream). Each is blind to the seam between them, which is
  // where a missing route, a wrong channel name or a reporter that no longer
  // publishes would hide — silently, because a stream that delivers nothing
  // looks exactly like a stream nobody sent anything on.
  await assertEditorBootsAndSaves({
    page,
    mdAbs,
    initialContent: 'Hello from the carrier falsifier',
    errors,
    badResponses,
  });
});
