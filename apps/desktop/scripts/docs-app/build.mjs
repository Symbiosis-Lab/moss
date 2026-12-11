// Builds the docs app: site/home/ui/app-window.html, the moss window the docs show live (window.ts),
// and app-analytics.html, the Analytics tab (analytics.ts), from the
// shell markup and stylesheets moss ships. `node apps/desktop/scripts/docs-app/build.mjs` writes
// them; scripts/check-demo-fresh.mjs imports buildDocsApp() and compares.
import { buildSync } from 'esbuild';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { DESKTOP, dividerHtml, extractBalanced, indexHtml, railHtml, SHEET_SOURCES, shellSheets, titlebarHtml } from './shell-parts.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '../../../..');
export const WINDOW_FILE = 'site/home/ui/app-window.html';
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
const MOSS_UI = 'node_modules/@symbiosis-lab/moss-ui/src/ui';

/** One page of the docs app: `entry` bundled over the IPC stub, with the shell's sheets and `sheets`. */
function page(entry, sheets, define = {}) {
  const { outputFiles, metafile } = buildSync({
    entryPoints: [resolve(HERE, entry)],
    bundle: true,
    format: 'iife',
    platform: 'browser',
    target: 'safari15',
    minify: true,
    legalComments: 'none',
    define,
    alias: {
      '@tauri-apps/api/core': stub('core.ts'),
      '@tauri-apps/api/event': stub('event.ts'),
      '@tauri-apps/plugin-log': stub('plugin.ts'),
      '@tauri-apps/plugin-opener': stub('plugin.ts'),
    },
    metafile: true,
    write: false,
  });
  const script = outputFiles[0].text;
  const css = buildSync({
    stdin: { contents: [...shellSheets(), ...sheets.map((f) => readFileSync(resolve(f.startsWith('app/') || f.startsWith('node_modules/') ? DESKTOP : HERE, f), 'utf8'))].join('\n'), loader: 'css' },
    bundle: false,
    minify: true,
    write: false,
  }).outputFiles[0].text;
  const html = `<!doctype html>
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
  return { html, metafile, css, script, sheets };
}

const PAGES = {
  [WINDOW_FILE]: page('window.ts', ['window.css'], { __SHELL_HTML__: JSON.stringify(shellHtml) }),
  [ANALYTICS_FILE]: page('analytics.ts', [`${MOSS_UI}/styles/shared/modal.css`, `${MOSS_UI}/styles/shared/toast.css`, 'app/styles/shared/analytics-geo.css', 'window.css', 'analytics.css']),
};

/** Each page, and every repo file they are built from: the bundles' inputs, the shell markup, the
 *  stylesheets and their fonts, and these scripts. A workspace package's files are named where they
 *  live in the repo; a published dependency is pinned by the lockfile instead. */
export function buildDocsApp() {
  const repoPath = (p) => relative(REPO, resolve(REPO, 'apps/desktop', p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/');
  const pages = Object.values(PAGES);
  const inputs = pages.flatMap(({ metafile }) => Object.keys(metafile.inputs)).filter((p) => !p.startsWith('node_modules/.pnpm/')).map((p) => relative(REPO, resolve(process.cwd(), p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/'));
  const sheets = pages.flatMap((p) => p.sheets).map((f) => (f.startsWith('app/') || f.startsWith('node_modules/') ? repoPath(f) : relative(REPO, resolve(HERE, f))));
  const sources = [...new Set([...inputs, ...sheets, ...SHEET_SOURCES.map(repoPath), 'apps/desktop/app/index.html', ...['build.mjs', 'shell-parts.mjs'].map((f) => relative(REPO, resolve(HERE, f)))])].sort();
  return { files: Object.entries(PAGES).map(([file, { html }]) => [file, html]), sources };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const [file, { html, css, script }] of Object.entries(PAGES)) {
    writeFileSync(resolve(REPO, file), html);
    console.log(`wrote ${file} (${Math.round((css.length + script.length) / 1024)} KB)`);
  }
}
