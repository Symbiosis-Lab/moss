#!/usr/bin/env node
// Re-shoots the two pictures of the moss window on How moss works (site/assets/app/preview-window.<lang>.<theme>.webp
// and channel-bar.<theme>.webp) from the desktop app's own shell: app/index.html, app/style.css and the bundle of
// app/main.ts, over the render gates' stand-in for the backend. The preview area shows a page built by MOSS_BIN from
// a small sample folder; the channel icons are the ones the app resolves for a channel (the built-in email icon
// and the Mastodon logo under site/assets/providers). The window is shot in native full screen, where macOS
// hides its own window controls and the shell leaves no room for them.
// Usage: MOSS_BIN=target/debug/moss-cli node scripts/capture-app-window-stills.mjs   (needs cwebp)
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '..');
const DESKTOP = join(REPO, 'apps/desktop');
const OUT = join(REPO, 'site/assets/app');
const STUB = (file) => join(DESKTOP, 'tests/render-gates/app/harness/tauri-stub', file);
const { buildSync } = createRequire(join(DESKTOP, 'package.json'))('esbuild');

const EMAIL_ICON = readFileSync(join(REPO, 'crates/moss-build/src/plugins/registry.rs'), 'utf8').match(/const EMAIL_ICON_SVG: &str = r#"(.*?)"#;/s)[1];
const MASTODON_ICON = readFileSync(join(REPO, 'site/assets/providers/mastodon.svg'), 'utf8');

// One sample folder per language: [folder, page for the preview, page for the channel bar].
const SAMPLES = {
  en: { site: { 'index.md': ['William Blake', 'Songs of Experience.'],
      'Songs of Experience/The Tyger.md': ['The Tyger', 'Tyger Tyger, burning bright,\nIn the forests of the night;\nWhat immortal hand or eye,\nCould frame thy fearful symmetry?\n\nIn what distant deeps or skies.'],
      'Songs of Experience/The Sick Rose.md': ['The Sick Rose', 'O Rose thou art sick.\nThe invisible worm,\nThat flies in the night\nIn the howling storm:', '1794-06'] },
    preview: '/songs-of-experience/the-tyger/', bar: '/songs-of-experience/the-sick-rose/', title: 'The Tyger' },
  'zh-hans': { site: { 'index.md': ['八大山人', '画。'], '画/个山小像.md': ['个山小像', '个山小像。甲寅蒲节后二日，遇老友黄安平，为余写此。时年四十有九。'] },
    preview: '/画/个山小像/', title: '个山小像' },
  'zh-hant': { site: { 'index.md': ['八大山人', '畫。'], '畫/個山小像.md': ['個山小像', '個山小像。甲寅蒲節後二日，遇老友黃安平，為餘寫此。時年四十有九。'] },
    preview: '/畫/個山小像/', title: '個山小像' },
};

// The shell as the shell-boot render gate boots it.
const ASSETS = { '.svg': 'dataurl', '.png': 'dataurl', '.woff': 'dataurl', '.woff2': 'dataurl', '.ttf': 'dataurl' };
const built = buildSync({
  entryPoints: [join(DESKTOP, 'app/main.ts')], bundle: true, format: 'iife', platform: 'browser', target: 'safari15', write: false,
  outdir: 'out', logLevel: 'error', define: { 'import.meta.env': JSON.stringify({ DEV: false, PROD: true, MODE: 'production' }) }, loader: ASSETS,
  alias: {
    '@tauri-apps/api/core': STUB('shell-ipc.ts'), '@tauri-apps/api/event': STUB('event.ts'), '@tauri-apps/api/webview': STUB('shell-ipc.ts'),
    '@tauri-apps/api/webviewWindow': STUB('shell-ipc.ts'), '@tauri-apps/api/window': STUB('window.ts'), '@tauri-apps/plugin-dialog': STUB('shell-ipc.ts'),
    '@tauri-apps/plugin-fs': STUB('shell-ipc.ts'), '@tauri-apps/plugin-log': STUB('shell-ipc.ts'), '@tauri-apps/plugin-opener': STUB('shell-ipc.ts'),
  },
}).outputFiles;
const script = built.find((f) => f.path.endsWith('.js')).text;
const sheets = [
  buildSync({ entryPoints: [join(DESKTOP, 'app/style.css')], bundle: true, write: false, logLevel: 'error', loader: ASSETS }).outputFiles[0].text,
  ...built.filter((f) => f.path.endsWith('.css')).map((f) => f.text),
];
const html = readFileSync(join(DESKTOP, 'app/index.html'), 'utf8').replace(/<link rel="stylesheet"[^>]*>/g, '').replace('<script type="module" src="main.ts"></script>', '');

const scratch = mkdtempSync(join(tmpdir(), 'app-window-stills-'));
const servers = {};
for (const [lang, sample] of Object.entries(SAMPLES)) {
  const dir = join(scratch, lang);
  for (const [file, [title, body, date]] of Object.entries(sample.site)) {
    mkdirSync(dirname(join(dir, file)), { recursive: true });
    writeFileSync(join(dir, file), `---\ntitle: ${title}\n${date ? `date: ${date}\n` : ''}---\n\n${body}\n`);
  }
  const out = JSON.parse(execFileSync(process.env.MOSS_BIN || 'moss', ['build', dir, '--no-plugins', '--json'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }).trim().split('\n').pop()).output;
  servers[lang] = await resolveBaseURL(undefined, { root: out });
}

const { chromium } = await loadPlaywright();
const browser = await chromium.launch();
try {
  const shots = [...Object.keys(SAMPLES).map((lang) => ({ lang, figure: 'preview-window' })), { lang: 'en', figure: 'channel-bar' }];
  for (const { lang, figure } of shots) for (const scheme of ['light', 'dark']) {
    const sample = SAMPLES[lang];
    const bar = figure === 'channel-bar';
    const context = await browser.newContext({ viewport: { width: 460, height: 400 }, deviceScaleFactor: 2, colorScheme: scheme, reducedMotion: 'reduce' });
    const page = await context.newPage();
    // A real origin for the shell, and the sample site on a name of its own, which a browser lets a page frame.
    await page.route('http://127.0.0.1:8899/**', (route) => route.fulfill({ contentType: 'text/html', body: new URL(route.request().url()).pathname === '/' ? html : '<!doctype html>' }));
    await page.route('http://sample.test/**', async (route) => route.fulfill({ response: await page.request.fetch(new URL(new URL(route.request().url()).pathname, servers[lang].baseURL).href) }));
    await page.goto('http://127.0.0.1:8899/');
    for (const content of sheets) await page.addStyleTag({ content });
    await page.addStyleTag({ content: '#moss-preview-overlay, .moss-waiting-screen { display: none !important }' });
    await page.evaluate(() => { window.__TAURI__ = { core: {} }; });
    await page.addScriptTag({ content: script });
    await page.evaluate(([language, withChannels, email, mastodon]) => {
      Object.assign(window.__shell.answers, {
        get_app_config: { language }, take_pending_toasts: () => window.__shell.toasts.splice(0), get_installed_plugin_configs: [], get_syndicator_plugins: [], starter_states: [],
        folder_engine: { mode: 'local', preview_port: null, engine_version: null, health_version: null }, build_folder: 'http://127.0.0.1:1/',
      });
      if (withChannels) Object.assign(window.__shell.answers, {
        get_syndicator_plugins: [
          { name: 'email', version: '1.0.0', description: null, icon_path: null, domain: null, login_capable: false, display_name: 'Email' },
          { name: 'mastodon', version: '1.0.0', description: null, icon_path: null, domain: 'mastodon.social', login_capable: true, display_name: 'Mastodon' },
        ],
        get_channel_icon: ({ channelId }) => (channelId === 'email' ? email : mastodon),
      });
      document.dispatchEvent(new Event('DOMContentLoaded'));
    }, [lang, bar, EMAIL_ICON, MASTODON_ICON]);
    await page.waitForFunction(() => window.__shell.calls.some((c) => c.cmd === 'get_app_config'));
    await page.evaluate(() => window.__shell.fire('build-config-changed', { folder_path: '/site', target_file: null, folder_name: 'site' }));
    await page.waitForTimeout(2500);
    // The folder is open and its build done: the shell's waiting screen and progress strip are out of the way, in native
    // full screen (no window controls, so no room kept for them), the page title in the address pill.
    await page.evaluate(([url, title, theme]) => {
      document.body.classList.remove('home-gate-active', 'owns-caption', 'controls-trailing', 'platform-windows', 'platform-linux');
      document.body.classList.add('fullscreen-mode');
      document.querySelector('.moss-progress-panel')?.classList.add('closed');
      document.querySelector('.moss-progress-seam').style.display = 'none';
      if (theme === 'dark') document.documentElement.setAttribute('data-theme', 'dark');
      document.getElementById('moss-preview-iframe').src = url;
      const label = document.getElementById('moss-url-text');
      label.textContent = title;
      label.dataset.mode = 'title';
    }, [`http://sample.test${bar ? sample.bar : sample.preview}`, bar ? 'The Sick Rose' : sample.title, scheme]);
    await page.waitForTimeout(2500);
    const png = join(scratch, `${figure}.${lang}.${scheme}.png`);
    await page.screenshot({ path: png });
    const name = bar ? `channel-bar.${scheme}.webp` : `preview-window.${lang}.${scheme}.webp`;
    execFileSync('cwebp', ['-quiet', '-q', '85', png, '-o', join(OUT, name)]);
    await context.close();
  }
} finally {
  await browser.close();
  await Promise.all(Object.values(servers).map((s) => s.close()));
  rmSync(scratch, { recursive: true, force: true });
}
