// Builds the app surfaces the docs show live from the shell markup and stylesheets moss ships:
// site/home/ui/app-analytics.html, the Analytics tab (analytics.ts), and with `--live <file>` instead,
// the window around a site built in the page (live-window.ts).
// scripts/check-demo-fresh.mjs imports buildAnalytics() and compares.
import { buildSync } from 'esbuild';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { lastChange, MANIFEST } from '../../../../packages/moss-ui/scripts/build-demo.mjs';
import { allSheets, DESKTOP, dividerHtml, docsMarkup, extractBalanced, indexHtml, railHtml, SHEET_SOURCES, shellSheets, stripImports, titlebarHtml } from './shell-parts.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '../../../..');
export const ANALYTICS_FILE = 'site/home/ui/app-analytics.html';

const previewHtml = extractBalanced(indexHtml, '<div class="moss-preview-container"');
const shell = (options) => docsMarkup(`<div class="moss-app">${titlebarHtml}${previewHtml}${railHtml}</div>`, options);
const windowHtml = (shellHtml) => [
  shellHtml,
  '<iframe id="moss-docs-editor" class="moss-docs-editor" title=""></iframe>',
  docsMarkup(dividerHtml),
].join('\n');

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

const sheetsCss = (sheets) => buildSync({
  stdin: { contents: sheets.join('\n'), loader: 'css' },
  bundle: false,
  minify: true,
  write: false,
}).outputFiles[0].text;
const local = (f) => readFileSync(resolve(HERE, f), 'utf8');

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

// The Analytics tab: moss's modal, toast and map sheets over the shell's.
const MOSS_UI = 'node_modules/@symbiosis-lab/moss-ui/src/ui';
const ANALYTICS_SHEETS = [`${MOSS_UI}/styles/shared/modal.css`, `${MOSS_UI}/styles/shared/toast.css`, 'app/styles/shared/analytics-geo.css'];
const analyticsBuild = bundle('analytics.ts');
const analyticsHtml = page(
  sheetsCss([...shellSheets(), ...ANALYTICS_SHEETS.map((f) => readFileSync(resolve(DESKTOP, f), 'utf8')), local('window.css'), local('analytics.css')]),
  '',
  analyticsBuild.outputFiles[0].text,
);

/** The page, and every repo file it is built from: the bundle's inputs, the shell markup, the
 *  stylesheets and their fonts, and this script. A workspace package's files are named where they
 *  live in the repo; a published dependency is pinned by the lockfile instead. */
const inputsOf = (...metas) => metas.flatMap((m) => Object.keys(m.inputs)).filter((p) => !p.includes('node_modules/.pnpm/')).map((p) => relative(REPO, resolve(process.cwd(), p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/'));
const OWN = (...files) => files.map((f) => relative(REPO, resolve(HERE, f)));

export function buildAnalytics() {
  const sheets = ANALYTICS_SHEETS.map((f) => relative(REPO, resolve(DESKTOP, f)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/'));
  const sources = [...new Set([...inputsOf(analyticsBuild.metafile), ...sheets, ...SHEET_SOURCES.map((p) => relative(REPO, resolve(REPO, 'apps/desktop', p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/')), 'apps/desktop/app/index.html', ...OWN('build.mjs', 'shell-parts.mjs', 'window.css', 'analytics.css')])].sort();
  return { html: analyticsHtml, sources };
}

/** The window around a site built in the page (live-window.ts). No docs page shows it, so nothing keeps a built copy here. */
export function buildLiveWindow() {
  const { outputFiles } = bundle('live-window.ts', { __SHELL_HTML__: JSON.stringify(windowHtml(shell({ launchScreen: true }))) });
  const sheets = [`${MOSS_UI}/styles/shared/toast.css`, `${MOSS_UI}/styles/shared/tooltip.css`, `${MOSS_UI}/styles/shared/modal.css`, 'app/style.css'].map((f) => stripImports(readFileSync(resolve(DESKTOP, f), 'utf8')));
  return page(sheetsCss([...shellSheets(), ...sheets, local('window.css'), local('refusal.css')]), '', outputFiles[0].text);
}

const live = process.argv.indexOf('--live');
if (process.argv[1] === fileURLToPath(import.meta.url) && live > 0) {
  writeFileSync(process.argv[live + 1], buildLiveWindow());
} else if (process.argv[1] === fileURLToPath(import.meta.url)) {
  writeFileSync(resolve(REPO, ANALYTICS_FILE), analyticsHtml);
  console.log(`wrote ${ANALYTICS_FILE} (${Math.round(analyticsHtml.length / 1024)} KB)`);
  // check-demo-fresh compares this commit with the same source set on develop.
  const manifest = JSON.parse(readFileSync(resolve(REPO, MANIFEST), 'utf8'));
  manifest.app_analytics_source = { ...manifest.app_analytics_source, commit: lastChange('HEAD', buildAnalytics().sources) };
  writeFileSync(resolve(REPO, MANIFEST), `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`Analytics last changed in ${manifest.app_analytics_source.commit.slice(0, 10)}`);
}
