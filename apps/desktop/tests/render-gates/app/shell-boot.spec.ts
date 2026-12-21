/**
 * RENDER GATE: the whole desktop shell in a browser. See
 * playwright/shell-boot.config.ts for what it asserts and why here.
 *
 * The page is the shipped `index.html`, its stylesheets and the bundle of
 * `main.ts`; `harness/tauri-stub/shell-ipc.ts` stands in for the backend.
 */
import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { ShellIpc } from './harness/tauri-stub/shell-ipc';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const STUB = (file: string): string => resolve(HERE, 'harness', 'tauri-stub', file);
const IPC = STUB('shell-ipc.ts');
const ASSETS = { '.svg': 'dataurl', '.png': 'dataurl', '.woff': 'dataurl', '.woff2': 'dataurl', '.ttf': 'dataurl' } as const;

const built = buildSync({
  entryPoints: [resolve(ROOT, 'app/main.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
  outdir: 'out',
  logLevel: 'error',
  define: { 'import.meta.env': JSON.stringify({ DEV: false, PROD: true, MODE: 'production' }) },
  loader: ASSETS,
  alias: {
    '@tauri-apps/api/core': IPC,
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/api/webview': IPC,
    '@tauri-apps/api/webviewWindow': IPC,
    '@tauri-apps/api/window': STUB('window.ts'),
    '@tauri-apps/plugin-dialog': IPC,
    '@tauri-apps/plugin-fs': IPC,
    '@tauri-apps/plugin-log': IPC,
    '@tauri-apps/plugin-opener': IPC,
  },
}).outputFiles;
const script = built.find((f) => f.path.endsWith('.js'))!.text;
const sheets = [
  buildSync({ entryPoints: [resolve(ROOT, 'app/style.css')], bundle: true, write: false, logLevel: 'error', loader: ASSETS }).outputFiles[0].text,
  ...built.filter((f) => f.path.endsWith('.css')).map((f) => f.text),
];
const html = readFileSync(resolve(ROOT, 'app/index.html'), 'utf8')
  .replace(/<link rel="stylesheet"[^>]*>/g, '')
  .replace('<script type="module" src="main.ts"></script>', '');

declare global {
  interface Window { __shell: ShellIpc }
}

async function boot(page: Page, neverAnswer: string[] = []): Promise<void> {
  // A real origin: the shell reads localStorage, which an about:blank page refuses.
  await page.route('http://shell.test/**', (route) =>
    route.fulfill({ contentType: 'text/html', body: new URL(route.request().url()).pathname === '/' ? html : '<!doctype html>' }));
  await page.goto('http://shell.test/');
  for (const content of sheets) await page.addStyleTag({ content });
  // What `inTauri()` reads: the shell takes the desktop paths only inside the app.
  await page.evaluate(() => { (window as unknown as { __TAURI__: unknown }).__TAURI__ = { core: {} }; });
  await page.addScriptTag({ content: script });
  await page.evaluate((names) => {
    Object.assign(window.__shell.answers, {
      get_app_config: { language: 'en' },
      take_pending_toasts: () => window.__shell.toasts.splice(0),
      get_installed_plugin_configs: [],
      get_syndicator_plugins: [],
      starter_states: [],
      // This app owns the folder: no other moss is serving it.
      folder_engine: { mode: 'local', preview_port: null, engine_version: null, health_version: null },
    });
    for (const cmd of names) window.__shell.answers[cmd] = () => new Promise(() => {});
    document.dispatchEvent(new Event('DOMContentLoaded'));
  }, neverAnswer);
  await expect.poll(() => page.evaluate(() => window.__shell.calls.some((c) => c.cmd === 'get_app_config'))).toBe(true);
}

const fire = (page: Page, name: string, payload: unknown): Promise<void> =>
  page.evaluate(([n, p]) => window.__shell.fire(n as string, p), [name, payload]);

test('the pencil is not drawn beside the open editor', async ({ page }, testInfo) => {
  await boot(page);
  const pencil = page.locator('#moss-edit-button');
  await expect(pencil).not.toHaveCSS('display', 'none');

  // The pencil opens the editor; the backend then reports the open panel.
  await pencil.evaluate((el: HTMLElement) => el.click());
  await expect.poll(() => page.evaluate(() => window.__shell.calls.some((c) => c.cmd === 'open_editor'))).toBe(true);
  await fire(page, 'moss-event', { kind: 'ActionPanelOpened', payload: { width: 500, title: 'Editor', hides_edit: true, shows_plugin_titlebar: false, is_below_titlebar: false } });
  await expect(pencil).toHaveCSS('display', 'none');
  await page.screenshot({ path: testInfo.outputPath('pencil-beside-editor.png') });

  await fire(page, 'moss-event', { kind: 'ActionPanelClosed' });
  await expect(pencil).not.toHaveCSS('display', 'none');
});

test("under a waiting screen a background toast waits and the answer to the person's own action is drawn on top", async ({ page }, testInfo) => {
  await boot(page);
  // A folder opens and its first build never finishes: the waiting screen holds the window.
  await page.evaluate(() => { window.__shell.answers.build_folder = () => new Promise(() => {}); });
  await fire(page, 'build-config-changed', { folder_path: '/site', target_file: null, folder_name: 'site' });
  await expect(page.locator('#moss-preview-overlay.visible .moss-waiting-screen')).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.__shell.calls.some((c) => c.cmd === 'build_folder'))).toBe(true);

  const toast = (id: string, what: string, user_initiated: boolean): Promise<void> =>
    page.evaluate((payload) => {
      window.__shell.toasts.push({ kind: 'ShowToast', payload });
      window.__shell.fire('app-feedback-pending-preview', null);
    }, { what, severity: 'ShippedDegraded', ack: true, actions: null, duration: null, persistent: true, dismissible: true, id, user_initiated });
  await toast('background', 'A plugin finished', false);
  await toast('send-logs', 'Logs sent', true);

  const drawn = page.locator('.moss-toast');
  await expect(drawn).toHaveCount(1);
  await expect(drawn).toContainText('Logs sent');
  // Drawn where the person can see it: nothing of the waiting screen covers its middle.
  expect(await drawn.evaluate((el) => {
    const box = el.getBoundingClientRect();
    return el.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2));
  })).toBe(true);
  await page.screenshot({ path: testInfo.outputPath('send-logs-over-waiting-screen.png') });
});

type Box = { left: number; right: number; top: number; bottom: number; width: number; height: number };
const boxOf = (page: Page, sel: string): Promise<Box> =>
  page.locator(sel).evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width, height: r.height };
  });

/** Open the editor the way the backend reports it: the panel, then the preview tiled beside it. */
async function setEditor(page: Page, width: number): Promise<void> {
  if (width === 0) {
    await fire(page, 'moss-event', { kind: 'ActionPanelClosed' });
  } else {
    await fire(page, 'moss-event', { kind: 'ActionPanelOpened', payload: { width, title: 'Editor', hides_edit: true, shows_plugin_titlebar: false, is_below_titlebar: false } });
    await fire(page, 'moss-event', { kind: 'PreviewTiling', payload: { tiled: true, inset: width } });
  }
  await expect.poll(() => page.evaluate(() => document.body.getBoundingClientRect().width)).toBe(page.viewportSize()!.width - width);
}

const PLATFORMS = { macos: ['own-titlebar'], 'macos-fullscreen': ['own-titlebar', 'fullscreen-mode'], windows: ['own-titlebar', 'controls-trailing'] };
// The window's floor (MIN_WINDOW_WIDTH, window_controller.rs) up to a wide monitor; the
// editor closed, at its narrowest and wide, where the preview keeps its own 390 px floor.
const WINDOWS = [640, 800, 1024, 1920];
const EDITORS = [0, 390, 600];

test('the edit button and the address pill keep clear of each other, at every width, editor open or closed', async ({ page }, testInfo) => {
  await boot(page);
  await page.locator('#moss-edit-button').evaluate((el: HTMLElement) => el.click());
  for (const [platform, classes] of Object.entries(PLATFORMS)) {
    await page.evaluate((c) => {
      document.body.classList.remove('own-titlebar', 'controls-trailing', 'fullscreen-mode');
      document.body.classList.add(...c);
    }, classes);
    for (const width of WINDOWS) {
      for (const editor of EDITORS) {
        if (editor > 0 && width - editor < 390) continue;
        await page.setViewportSize({ width, height: 600 });
        await setEditor(page, editor);
        const at = `${platform} window=${width} editor=${editor}`;
        const pill = await boxOf(page, '.moss-nav-pill');
        if (editor === 0) {
          const edit = await boxOf(page, '#moss-edit-button');
          expect(edit.width, `edit button renders (${at})`).toBe(36);
          expect(pill.left, `address pill clear of the edit button (${at})`).toBeGreaterThanOrEqual(edit.right + 8 - 0.5);
        } else {
          expect(pill.left, `address pill inside the preview's title row (${at})`).toBeGreaterThanOrEqual(8 - 0.5);
        }
        testInfo.annotations.push({ type: 'pill', description: `${at}: pill ${Math.round(pill.width)} px` });
      }
    }
  }
});

for (const scheme of ['light', 'dark'] as const) {
  test(`a folder in the cloud shows the running grid and says what it waits on, though the plugin listing never answers (${scheme})`, async ({ page }, testInfo) => {
    await page.emulateMedia({ colorScheme: scheme });
    await boot(page, ['get_syndicator_plugins']);
    await page.evaluate(() => { window.__shell.answers.build_folder = () => new Promise(() => {}); });
    await fire(page, 'build-config-changed', { folder_path: '/site', target_file: null, folder_name: 'site', cloud_provider_label: 'iCloud' });
    await fire(page, 'icloud-sync', { folder: '/site', phase: 'materializing', provider: 'icloud', provider_label: 'iCloud', total: 12, remaining: 9, blocking: 9, downloaded: 3 });

    await expect.poll(() => page.evaluate(() => window.__shell.calls.some((c) => c.cmd === 'build_folder'))).toBe(true);
    const screen = page.locator('#moss-preview-overlay.visible .moss-waiting-screen');
    await expect(screen).toBeVisible();
    await expect(screen.locator('.moss-waiting-screen__meter')).toBeVisible();
    await expect(page.locator('#moss-preview-overlay #blueprint-canvas')).toBeVisible();
    await expect(screen).toContainText('iCloud');
    await expect(screen).toContainText('Keep Downloaded');
    await expect(page.locator('#moss-preview-overlay')).not.toContainText('Starting moss');
    await page.screenshot({ path: testInfo.outputPath(`cloud-wait-${scheme}.png`) });
  });
}
