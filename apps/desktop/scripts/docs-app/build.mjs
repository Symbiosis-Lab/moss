// Builds the app surfaces the docs show live: site/home/ui/app-window.html, the moss window
// (window.ts) from the shell markup and stylesheets moss ships; site/home/ui/app-settings.html,
// its Settings for the Plugins page (settings.ts); and site/home/ui/app-composer.html, the email
// composer (composer.ts) in the editor's stylesheet; and site/home/ui/app-analytics.html, the
// Analytics tab (analytics.ts). `node apps/desktop/scripts/docs-app/build.mjs` writes all four;
// scripts/check-demo-fresh.mjs imports buildWindow(), buildComposer() and buildAnalytics() and compares.
import { buildSync } from 'esbuild';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { lastChange, MANIFEST } from '../../../../packages/moss-ui/scripts/build-demo.mjs';
import { allSheets, DESKTOP, dividerHtml, extractBalanced, indexHtml, railHtml, SHEET_SOURCES, shellSheets, titlebarHtml } from './shell-parts.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '../../../..');
export const WINDOW_FILE = 'site/home/ui/app-window.html';
export const COMPOSER_FILE = 'site/home/ui/app-composer.html';
export const SETTINGS_FILE = 'site/home/ui/app-settings.html';
export const ANALYTICS_FILE = 'site/home/ui/app-analytics.html';

// The preview pane as shipped, less the launch screen and the script that titles it.
let previewHtml = extractBalanced(indexHtml, '<div class="moss-preview-container"');
previewHtml = previewHtml
  .replace(extractBalanced(previewHtml, '<div id="moss-preview-overlay"'), '')
  .replace(/<script>[\s\S]*?<\/script>/g, '')
  .replace(/<!--[\s\S]*?-->/g, '');

const shellHtml = [
  `<div class="moss-app">${titlebarHtml}${previewHtml}${railHtml}</div>`,
  '<iframe id="moss-docs-editor" class="moss-docs-editor" title=""></iframe>',
  dividerHtml,
].join('\n').replace(/<!--[\s\S]*?-->/g, '');

const stub = (f) => resolve(HERE, '../../tests/render-gates/app/harness/tauri-stub', f);
const bundle = (entry, define = {}) => buildSync({
  entryPoints: [resolve(HERE, entry)],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  minify: true,
  legalComments: 'none',
  loader: { '.css': 'empty', '.md': 'text' },
  define: { 'import.meta.env.DEV': 'false', ...define },
  alias: {
    '@tauri-apps/api/core': stub('core.ts'),
    '@tauri-apps/api/event': stub('event.ts'),
    '@tauri-apps/plugin-log': stub('plugin.ts'),
    '@tauri-apps/plugin-opener': stub('plugin.ts'),
  },
  metafile: true,
  write: false,
});
const { outputFiles, metafile } = bundle('window.ts', { __SHELL_HTML__: JSON.stringify(shellHtml) });
const script = outputFiles[0].text;

const sheetsCss = (sheets) => buildSync({
  stdin: { contents: sheets.join('\n'), loader: 'css' },
  bundle: false,
  minify: true,
  write: false,
}).outputFiles[0].text;
const local = (f) => readFileSync(resolve(HERE, f), 'utf8');
const css = sheetsCss([...shellSheets(), local('window.css'), local('refusal.css')]);

const page = (css, body, script) => `<!doctype html>
<html lang="en" data-theme="light" data-chrome-theme="light">
<head>
<meta charset="utf-8">
<meta name="robots" content="noindex">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>moss</title>
<script>try{var t=parent.document.documentElement.dataset.theme;if(t)document.documentElement.dataset.theme=document.documentElement.dataset.chromeTheme=t}catch(e){}</script>
<style>html[data-theme=dark]{background:#1b1b1a}html[data-theme=light]{background:#faf8f4}</style>
<style>${css}</style>
</head>
<body>
${body}<script>window.__TAURI__={core:{}};</script>
<script>${script.replaceAll('</script', '<\\/script')}</script>
</body>
</html>
`;
const html = page(css, '', script);

// The Plugins page's window: the shell without the editor, under the Settings modal and the
// launcher's App Settings form, so it carries every shared partial and the launcher's sheet.
const settingsShell = `<div class="moss-app">${titlebarHtml}${previewHtml}${railHtml}</div>`.replace(/<!--[\s\S]*?-->/g, '');
const settingsBuild = bundle('settings.ts', { __SHELL_HTML__: JSON.stringify(settingsShell) });
const settingsHtml = page(sheetsCss([...allSheets(), local('window.css'), local('settings.css')]), '', settingsBuild.outputFiles[0].text);

// The composer, in the slot of the editor's webview it takes over in the app.
const composerBuild = bundle('composer.ts');
const composerCss = buildSync({
  entryPoints: [resolve(HERE, '../../app/editor/editor.css')],
  bundle: true,
  minify: true,
  loader: { '.woff2': 'dataurl', '.svg': 'dataurl' },
  metafile: true,
  write: false,
});
const composerHtml = page(
  [composerCss.outputFiles[0].text, ...['refusal.css', 'composer.css'].map((f) => buildSync({ entryPoints: [resolve(HERE, f)], minify: true, write: false }).outputFiles[0].text)].join(''),
  '<div class="moss-editor" id="moss-editor-root"><div class="moss-editor-cm" id="moss-editor-cm" data-editor-surface="email-composer"></div></div>\n',
  composerBuild.outputFiles[0].text,
);

// The Analytics tab: moss's modal, toast and map sheets over the shell's.
const MOSS_UI = 'node_modules/@symbiosis-lab/moss-ui/src/ui';
const ANALYTICS_SHEETS = [`${MOSS_UI}/styles/shared/modal.css`, `${MOSS_UI}/styles/shared/toast.css`, 'app/styles/shared/analytics-geo.css'];
const analyticsBuild = bundle('analytics.ts');
const analyticsHtml = page(
  sheetsCss([...shellSheets(), ...ANALYTICS_SHEETS.map((f) => readFileSync(resolve(DESKTOP, f), 'utf8')), local('window.css'), local('analytics.css')]),
  '',
  analyticsBuild.outputFiles[0].text,
);

/** The pages, and every repo file each is built from: the bundle's inputs, the shell markup, the
 *  stylesheets and their fonts, and this script. A workspace package's files are named where they
 *  live in the repo; a published dependency is pinned by the lockfile instead. */
const inputsOf = (...metas) => metas.flatMap((m) => Object.keys(m.inputs)).filter((p) => !p.includes('node_modules/.pnpm/')).map((p) => relative(REPO, resolve(process.cwd(), p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/'));
const OWN = (...files) => files.map((f) => relative(REPO, resolve(HERE, f)));

export function buildWindow() {
  const repoPath = (p) => relative(REPO, resolve(REPO, 'apps/desktop', p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/');
  const inputs = inputsOf(metafile, settingsBuild.metafile);
  const sources = [...new Set([...inputs, ...SHEET_SOURCES.map(repoPath), 'apps/desktop/app/index.html', ...OWN('build.mjs', 'shell-parts.mjs', 'window.css', 'refusal.css', 'settings.css')])].sort();
  return { html, settingsHtml, sources };
}

/** The composer page, and the repo files it is built from, as buildWindow() names them. */
export function buildComposer() {
  const sources = [...new Set([...inputsOf(composerBuild.metafile, composerCss.metafile), ...OWN('build.mjs', 'refusal.css', 'composer.css')])].sort();
  return { html: composerHtml, sources };
}

/** The Analytics page, and the repo files it is built from, as buildWindow() names them. */
export function buildAnalytics() {
  const sheets = ANALYTICS_SHEETS.map((f) => relative(REPO, resolve(DESKTOP, f)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/'));
  const sources = [...new Set([...inputsOf(analyticsBuild.metafile), ...sheets, ...SHEET_SOURCES.map((p) => relative(REPO, resolve(REPO, 'apps/desktop', p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/')), 'apps/desktop/app/index.html', ...OWN('build.mjs', 'shell-parts.mjs', 'window.css', 'analytics.css')])].sort();
  return { html: analyticsHtml, sources };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const [file, text] of [[WINDOW_FILE, html], [SETTINGS_FILE, settingsHtml], [COMPOSER_FILE, composerHtml], [ANALYTICS_FILE, analyticsHtml]]) {
    writeFileSync(resolve(REPO, file), text);
    console.log(`wrote ${file} (${Math.round(text.length / 1024)} KB)`);
  }
  // check-demo-fresh compares these commits with the same source sets on develop.
  const manifest = JSON.parse(readFileSync(resolve(REPO, MANIFEST), 'utf8'));
  const windowSources = [...new Set([...buildWindow().sources, ...buildAnalytics().sources])];
  manifest.app_window_source = { ...manifest.app_window_source, commit: lastChange('HEAD', windowSources) };
  manifest.app_composer_source = { ...manifest.app_composer_source, commit: lastChange('HEAD', buildComposer().sources) };
  writeFileSync(resolve(REPO, MANIFEST), `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`window last changed in ${manifest.app_window_source.commit.slice(0, 10)}, composer in ${manifest.app_composer_source.commit.slice(0, 10)}`);
}
