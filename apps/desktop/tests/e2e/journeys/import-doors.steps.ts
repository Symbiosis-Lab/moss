/**
 * Steps for the import doors in ghost-import.feature: the launcher, the
 * file tree and the onboarding card against a site served from this worker,
 * and a second Ghost import that fails. Each door must say exactly one thing
 * at each end: the panel's row while the import runs, one result, and one
 * notice when the import's own task fails.
 *
 * The site holds a page's response until a step releases it, so the running
 * row is on screen for as long as a step needs. A failure after the task has
 * started is a target folder made read-only while its page is held: the
 * engine cannot write the page, and the task reports the error.
 */
import { Given, When, Then, After } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import * as fs from 'fs';
import * as http from 'http';
import type { AddressInfo } from 'net';
import * as path from 'path';
import { bringInTo, dump, ensureWatching, readSignals, shot, switchTo, until, watchSignals, type Signals } from './import-signals.js';

const RUNNING = 'Importing from 127.0.0.1';

function env(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set: run this feature with tests/e2e/journeys/ghost-import.conf.ts`);
  return value;
}

// ── The site ────────────────────────────────────────────────────────────

interface Hold { arrived: Promise<void>; arrive: () => void; released: Promise<void>; release: () => void }
const holds = new Map<string, Hold>();
let origin = '';

function serve(res: http.ServerResponse, title: string, body: string): void {
  res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
  res.end(`<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${title}</title></head><body>${body}</body></html>`);
}

/** Each image the slow route serves waits this long, so a Ghost import outlives the panel's first draw. */
const SLOW_MEDIA_MS = 3000;
const PIXEL = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGOon58PAAMuAY7zUKQuAAAAAElFTkSuQmCC', 'base64');

/** The site's address, starting it on first use. A held page answers within 20 s whatever happens, under the engine's fetch timeout. */
async function site(): Promise<string> {
  if (origin) return origin;
  const server = http.createServer(async (req, res) => {
    const at = new URL(req.url ?? '/', 'http://site').pathname;
    console.log(`site: ${new Date().toISOString()} ${req.method} ${at}`);
    if (at === '/') return serve(res, 'Held pages', '<main><h1>Held pages</h1><p>A site whose pages wait.</p></main>');
    if (/^\/slow\/\d+\.png$/.test(at)) {
      await new Promise((resolve) => setTimeout(resolve, SLOW_MEDIA_MS));
      res.writeHead(200, { 'content-type': 'image/png' }).end(PIXEL);
      return;
    }
    const page = /^\/hold\/([\w-]+)\/$/.exec(at)?.[1];
    if (!page) { res.writeHead(404).end(); return; }
    const hold = holds.get(page);
    if (hold) {
      hold.arrive();
      await Promise.race([hold.released, new Promise((resolve) => setTimeout(resolve, 20_000))]);
    }
    const words = `Held page ${page} body. `.repeat(12);
    serve(res, `Page ${page}`, `<article><h1>Page ${page}</h1><p>${words}</p><p>${words}</p></article>`);
  });
  server.unref();
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  return origin;
}

const run: { page?: string; mark?: number; locked: string[] } = { locked: [] };
const folderOf = (name: string) => path.join(env('GHOST_E2E_TMP'), name);
const address = async (page: string) => `${await site()}/hold/${page}/`;

function filesUnder(dir: string): string[] {
  return fs.readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile()).map((entry) => path.join(entry.parentPath, entry.name));
}

/** A failed scenario leaves what each window showed; read-only folders are writable again after each scenario, so the run's profile can be removed. */
After(async (scenario: { result?: { status?: string }; pickle: { name: string } }) => {
  if (String(scenario.result?.status).toUpperCase() === 'FAILED') await dump(scenario.pickle.name);
  for (const dir of run.locked.splice(0)) { try { fs.chmodSync(dir, 0o755); } catch { /* gone */ } }
});

function lock(dir: string): void {
  fs.chmodSync(dir, 0o555);
  run.locked.push(dir);
}

async function waitForHeldRequest(): Promise<void> {
  const hold = holds.get(run.page!)!;
  await until(`the import to ask for /hold/${run.page}/`, async () => hold.arrived.then(() => true), 120_000);
  await ensureWatching();
}

// ── Windows ─────────────────────────────────────────────────────────────

const onLauncher = () => switchTo('with the import door', () => browser.execute(() => !!document.querySelector('#launcher-import form')));
const doorText = () => browser.execute(() => document.querySelector('#launcher-import .launcher__status')?.textContent ?? '');

/** Open the launcher's import door from its new-site menu (unless it is open) and put `value` in it. */
async function offerAtLauncher(value: string): Promise<void> {
  await onLauncher();
  const open = await browser.execute(() => !document.querySelector<HTMLFormElement>('#launcher-import form')!.hidden);
  if (!open) {
    await browser.execute(() => document.getElementById('launcher-new-button')!.click());
    await until('the new-site menu', () => browser.execute(() => !!document.querySelector('.ctx-menu [data-action="existing-site"]')), 10_000);
    await browser.execute(() => document.querySelector<HTMLElement>('.ctx-menu [data-action="existing-site"]')!.click());
    await until('the import door to open', () => browser.execute(() => !document.querySelector<HTMLFormElement>('#launcher-import form')!.hidden), 10_000);
  }
  await browser.execute((text: string) => {
    const input = document.querySelector<HTMLInputElement>('#launcher-import input')!;
    input.value = text;
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }, value);
}

/** Continue, and wait for the recognised source: the door names it and offers to bring it in. */
async function continueAtLauncher(expected: string): Promise<string> {
  await browser.execute(() => document.querySelector<HTMLButtonElement>('#launcher-import button[type=submit]')!.click());
  const shown = await until(`the door to recognise the source (${expected})`, async () => {
    const recognised = await browser.execute(() =>
      document.querySelector('#launcher-import button[type=submit]')?.textContent === 'Bring it in');
    const text = await doorText();
    return recognised && text.includes(expected) ? text : undefined;
  }, 60_000);
  console.log(`door: ${shown}`);
  return shown;
}

const mainWindow = () => switchTo('with the preview', () => browser.execute(() => !!document.querySelector('.moss-preview-container')));
const editorWindow = () => switchTo('titled moss Editor', async () => (await browser.getTitle()) === 'moss Editor', 15_000);

/** The editor panel open on the main window's folder. */
async function openEditor(): Promise<void> {
  await mainWindow();
  const open = () => browser.execute(() => document.querySelector('.moss-preview-container')?.classList.contains('action-panel-open') ?? false);
  if (!(await open())) {
    await browser.execute(() => document.getElementById('moss-edit-button')?.click());
    await until('the editor panel to open', open, 15_000);
  }
  await editorWindow();
  await ensureWatching();
  await editorWindow();
}

// ── Assertions ──────────────────────────────────────────────────────────

const runningRows = (rows: string[]) => rows.filter((row) => row.includes(RUNNING));

async function settled(): Promise<Signals> {
  await browser.pause(1500);
  const signals = await readSignals(run.mark!);
  console.log(`signals since the mark (${new Date().toISOString()}): ${JSON.stringify(signals)}`);
  return signals;
}

// ── Steps ───────────────────────────────────────────────────────────────

Given('the test site holds its page {string} until released', async (page: string) => {
  await site();
  let arrive!: () => void;
  let release!: () => void;
  const arrived = new Promise<void>((resolve) => { arrive = resolve; });
  const released = new Promise<void>((resolve) => { release = resolve; });
  holds.set(page, { arrived, arrive, released, release });
  run.page = page;
});

When('I import {string} from the launcher into the new folder {string}', async (page: string, name: string) => {
  await offerAtLauncher(await address(page));
  await continueAtLauncher('127.0.0.1');
  run.mark = await watchSignals();
  await onLauncher();
  await bringInTo(folderOf(name));
  await waitForHeldRequest();
});

When('I import {string} from the tree into {string}', async (page: string, folder: string) => {
  await openEditor();
  run.mark = await watchSignals();
  await openFolderMenu(folder);
  await submitTreeAddress(await address(page));
  await waitForHeldRequest();
});

When('I import an address with sign-in details from the tree into {string}', async (folder: string) => {
  await openEditor();
  run.mark = await watchSignals();
  await openFolderMenu(folder);
  await submitTreeAddress((await address('never')).replace('http://', 'http://someone:secret@'));
});

/** Right-click the folder's row: the root's crumb opens the list of what the site holds, as a person would. */
async function openFolderMenu(folder: string): Promise<void> {
  await editorWindow();
  const row = `#nav-surface .seg[data-path="${folder}"]`;
  const rootChevron = '.nav-bc-strip .seg.bc[data-path=""] .chev';
  const shown = () => browser.execute((sel: string) => !!document.querySelector(sel), row);
  // The crumb's list toggles, and one left open by an earlier scenario predates the folder.
  for (let press = 0; press < 3 && !(await shown()); press++) {
    await until('the root crumb', () => browser.execute((sel: string) => !!document.querySelector(sel), rootChevron), 20_000);
    await browser.execute((sel: string) => document.querySelector<HTMLElement>(sel)!.click(), rootChevron);
    await until(`the tree row ${folder}`, shown, 3_000).catch(() => undefined);
  }
  await until(`the tree row ${folder}`, shown, 20_000);
  // A synthetic contextmenu: a WebDriver right-button press never reaches the tree under WebKitGTK.
  await browser.execute((sel: string) => {
    const el = document.querySelector<HTMLElement>(sel)!;
    const r = el.getBoundingClientRect();
    el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 }));
  }, row);
  await until('the folder menu', () => browser.execute(() => !!document.querySelector('.ctx-menu [data-action="import-from-url"]')), 10_000);
  await browser.execute(() => document.querySelector<HTMLElement>('.ctx-menu [data-action="import-from-url"]')!.click());
}

async function submitTreeAddress(url: string): Promise<void> {
  const input = await $('.input-popover input.pop-input');
  await input.waitForExist({ timeout: 10_000 });
  await input.setValue(url);
  await browser.keys(['Enter']);
}

Given('the onboarding card shows for the open folder', async () => {
  await openEditor();
  await until('the onboarding import card', () => browser.execute(() => !!document.querySelector('[data-folder-mode-card="import-url"]')), 30_000);
});

When('I import {string} from the onboarding card', async (page: string) => {
  await editorWindow();
  run.mark = await watchSignals();
  await editorWindow();
  await browser.execute(() => {
    const card = document.querySelector<HTMLElement>('[data-folder-mode-card="import-url"]')!;
    if (!card.classList.contains('moss-folder-mode__card--url-expanded')) card.click();
  });
  const input = await $('[data-folder-mode-url-input]');
  await input.waitForExist({ timeout: 10_000 });
  await until('the card input to take an address', () => input.isEnabled(), 10_000);
  await input.setValue(await address(page));
  await (await $('[data-folder-mode-url-submit]')).click();
  await waitForHeldRequest();
});

// A folder with a page in it: an empty one is a notice of its own ("holds nothing yet").
Given('the folder {string} exists in {string}', async (name: string, siteName: string) => {
  const dir = path.join(folderOf(siteName), name);
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'kept.md'), `# Kept in ${name}\n`);
});

Given('{string} is writable again', async (name: string) => {
  fs.chmodSync(folderOf(name), 0o755);
});

Then('the progress panel shows the import running, and nothing else speaks', async () => {
  const signals = await until('the import\'s row in the progress panel', async () => {
    await ensureWatching();
    const now = await readSignals(run.mark!);
    return runningRows(now.rowsNow).length ? now : undefined;
  }, 30_000).catch(async (error) => {
    console.log(`no running row (${new Date().toISOString()}): ${JSON.stringify(await readSignals(run.mark!))}`);
    throw error;
  });
  console.log(`running: ${JSON.stringify(signals)}`);
  shot(`running-${run.page}`);
  expect(runningRows(signals.rowsNow)).toHaveLength(1);
  expect(signals.toasts).toEqual([]);
  expect(signals.notices).toEqual([]);
  expect(signals.card).toEqual([]);
});

When('the page is released', async () => {
  holds.get(run.page!)!.release();
});

When('{string} is made read-only and the page is released', async (rel: string) => {
  lock(folderOf(rel));
  holds.get(run.page!)!.release();
});

Then('the page {string} lands in {string}', async (page: string, rel: string) => {
  const folder = folderOf(rel);
  const found = await until(`the page ${page} in ${rel}`, async () =>
    filesUnder(folder).find((f) => f.endsWith('.md') && fs.readFileSync(f, 'utf8').includes(`Held page ${page} body.`)), 60_000);
  console.log(`landed: ${path.relative(folder, found)}`);
});

Then('the import\'s row is gone, with no notice and no toast', async () => {
  await until('the import\'s row to leave', async () => !runningRows((await readSignals(run.mark!)).rowsNow).length, 30_000);
  const signals = await settled();
  shot(`done-${run.page}`);
  expect(runningRows(signals.rows).length).toBeGreaterThan(0);
  expect(runningRows(signals.rowsNow)).toEqual([]);
  expect(signals.notices).toEqual([]);
  expect(signals.toasts).toEqual([]);
  expect(signals.card).toEqual([]);
});

Then('one toast says the page was imported, with no notice', async () => {
  await until('a toast', async () => (await readSignals(run.mark!)).toasts.length > 0, 60_000);
  const signals = await settled();
  shot(`done-${run.page}`);
  expect(signals.toasts).toEqual(['Imported 1 page']);
  expect(runningRows(signals.rowsNow)).toEqual([]);
  expect(signals.notices).toEqual([]);
});

Then('the panel shows one notice, and no toast speaks', async () => {
  await until('a notice in the panel', async () => (await readSignals(run.mark!)).notices.length > 0, 60_000);
  const signals = await settled();
  shot(`failed-${run.page ?? 'ghost'}`);
  expect(signals.notices).toHaveLength(1);
  expect(runningRows(signals.rows).length).toBeGreaterThan(0);
  expect(runningRows(signals.rowsNow)).toEqual([]);
  expect(signals.toasts).toEqual([]);
  expect(signals.card).toEqual([]);
});

Then('one toast says why, and the panel shows no row and no notice', async () => {
  await until('a toast', async () => (await readSignals(run.mark!)).toasts.length > 0, 30_000);
  const signals = await settled();
  shot('refused-tree');
  expect(signals.toasts).toHaveLength(1);
  expect(signals.toasts[0]).toContain('sign-in details');
  expect(runningRows(signals.rows)).toEqual([]);
  expect(signals.notices).toEqual([]);
});

Then('the launcher door is closed', async () => {
  await onLauncher();
  const hidden = await browser.execute(() => document.querySelector<HTMLFormElement>('#launcher-import form')!.hidden);
  expect(hidden).toBe(true);
});

Then('the editor opens the imported page {string}', async (page: string) => {
  await editorWindow();
  await until(`the editor to show page ${page}`, () => browser.execute((words: string) =>
    (document.querySelector<HTMLElement>('.cm-content')?.innerText ?? '').includes(words), `Held page ${page} body.`), 30_000);
  const signals = await settled();
  shot(`done-${run.page}`);
  expect(runningRows(signals.rows).length).toBeGreaterThan(0);
  expect(runningRows(signals.rowsNow)).toEqual([]);
  expect(signals.notices).toEqual([]);
  expect(signals.toasts).toEqual([]);
  expect(signals.card).toEqual([]);
});

// ── The Ghost door again, failing after its task starts ────────────────

Given('the launcher\'s import door shows the test Ghost\'s address again', async () => {
  run.page = undefined;
  await offerAtLauncher(new URL(env('GHOST_E2E_SITE')).href);
});

// Ghost's export is fetched before the import's task starts, and its posts import in
// well under a second; images its host serves slowly keep the task running long
// enough to be seen.
Given("the test Ghost has a post whose three images its host serves slowly", async () => {
  const base = new URL('../', env('GHOST_E2E_ADMIN'));
  const signIn = (globalThis as any).__ghostSignIn as { email: string; password: string };
  let cookie = '';
  const call = async (method: string, at: string, body: unknown) => {
    const response = await fetch(new URL(`ghost/api/admin/${at}`, base), {
      method, redirect: 'manual', body: JSON.stringify(body),
      headers: { Origin: base.origin, 'Content-Type': 'application/json', ...(cookie && { Cookie: cookie }) },
    });
    const session = response.headers.getSetCookie().find((c) => c.startsWith('ghost-admin-api-session='));
    if (session) cookie = session.split(';')[0];
    if (!response.ok) throw new Error(`${method} ${at}: ${response.status} ${(await response.text()).slice(0, 300)}`);
  };
  await call('POST', 'session/', { username: signIn.email, password: signIn.password });
  const at = await site();
  const html = [1, 2, 3].map((n) => `<p><img src="${at}/slow/${n}.png" alt="Slow ${n}"></p>`).join('');
  await call('POST', 'posts/?source=html', { posts: [{ title: 'Slow pictures', status: 'published', html }] });
  await call('DELETE', 'session/', undefined);
});

Then('a retry is not refused for readers', async () => {
  const folder = run.locked[run.locked.length - 1];
  fs.chmodSync(folder, 0o755);
  // The same question the Ghost door asks before it starts: no list waits for the folder.
  const waiting = await browser.execute(async (at: string) =>
    (window as any).__TAURI_INTERNALS__.invoke('pending_import_members', { folder: at }), folder);
  console.log(`readers waiting for ${path.basename(folder)}: ${JSON.stringify(waiting)}`);
  expect(waiting).toBeNull();
});

When('I bring the test Ghost in to the new folder {string}', async (name: string) => {
  await continueAtLauncher('Ghost');
  run.mark = await watchSignals();
  await onLauncher();
  await bringInTo(folderOf(name));
});

When('{string} is made read-only and I sign in on Ghost\'s page', async (name: string) => {
  const admin = new URL(env('GHOST_E2E_ADMIN'));
  await switchTo('on the admin origin', async () => new URL(await browser.getUrl()).origin === admin.origin, 120_000);
  const panel = await browser.getWindowHandle();
  await ensureWatching();
  lock(folderOf(name));
  await browser.switchToWindow(panel);
  const signIn = (globalThis as any).__ghostSignIn as { email: string; password: string };
  const email = await $('input[name="identification"]');
  await email.waitForDisplayed({ timeout: 60_000 });
  await email.setValue(signIn.email);
  await (await $('input[name="password"]')).setValue(signIn.password);
  await (await $('button[type="submit"]')).click();
});
