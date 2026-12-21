/**
 * Assertions and small helpers shared between the two editor-boot
 * falsifiers — the HTTP-carrier leg (`editor-boots-over-http.spec.ts`,
 * served via `page.route()` shims over a `moss build --serve` process) and
 * the moss-server leg (`editor-boots-from-moss-server.spec.ts`, served for
 * real by the binary under test, no shim). Both make the same claim: the
 * shipping editor boots, reads a real file, a keystroke reaches disk, and
 * the rebuild's own `SitePromoted` event arrives over the shipping SSE seam.
 * Extracted here so the two specs cannot drift on what "boots" means — this
 * was one function body duplicated verbatim before the extraction.
 */
import { expect, type Page } from '@playwright/test';
import * as fs from 'node:fs';
import * as os from 'node:os';
import { spawn, type ChildProcess } from 'node:child_process';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import * as esbuild from 'esbuild';
import { discoverCarrierToken } from '../../support/carrier-token';

// Both specs live three levels under the worktree root
// (tests/render-gates/carrier/), same as this file.
export const WORKTREE = resolveWorktree();
function resolveWorktree(): string {
  return join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
}

/** Poll a synchronous predicate until it returns truthy or the deadline passes. */
export async function until<T>(fn: () => T | undefined, ms: number, label: string): Promise<T> {
  const deadline = Date.now() + ms;
  for (;;) {
    const v = fn();
    if (v) return v;
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${label}`);
    await new Promise((r) => setTimeout(r, 50));
  }
}

/**
 * A tiny bundle whose only job is to subscribe through the SHIPPING platform
 * seam and park what arrives on `window`. It imports
 * `app/platform/listen` itself rather than reaching into the editor
 * bundle, because the claim under test is about that module: in a browser
 * its `listen()` must open the carrier's SSE stream and demultiplex frames
 * by name. A mock here would prove nothing — the module is the subject.
 */
export async function buildEventProbe(): Promise<string> {
  const seam = join(WORKTREE, 'app/platform/listen.ts').replace(/\\/g, '/');
  const out = await esbuild.build({
    stdin: {
      contents: `
        import { listen } from '${seam}';
        const seen = [];
        window.__MOSS_EVENTS__ = seen;
        window.__MOSS_EVENT_ERROR__ = null;
        listen('moss-event', (e) => { seen.push(e.payload); })
          .catch((err) => { window.__MOSS_EVENT_ERROR__ = String(err); });
      `,
      resolveDir: WORKTREE,
      loader: 'ts',
    },
    bundle: true,
    format: 'esm',
    platform: 'browser',
    write: false,
    define: { 'import.meta.env': JSON.stringify({ DEV: false, PROD: true, MODE: 'production' }) },
    logLevel: 'silent',
  });
  return out.outputFiles[0].text;
}

/**
 * The full boot → keystroke → disk → event-seam claim, against a page that
 * has already navigated to a live editor (shimmed or served for real — this
 * function does not care which). `errors`/`badResponses` must already be
 * wired to the page's `pageerror`/`console`/`response` listeners *before*
 * navigation, same as both callers do, so nothing from the boot itself is
 * missed.
 */
export async function assertEditorBootsAndSaves(args: {
  page: Page;
  mdAbs: string;
  initialContent: string;
  errors: string[];
  badResponses: string[];
}): Promise<void> {
  const { page, mdAbs, initialContent, errors, badResponses } = args;

  // Boot reached a typeable state: the CM6 surface exists and shows the
  // source body the carrier returned from the REAL file. If editor_bootstrap
  // had failed (404 / 401 / un-migrated Tauri call on the boot path), init()
  // returns early and this never appears.
  const content = page.locator('.cm-content');
  await expect(content).toBeVisible({ timeout: 30_000 });
  await expect(content).toContainText(initialContent, { timeout: 15_000 });

  // Take a keystroke at the end of the document.
  const marker = `CARRIER_WROTE_${Date.now().toString(36)}`;
  await content.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(` ${marker}`);

  // The keystroke must reach disk through the mutation carrier (800 ms
  // autosave debounce + the write). Poll the vault file itself — the bytes
  // are the claim.
  await expect
    .poll(() => fs.readFileSync(mdAbs, 'utf8'), { timeout: 15_000, message: 'saved bytes' })
    .toContain(marker);

  // The whole event join, end to end and in one claim: the save above made
  // the watcher rebuild, the rebuild reported through the carrier, and the
  // frames came back down the SSE stream into a subscription the SHIPPING
  // seam opened — `listen('moss-event', …)` in a plain browser, no Tauri
  // anywhere.
  await expect
    .poll(
      () =>
        page.evaluate(
          () =>
            (window as unknown as { __MOSS_EVENTS__?: { kind?: string }[] }).__MOSS_EVENTS__ ?? [],
        ),
      { timeout: 30_000, message: 'events delivered through the shipping seam' },
    )
    .not.toHaveLength(0);

  // And among them the seal's own announcement: the rebuild did not just
  // run, it PROMOTED a generation, and the headless tail said so over the
  // carrier.
  await expect
    .poll(
      () =>
        page.evaluate(() =>
          ((window as unknown as { __MOSS_EVENTS__?: { kind?: string }[] }).__MOSS_EVENTS__ ?? [])
            .map((e) => e.kind),
        ),
      { timeout: 30_000, message: 'the rebuild announces its promotion over the carrier' },
    )
    .toContain('SitePromoted');

  // The probe's own subscription — through the shipping seam, not a
  // hand-rolled fetch — reported no error opening.
  expect(
    await page.evaluate(
      () => (window as unknown as { __MOSS_EVENT_ERROR__?: string }).__MOSS_EVENT_ERROR__,
    ),
  ).toBeNull();

  // The boot path made no un-satisfiable call: a command the engine does not
  // serve logs an error without a request, and one it refuses answers >= 400.
  expect(errors, `unexpected console/page errors:\n${errors.join('\n')}`).toEqual([]);
  expect(badResponses, `HTTP responses >= 400:\n${badResponses.join('\n')}`).toEqual([]);
}

/** Wires the three listeners both specs need, before navigation. */
export function watchForErrors(page: Page): { errors: string[]; badResponses: string[] } {
  const errors: string[] = [];
  const badResponses: string[] = [];
  page.on('pageerror', (e) => errors.push(`[pageerror] ${e}`));
  page.on('console', (m) => {
    if (m.type() === 'error') errors.push(`[console] ${m.text()}`);
  });
  page.on('response', (r) => {
    if (r.status() >= 400) badResponses.push(`${r.status()} ${r.request().method()} ${r.url()}`);
  });
  return { errors, badResponses };
}

export function resolveMossServerBin(): string {
  if (process.env.MOSS_SERVER_BIN) return resolve(WORKTREE, process.env.MOSS_SERVER_BIN);
  const release = join(WORKTREE, '../../target/release/moss-server');
  if (fs.existsSync(release)) return release;
  return join(WORKTREE, '../../target/debug/moss-server');
}

export interface Server {
  proc: ChildProcess;
  port: number;
  vault: string;
  token: string;
}

/** Scaffold a vault from `seed` (path -> content) and spawn `moss-server <vault>`. */
export async function spawnMossServer(
  bin: string,
  seed: Record<string, string> = { 'index.md': ['---', 'title: Boot', '---', 'Hello from moss-server.', ''].join('\n') },
): Promise<Server> {
  // realpathSync, not the raw mkdtemp path — same macOS /var -> /private/var
  // symlink note as the HTTP-carrier spec's spawnServer.
  const vault = fs.realpathSync(fs.mkdtempSync(join(os.tmpdir(), 'moss-server-falsifier-')));
  for (const [rel, content] of Object.entries(seed)) {
    fs.mkdirSync(join(vault, rel, '..'), { recursive: true });
    fs.writeFileSync(join(vault, rel), content);
  }

  const proc = spawn(bin, [vault], {
    cwd: vault,
    env: { ...process.env, MOSS_PREVIEW_PORT_BASE: '63800' },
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

  let exit: number | null | undefined;
  proc.on('exit', (code) => (exit = code));
  await until(() => {
    if (exit !== undefined) throw new Error(`moss-server exited (${exit}) before it was ready:\n${out}`);
    return ready ? true : undefined;
  }, 60_000, 'the server ready line');
  const m = out.match(/Access at http:\/\/localhost:(\d+)/);
  if (!m) throw new Error(`server ready but no port line in output:\n${out}`);
  const port = Number(m[1]);

  const token = await until(readToken, 10_000, 'the announced HTTP carrier token file');

  return { proc, port, vault, token };
}

