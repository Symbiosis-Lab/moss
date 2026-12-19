import { spawn, spawnSync, ChildProcess } from 'child_process';
import * as ports from 'port-authority';
import * as path from 'path';
import * as os from 'os';
import * as fs from 'fs';
import { fileURLToPath } from 'url';
import { APP_BINARY } from './helpers/preview-switch';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

let tauriDriver: ChildProcess;

/** The tauri-driver this session started, so a config can stop its group by PID. */
export const tauriDriverPid = (): number | undefined => tauriDriver?.pid;

// tauri-driver proxies WebDriver on DRIVER_PORT and spawns a WebKitWebDriver
// child on NATIVE_PORT which launches the app. These are tauri-driver's defaults;
// we wait on both so readiness/teardown key off the real native end, not just
// tauri-driver's own HTTP (see beforeSession/afterSession).
const DRIVER_PORT = 4444;
const NATIVE_PORT = 4445;

// On Windows the rig (scripts/windows-vm/e2e.sh) installs moss and passes the
// paths in; tauri-driver there fronts msedgedriver instead of WebKitWebDriver.
const isWindows = process.platform === 'win32';

// Use shared fixtures from CLI testing (consolidated fixtures)
const TEST_SITE = path.resolve(__dirname, '../fixtures/basic-site/input');
const encodedPath = encodeURIComponent(TEST_SITE).replace(/%2F/g, '/');

// Build absolute paths for feature files and step definitions
const featuresPattern = path.join(__dirname, 'features', '**', '*.feature');
const stepDefinitionsPath = path.join(__dirname, 'step-definitions', '**', '*.ts');

export const config: WebdriverIO.Config = {
  specs: [featuresPattern],
  // Exclude feature files that are entirely skipped to prevent port conflicts
  // when multiple workers try to start tauri-driver on the same port
  exclude: [
    path.join(__dirname, 'features', 'preview-init.feature'),
  ],
  maxInstances: 1,

  // Connect to tauri-driver on port 4444
  hostname: 'localhost',
  port: 4444,

  capabilities: [{
    'tauri:options': {
      application: APP_BINARY,
      // msedgedriver turns every arg into a `--` switch, so on Windows the
      // site is opened from the launcher in `before` instead.
      args: isWindows ? [] : [`moss://deploy?path=${encodedPath}`],
    },
  } as WebdriverIO.Capabilities],

  reporters: ['spec'],
  framework: 'cucumber',

  cucumberOpts: {
    require: [stepDefinitionsPath],
    timeout: 120000, // 2 minutes for compilation
    // Skip tests that require external services:
    // - @requires-oracle: no test oracle environment available
    // - @requires-stripe: only in CI when STRIPE_CONFIGURED is set
    tagExpression: (() => {
      const isCI = process.env.CI || process.env.E2E_TEST_MODE;
      const stripeConfigured = process.env.STRIPE_CONFIGURED === 'true';
      const excludes: string[] = [];

      // Always skip @skip and @requires-oracle
      excludes.push('not @skip');
      excludes.push('not @requires-oracle');

      if (isCI && !stripeConfigured) {
        console.log('[wdio] Stripe not configured - skipping @requires-stripe tests');
        excludes.push('not @requires-stripe');
      } else if (isCI) {
        console.log('[wdio] Stripe configured - running @requires-stripe tests');
      }

      const expr = excludes.join(' and ');
      if (expr) console.log(`[wdio] Tag filter: ${expr}`);
      return expr;
    })(),
  },

  // Build app before tests (skip if already built by CI)
  onPrepare: () => {
    if (isWindows) {
      if (!fs.existsSync(APP_BINARY)) throw new Error(`MOSS_E2E_APP is not an installed moss.exe: '${APP_BINARY}'`);
      return;
    }
    if (fs.existsSync(APP_BINARY)) {
      console.log('Tauri app already built, skipping build step');
      return;
    }

    console.log('Building Tauri app for E2E tests...');
    const result = spawnSync('npm', ['run', 'build'], {
      stdio: 'inherit',
      shell: true,
    });
    if (result.status !== 0) {
      throw new Error('Failed to build Tauri app');
    }
    console.log('Tauri app built successfully');
  },

  // Windows: open the test site the way the launcher's own list does, and wait
  // for its window; cucumber's Before picks it. Not awaited inside the page:
  // the first build can outlast the script timeout.
  before: async () => {
    if (!isWindows) return;
    await browser.execute((site: string) => {
      (window as any).__TAURI_INTERNALS__
        .invoke('launcher_open_recent_folder', { folderPath: site })
        .catch((e: unknown) => console.error(e));
    }, TEST_SITE);
    await browser.waitUntil(async () => (await browser.getWindowHandles()).length > 1, { timeout: 120_000, interval: 500, timeoutMsg: 'the test site never opened a window' });
  },

  // Start a fresh tauri-driver before each session.
  //
  // Sessions run sequentially (maxInstances: 1); each spawns its own driver and
  // afterSession reaps the whole process tree. The failure this guards against:
  // tauri-driver has no Linux job-object cleanup, so a bare parent kill can leak
  // its WebKitWebDriver child + the launched app, whose orphans accumulate and
  // wedge NATIVE_PORT — new sessions then hang on POST /session
  // (UND_ERR_HEADERS_TIMEOUT). We therefore key readiness/teardown off the real
  // native port, not tauri-driver's own /status (which answers before the native
  // driver is up — tauri-apps/tauri#3576).
  beforeSession: async (_config, _capabilities, specs) => {
    // new-page.feature proves a rename asks for its own rebuild, which only
    // shows with the file watcher blind and the sweep's tick beyond the run.
    const blindWatch = specs.some((s) => s.endsWith('new-page.feature'))
      ? { MOSS_TEST_WATCH_BLIND: '1', MOSS_TEST_SWEEP_TICK_MS: '600000' }
      : {};
    const driverPath = isWindows
      ? process.env.MOSS_E2E_TAURI_DRIVER ?? ''
      : path.resolve(os.homedir(), '.cargo', 'bin', 'tauri-driver');
    const driverArgs = isWindows ? ['--native-driver', process.env.MOSS_E2E_NATIVE_DRIVER ?? ''] : [];

    // A crashed prior session must not leave either port held.
    await ports.waitUntilFree(DRIVER_PORT, { timeout: 10000 }).catch(() => {});
    await ports.waitUntilFree(NATIVE_PORT, { timeout: 10000 }).catch(() => {});

    console.log(`Starting tauri-driver from: ${driverPath}`);
    tauriDriver = spawn(driverPath, driverArgs, {
      // Own process group so afterSession can group-kill the driver, its
      // WebKitWebDriver child, and the app it launches. Windows has no process
      // groups; afterSession kills the tree by PID instead.
      detached: !isWindows,
      stdio: ['pipe', 'pipe', 'pipe'],
      env: {
        ...process.env, // Inherit all environment variables including MOSS_ORACLE_URL
        // Under xvfb there is no GPU: force WebKit off the DMABUF/DRI3 and
        // accelerated-compositing paths, which otherwise emit
        // "DRI3 error: Could not get DRI3 device" and intermittently hang
        // session creation. https://v2.tauri.app/develop/debug/linux-graphics/
        WEBKIT_DISABLE_DMABUF_RENDERER: '1',
        WEBKIT_DISABLE_COMPOSITING_MODE: '1',
        ...blindWatch,
      },
    });

    tauriDriver.stdout?.on('data', (data) => {
      console.log(`[tauri-driver stdout]: ${data}`);
    });

    tauriDriver.stderr?.on('data', (data) => {
      console.log(`[tauri-driver stderr]: ${data}`);
    });

    tauriDriver.on('error', (error) => {
      console.error(`[tauri-driver error]: ${error.message}`);
    });

    // Real readiness: wait until the native WebKitWebDriver (NATIVE_PORT) is
    // actually listening, not just tauri-driver's own HTTP on DRIVER_PORT.
    console.log('Waiting for tauri-driver (native port) to be ready...');
    await ports.waitUntilBusy(NATIVE_PORT, { timeout: 20000 });
    await ports.waitUntilBusy(DRIVER_PORT, { timeout: 20000 });
    console.log('tauri-driver ready (native port listening)');
  },

  // Tear down the whole driver process tree after each session.
  afterSession: async () => {
    const pid = tauriDriver?.pid;
    console.log('Cleaning up tauri-driver...');
    if (isWindows) {
      // By PID, never by image name: another session's moss may share the VM.
      if (pid) spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore' });
    } else if (pid) {
      // SIGTERM the process GROUP (negative pid): tauri-driver's own SIGTERM
      // handler kills its WebKitWebDriver child, and the group signal also
      // reaches the app it launched. Then SIGKILL sweeps any straggler.
      // (Do NOT SIGKILL the parent directly — that skips tauri-driver's handler
      // and orphans the native driver.)
      try { process.kill(-pid, 'SIGTERM'); } catch { /* already gone */ }
      await new Promise((resolve) => setTimeout(resolve, 1500));
      try { process.kill(-pid, 'SIGKILL'); } catch { /* already gone */ }
    }
    if (!isWindows) {
      // Idempotent safety net for anything that escaped the group.
      spawnSync('pkill', ['-f', 'WebKitWebDriver'], { stdio: 'ignore' });
      // Anchored: `target/release/moss` alone also matches `target/release/moss-cli`,
      // which the carrier falsifier spawns — on a shared box that is a sibling
      // worktree's run killed by this one's cleanup.
      spawnSync('pkill', ['-f', 'target/release/moss$'], { stdio: 'ignore' });
    }
    // Real barrier (replaces the fixed sleep): the next session must find both
    // ports actually released before it spawns a fresh driver.
    console.log('tauri-driver killed, waiting for ports to release...');
    await ports.waitUntilFree(DRIVER_PORT, { timeout: 10000 }).catch(() => {});
    await ports.waitUntilFree(NATIVE_PORT, { timeout: 10000 }).catch(() => {});
  },
};
