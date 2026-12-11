// Builds site/home/ui/app-window.html, the moss window the docs show live (window.ts), and
// site/home/ui/app-settings.html, its Settings for the Plugins page (settings.ts), from the shell
// markup and stylesheets moss ships. `node apps/desktop/scripts/docs-app/build.mjs` writes
// both; scripts/check-demo-fresh.mjs imports buildWindow() and compares.
import { buildSync } from 'esbuild';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { allSheets, dividerHtml, extractBalanced, indexHtml, railHtml, SHEET_SOURCES, shellSheets, titlebarHtml } from './shell-parts.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '../../../..');
export const WINDOW_FILE = 'site/home/ui/app-window.html';
export const SETTINGS_FILE = 'site/home/ui/app-settings.html';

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
const bundleInputs = new Set();

/** One page: `entry` bundled over the stubbed Tauri API, with `shell` as its markup and `sheets`
 *  as its stylesheet. */
function page(entry, shell, sheets) {
  const { outputFiles, metafile } = buildSync({
    entryPoints: [resolve(HERE, entry)],
    bundle: true,
    format: 'iife',
    platform: 'browser',
    target: 'safari15',
    minify: true,
    legalComments: 'none',
    define: { __SHELL_HTML__: JSON.stringify(shell), 'import.meta.env.DEV': 'false' },
    alias: {
      '@tauri-apps/api/core': stub('core.ts'),
      '@tauri-apps/api/event': stub('event.ts'),
      '@tauri-apps/plugin-log': stub('plugin.ts'),
      '@tauri-apps/plugin-opener': stub('plugin.ts'),
    },
    metafile: true,
    write: false,
  });
  for (const p of Object.keys(metafile.inputs)) bundleInputs.add(p);
  const script = outputFiles[0].text;
  const css = buildSync({
    stdin: { contents: sheets.join('\n'), loader: 'css' },
    bundle: false,
    minify: true,
    write: false,
  }).outputFiles[0].text;
  return `<!doctype html>
<html lang="en" data-theme="light" data-chrome-theme="light">
<head>
<meta charset="utf-8">
<meta name="robots" content="noindex">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>moss</title>
<style>${css}</style>
</head>
<body>
<script>window.__TAURI__={core:{}};</script>
<script>${script}</script>
</body>
</html>
`;
}

const local = (f) => readFileSync(resolve(HERE, f), 'utf8');
const html = page('window.ts', shellHtml, [...shellSheets(), local('window.css')]);

// The Plugins page's window: the shell without the editor, under the Settings modal and the
// launcher's App Settings form, so it carries every shared partial and the launcher's sheet.
const settingsShell = `<div class="moss-app">${titlebarHtml}${previewHtml}${railHtml}</div>`.replace(/<!--[\s\S]*?-->/g, '');
const settingsHtml = page('settings.ts', settingsShell, [...allSheets(), local('window.css'), local('settings.css')]);

/** The page, and every repo file it is built from: the bundle's inputs, the shell markup, the
 *  stylesheets and their fonts, and this script. A workspace package's files are named where they
 *  live in the repo; a published dependency is pinned by the lockfile instead. */
export function buildWindow() {
  const repoPath = (p) => relative(REPO, resolve(REPO, 'apps/desktop', p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/');
  const inputs = [...bundleInputs].filter((p) => !p.startsWith('node_modules/.pnpm/')).map((p) => relative(REPO, resolve(process.cwd(), p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/'));
  const sources = [...new Set([...inputs, ...SHEET_SOURCES.map(repoPath), 'apps/desktop/app/index.html', ...['build.mjs', 'shell-parts.mjs', 'window.css', 'settings.css'].map((f) => relative(REPO, resolve(HERE, f)))])].sort();
  return { html, settingsHtml, sources };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const [file, text] of [[WINDOW_FILE, html], [SETTINGS_FILE, settingsHtml]]) {
    writeFileSync(resolve(REPO, file), text);
    console.log(`wrote ${file} (${Math.round(text.length / 1024)} KB)`);
  }
}
