/**
 * Steps for ghost-import.feature. Every value typed or captured (the sign-in,
 * the session cookie) stays in memory; only statuses, hosts and counts print.
 */
import { Given, When, Then } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';
import { execFileSync } from 'child_process';
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { readSignals, watchSignals } from './import-signals.js';
import { visibleWindows, xdotool } from '../helpers/x11.js';

const SESSION_COOKIE = 'ghost-admin-api-session';
const MEMBER_ADDRESSES = ['reader@example.com', 'quiet@example.com'];

function env(name: string): string {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set: run this feature with tests/e2e/journeys/ghost-import.conf.ts`);
  return value;
}
const site = () => new URL(env('GHOST_E2E_SITE'));
const admin = () => new URL(env('GHOST_E2E_ADMIN'));
const signIn = () => (globalThis as any).__ghostSignIn as { email: string; password: string };

const run: { folder?: string; panel?: string; session?: string; logMark?: number; mark?: number; submitted?: number; closed?: number } = {};
const ghostLog = () => filesUnder(env('GHOST_E2E_TMP')).find((f) => f.endsWith('ghost.log'))!;

/** Switch to the first window `matches` accepts, polling until `timeoutMs`. */
async function switchTo(what: string, matches: () => Promise<boolean>, timeoutMs = 60_000): Promise<string> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    for (const handle of await browser.getWindowHandles()) {
      try {
        await browser.switchToWindow(handle);
        if (await matches()) return handle;
      } catch { /* a window closing under us */ }
    }
    await browser.pause(250);
  }
  throw new Error(`no window ${what} within ${timeoutMs / 1000} s`);
}

async function until<T>(what: string, probe: () => Promise<T | undefined | null | false>, timeoutMs = 60_000): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await probe().catch(() => undefined);
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  throw new Error(`${what} within ${timeoutMs / 1000} s`);
}

const doorText = () => browser.execute(() => document.querySelector('#launcher-import .launcher__status')?.textContent ?? '');
const onLauncher = () => switchTo('with the import door', () => browser.execute(() => {
  const form = document.querySelector<HTMLFormElement>('#launcher-import form');
  return !!form && !form.hidden;
}));

function filesUnder(dir: string): string[] {
  return fs.readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile()).map((entry) => path.join(entry.parentPath, entry.name));
}

Given("the launcher's import door shows the test Ghost's address", async () => {
  await onLauncher();
  // The app must run in this run's profile, or its app data is not where the steps look.
  const profile = ['XDG_CONFIG_HOME', 'XDG_DATA_HOME'].map((name) => path.join(env(name), 'host.moss.publisher'));
  await until(`the app to write its profile under ${env('GHOST_E2E_TMP')}`, async () => profile.some((dir) => fs.existsSync(dir)), 30_000);
  const shown = await browser.execute(() => document.querySelector<HTMLInputElement>('#launcher-import input')?.value);
  expect(shown).toBe(site().href);
});

When('I continue', async () => {
  await (await $('#launcher-import button[type=submit]')).click();
});

Then('the door names the site as Ghost and the admin host where sign-in opens', async () => {
  const text = await until('the door to recognise the source', async () => {
    const shown = await doorText();
    return shown.includes('Ghost') ? shown : undefined;
  });
  console.log(`door: ${text}`);
  expect(text).toContain(site().hostname);
  expect(text).toContain(admin().host);
  expect(admin().host).not.toBe(site().host);
});

When('I bring it in to a new folder', async () => {
  run.folder = path.join(env('GHOST_E2E_TMP'), 'imported-site');
  const before = new Set(visibleWindows());
  await (await $('#launcher-import button[type=submit]')).click();
  // The folder picker is GTK's own save dialog: type the new folder's path into its name field.
  // The picker is drawn by the desktop portal's GTK backend, a process of its own;
  // without a window manager, give its window focus by hand.
  const named = (id: string) => { try { return xdotool('getwindowname', id).trim(); } catch { return ''; } };
  const dialog = await until('the folder picker to open', async () =>
    visibleWindows().filter((id) => !before.has(id)).find((id) => named(id)), 30_000);
  await browser.pause(1000);
  console.log(`picker: ${named(dialog)}`);
  xdotool('windowfocus', dialog);
  await browser.pause(300);
  xdotool('key', '--clearmodifiers', 'ctrl+a');
  xdotool('type', '--delay', '25', run.folder);
  xdotool('key', 'Return');
});

/** What each window shows, the door's line and the screen, when a step cannot find what it waits for. */
async function describeWindows(): Promise<void> {
  for (const handle of await browser.getWindowHandles()) {
    try {
      await browser.switchToWindow(handle);
      const url = new URL(await browser.getUrl());
      const door = await doorText().catch(() => '');
      console.log(`window ${url.protocol}//${url.host}${url.pathname}${door ? ` door: ${door}` : ''}`);
    } catch { /* closing */ }
  }
  console.log(`new folder ${fs.existsSync(run.folder!) ? 'exists' : 'missing'}`);
  try { execFileSync('import', ['-window', 'root', path.join(os.tmpdir(), 'ghost-journey-screen.png')], { timeout: 10_000 }); } catch { /* no ImageMagick */ }
}

Then("Ghost's own sign-in page opens in the panel on the admin host", async () => {
  run.panel = await switchTo('on the admin origin', async () => new URL(await browser.getUrl()).origin === admin().origin, 120_000)
    .catch(async (error) => { await describeWindows(); throw error; });
  const url = new URL(await browser.getUrl());
  console.log(`panel: ${url.origin}${url.pathname}`);
  expect(url.host).toBe(admin().host);
  expect(fs.existsSync(run.folder!)).toBe(true);
  // The folder is open in the main window: count what it says from here on.
  run.mark = await watchSignals();
  await browser.switchToWindow(run.panel);
});

Then("the panel refuses to leave the admin's origin", async () => {
  await browser.switchToWindow(run.panel!);
  const away = new URL('/off-origin-probe/', site()).href;
  await browser.execute((to: string) => { window.location.assign(to); }, away);
  await browser.pause(3000);
  const stayed = new URL(await browser.getUrl());
  console.log(`navigation to ${new URL(away).origin} refused; panel still at ${stayed.origin}`);
  expect(stayed.origin).toBe(admin().origin);
});

When("I sign in on Ghost's page", async () => {
  await browser.switchToWindow(run.panel!);
  run.logMark = fs.readFileSync(ghostLog(), 'utf8').length;
  const email = await $('input[name="identification"]');
  await email.waitForDisplayed({ timeout: 60_000 });
  await email.setValue(signIn().email);
  await (await $('input[name="password"]')).setValue(signIn().password);
  await (await $('button[type="submit"]')).click();
  run.submitted = Date.now();
  // The app reads the cookie, exports and closes the panel within seconds;
  // read it from WebKit first, so the old session can be tried after it ends.
  const cookie = await until('Ghost to set its session cookie', async () => {
    const cookies = await browser.getCookies([SESSION_COOKIE]);
    return cookies.find((c) => c.value);
  }, 30_000);
  run.session = cookie.value;
  console.log(`session cookie set for ${cookie.domain} (httpOnly ${cookie.httpOnly})`);
  (globalThis as any).__ghostCookieDomain = cookie.domain;
  await until('the sign-in panel to close', async () => !(await browser.getWindowHandles()).includes(run.panel!), 120_000);
  run.closed = Date.now();
});

// The row while the slow images download; the times say how long the export
// before the task leaves the person with no signal.
Then("the progress panel shows the import's row while its images download, and nothing else speaks", async () => {
  const running = (rows: string[]) => rows.filter((row) => row.includes(`Importing from ${site().hostname}`));
  const signals = await until("the import's row in the progress panel", async () => {
    const now = await readSignals(run.mark!);
    return running(now.rowsNow).length ? now : undefined;
  }, 30_000).catch(async (error) => {
    console.log(`no running row: ${JSON.stringify(await readSignals(run.mark!))}`);
    throw error;
  });
  const firstWire = run.mark! + Math.min(...signals.wires.map((wire) => Number(wire.split(' ')[0])));
  console.log(`ghost timing: sign-in submitted → panel closed ${run.closed! - run.submitted!} ms, panel closed → first running wire ${firstWire - run.closed!} ms`);
  console.log(`running: ${JSON.stringify(signals)}`);
  expect(running(signals.rowsNow)).toHaveLength(1);
  expect(signals.toasts).toEqual([]);
  expect(signals.notices).toEqual([]);
});

Then("WebKit holds Ghost's session cookie for the admin host", async () => {
  expect(String((globalThis as any).__ghostCookieDomain).replace(/^\./, '')).toBe(admin().hostname);
});

Then("the site's posts are imported into the new folder", async () => {
  const folder = run.folder!;
  const pages = await until('the posts to arrive in the new folder', async () => {
    const found = fs.existsSync(folder) ? filesUnder(folder).filter((f) => f.endsWith('.md')) : [];
    return found.some((f) => fs.readFileSync(f, 'utf8').includes('A public post')) ? found : undefined;
  }, 180_000);
  console.log(`folder: ${pages.map((p) => path.relative(folder, p)).sort().join(', ')}`);
  const text = (title: string) => pages.map((p) => fs.readFileSync(p, 'utf8')).find((t) => t.includes(`title: ${title}`) || t.includes(`title: "${title}"`));
  expect(text('For subscribers')).toMatch(/members: (subscribers|"subscribers")/);
  expect(text('For paying readers')).toMatch(/members: (paid|"paid")/);
  for (const file of filesUnder(folder)) {
    // The build's own output serves a members.json of its own; no reader file is copied in.
    if (!path.relative(folder, file).startsWith('.moss/build')) expect(path.basename(file)).not.toMatch(/^members\.(json|csv)$/);
    const bytes = fs.readFileSync(file, 'latin1');
    for (const address of MEMBER_ADDRESSES) expect(bytes.includes(address)).toBe(false);
  }
});

Then("the progress panel showed the import's row, which ended with no notice", async () => {
  await browser.pause(1500);
  const signals = await readSignals(run.mark!);
  console.log(`signals since the sign-in page opened: ${JSON.stringify(signals)}`);
  expect(signals.rows.some((row) => row.includes(`Importing from ${site().hostname}`))).toBe(true);
  expect(signals.rowsNow.filter((row) => row.includes('Importing from'))).toEqual([]);
  expect(signals.notices).toEqual([]);
});

Then('no other toast spoke for the import', async () => {
  const signals = await readSignals(run.mark!);
  expect(signals.toasts.filter((toast) => !toast.includes('readers are waiting'))).toEqual([]);
});

Then("the folder's readers are waiting, and the count is shown", async () => {
  const toast = await until('the waiting readers to be shown', async () => {
    for (const handle of await browser.getWindowHandles()) {
      try {
        await browser.switchToWindow(handle);
        const line = await browser.execute(() => Array.from(document.querySelectorAll('.moss-toast-message'))
          .map((el) => el.textContent ?? '').find((l) => l.includes('readers are waiting')));
        if (line) return line;
      } catch { /* closing */ }
    }
    return undefined;
  }, 60_000);
  console.log(`shown: ${toast}`);
  expect(toast).toContain('2 readers are waiting');
  // The door's own question reads the same list.
  const report = await browser.execute(async (folder: string) =>
    (window as any).__TAURI_INTERNALS__.invoke('pending_import_members', { folder }), run.folder!) as { readers: number } | null;
  expect(report?.readers).toBe(2);
  const imports = path.join(env('XDG_DATA_HOME'), 'host.moss.publisher', 'imports');
  const lists = fs.readdirSync(imports);
  expect(lists).toHaveLength(1);
  const kept = filesUnder(path.join(imports, lists[0])).map((f) => path.relative(path.join(imports, lists[0]), f));
  console.log(`app data: one list (${kept.map((f) => f.replace(/^[0-9a-f-]{36}/, '<engine>')).sort().join(', ')})`);
  expect(kept).toContain('pending.json');
  expect(kept.some((f) => f.endsWith('/members.json'))).toBe(true);
  const cache = path.join(env('XDG_CACHE_HOME'), 'host.moss.publisher');
  expect(fs.existsSync(cache) ? filesUnder(cache).filter((f) => /members\.(json|csv)$/.test(f)) : []).toEqual([]);
});

Then("Ghost's session is ended", async () => {
  // The script ends its own seeding session before the run; only a DELETE after the sign-in counts.
  const ended = await until('Ghost to log the session DELETE after the sign-in', async () =>
    fs.readFileSync(ghostLog(), 'utf8').slice(run.logMark).replace(/\x1b\[[0-9;]*m/g, '').split('\n')
      .find((l) => l.includes('DELETE') && l.includes('/ghost/api/admin/session/')), 30_000);
  console.log(`ghost: ${ended.replace(/\s+/g, ' ').trim()}`);
  expect(ended).toMatch(/\b204\b/);
  const replay = await fetch(new URL('api/admin/users/me/', admin()), {
    headers: { Origin: admin().origin, Cookie: `${SESSION_COOKIE}=${run.session}` },
    redirect: 'manual',
  });
  console.log(`old session cookie replayed: ${replay.status}`);
  expect([401, 403]).toContain(replay.status);
  // Known residue: on Linux clear_cookies_for_domains cannot delete an httpOnly cookie.
  const stores = [env('XDG_DATA_HOME'), env('XDG_CACHE_HOME')].flatMap((dir) => filesUnder(dir)).filter((f) => /cookie/i.test(path.basename(f)));
  if (!stores.length) console.log('cookie store: none found under the run profile');
  for (const store of stores) {
    let rows: string;
    try {
      rows = execFileSync('python3', ['-I', '-c',
        'import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); print("\\n".join(f"{h} {n}" for h,n in c.execute("select host,name from moz_cookies where name=?", (sys.argv[2],))))',
        store, SESSION_COOKIE], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
    } catch {
      console.log(`cookie store ${path.relative(env('GHOST_E2E_TMP'), store)}: present, not readable as a cookie table while the app runs`);
      continue;
    }
    console.log(`cookie store ${path.relative(env('GHOST_E2E_TMP'), store)}: ${rows ? `residue: ${rows}` : 'no Ghost session cookie'}`);
  }
});
