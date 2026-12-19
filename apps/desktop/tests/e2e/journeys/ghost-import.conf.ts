/**
 * Every import door in the real app window, and the signed-in Ghost import, against a throwaway
 * Ghost on loopback with its admin on a second origin (127.0.0.1 and
 * localhost). Linux only (tauri-driver); it is not part of the main suite
 * because it needs that Ghost.
 *
 * Only a debug build signs in over plain http to loopback, so it runs the
 * debug binary with the frontend embedded:
 *
 *   pnpm exec tauri build --debug --no-bundle
 *   GHOST_NODE=<a Node 22 or 24> \
 *     xvfb-run --auto-servernum --server-args="-screen 0 1280x1024x24" dbus-run-session -- \
 *     npx tsx node_modules/@wdio/cli/bin/wdio.js run tests/e2e/journeys/ghost-import.conf.ts
 *
 * The session bus goes inside the display: the folder picker is the desktop
 * portal's, which the bus starts, and it draws on the display it inherits.
 *
 * The other doors import from a site the steps serve on loopback. Set
 * IMPORT_E2E_SHOTS to a folder to keep a screenshot of each door's ends.
 *
 * Credentials are read from the Ghost script's output into memory, never
 * logged: wdio logs only errors here, since its command log prints typed values.
 */
import { spawn, type ChildProcess } from 'child_process';
import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { fileURLToPath } from 'url';
import { config as base, tauriDriverPid } from '../wdio.conf.js';

const APP = '../../target/debug/moss';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, '../../..');

let ghost: ChildProcess | null = null;

/** Start the test Ghost and read where it serves and its sign-in from its output. */
async function startGhost(tmp: string): Promise<Record<string, string>> {
  ghost = spawn(process.execPath, [path.join(ROOT, 'scripts/dev/ghost-test-site.mjs'), '--admin-elsewhere'], {
    // TMPDIR puts Ghost's content (and its request log) where the steps can read it.
    env: { GHOST_TEST_CACHE: path.join(os.tmpdir(), 'moss-ghost-test-site'), ...process.env, TMPDIR: tmp },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const fields: Record<string, string> = {};
  let errors = '';
  ghost.stderr!.on('data', (chunk) => { errors += chunk; });
  await new Promise<void>((resolve, reject) => {
    let pending = '';
    const timer = setTimeout(() => reject(new Error('the test Ghost did not start within 10 minutes')), 600_000);
    ghost!.once('exit', (code) => { clearTimeout(timer); reject(new Error(`the test Ghost exited (${code}): ${errors.slice(-2000)}`)); });
    ghost!.stdout!.on('data', (chunk) => {
      pending += chunk;
      const lines = pending.split('\n');
      pending = lines.pop() ?? '';
      for (const line of lines) {
        const field = /^(Site|Sign in|Email|Password)\s+(\S+)$/.exec(line);
        if (field) fields[field[1]] = field[2];
        else if (line.trim()) console.log(`[ghost] ${line}`);
        if (line.startsWith('Ctrl-C stops it')) { clearTimeout(timer); resolve(); }
      }
    });
  });
  return fields;
}

export const config: WebdriverIO.Config = {
  ...base,
  specs: [path.join(__dirname, 'ghost-import.feature')],
  exclude: [],
  logLevel: 'error',
  cucumberOpts: {
    ...base.cucumberOpts,
    require: [path.join(__dirname, 'ghost-import.steps.ts'), path.join(__dirname, 'import-doors.steps.ts')],
    retry: 0,
    timeout: 600_000,
    tagExpression: '',
  },

  onPrepare: async (_config, capabilities) => {
    if (!fs.existsSync(path.join(ROOT, APP))) throw new Error(`build ${APP} first: pnpm exec tauri build --debug --no-bundle`);
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'ghost-journey-'));
    const fields = await startGhost(tmp);
    // The app keeps its settings, app data and cookie store here, not in the machine's profile.
    for (const dir of ['config', 'data', 'cache']) fs.mkdirSync(path.join(tmp, dir));
    Object.assign(process.env, {
      GHOST_E2E_TMP: tmp,
      GHOST_E2E_SITE: fields['Site'],
      GHOST_E2E_ADMIN: fields['Sign in'],
      GHOST_E2E_SIGN_IN: JSON.stringify({ email: fields['Email'], password: fields['Password'] }),
      XDG_CONFIG_HOME: path.join(tmp, 'config'),
      XDG_DATA_HOME: path.join(tmp, 'data'),
      XDG_CACHE_HOME: path.join(tmp, 'cache'),
      MOSS_IMPORT_ALLOW_LOOPBACK: '1',
    });
    console.log(`[ghost] site ${fields['Site']} · admin ${fields['Sign in']}`);
    const caps = (capabilities as WebdriverIO.Capabilities[])[0] as Record<string, any>;
    caps['tauri:options'] = { application: `./${APP}`, args: [`moss://import?from=${encodeURIComponent(fields['Site'])}`] };
  },

  // The sign-in stays in the worker's memory; the app it launches never inherits it.
  beforeSession: async (...args) => {
    (globalThis as any).__ghostSignIn = JSON.parse(process.env.GHOST_E2E_SIGN_IN ?? '{}');
    delete process.env.GHOST_E2E_SIGN_IN;
    await (base.beforeSession as (...a: unknown[]) => Promise<void>)(...args);
  },

  // The main suite's teardown also kills by name; on a shared machine this one
  // stops only the driver group it started.
  afterSession: async () => {
    const driver = tauriDriverPid();
    if (driver) {
      try { process.kill(-driver, 'SIGTERM'); } catch { /* gone */ }
      await new Promise((resolve) => setTimeout(resolve, 1500));
      try { process.kill(-driver, 'SIGKILL'); } catch { /* gone */ }
    }
  },

  onComplete: async () => {
    if (ghost && ghost.exitCode === null) {
      const exited = new Promise((resolve) => ghost!.once('exit', resolve));
      ghost.kill('SIGTERM');
      await exited;
    }
    const tmp = process.env.GHOST_E2E_TMP;
    if (!tmp) return;
    // The app's own logs outlive the run's profile, for reading a failure.
    const keep = process.env.GHOST_E2E_KEEP_LOGS;
    if (keep) {
      for (const dir of ['config', 'data', 'cache']) {
        for (const entry of fs.readdirSync(path.join(tmp, dir), { recursive: true, withFileTypes: true })) {
          if (entry.isFile() && entry.name.endsWith('.log')) fs.cpSync(path.join(entry.parentPath, entry.name), path.join(keep, `${dir}-${entry.name}`));
        }
      }
    }
    fs.rmSync(tmp, { recursive: true, force: true });
  },
};
