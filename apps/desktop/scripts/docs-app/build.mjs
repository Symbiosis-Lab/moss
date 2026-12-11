// Builds the app surfaces the docs show live: site/home/ui/app-window.html, the moss window
// (window.ts) from the shell markup and stylesheets moss ships, and site/home/ui/app-composer.html,
// the email composer (composer.ts) in the editor's stylesheet. `node apps/desktop/scripts/docs-app/build.mjs`
// writes both; scripts/check-demo-fresh.mjs imports buildWindow() and buildComposer() and compares.
import { buildSync } from 'esbuild';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { dividerHtml, extractBalanced, indexHtml, railHtml, SHEET_SOURCES, shellSheets, titlebarHtml } from './shell-parts.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '../../../..');
export const WINDOW_FILE = 'site/home/ui/app-window.html';
export const COMPOSER_FILE = 'site/home/ui/app-composer.html';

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
  loader: { '.css': 'empty' },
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

const css = buildSync({
  stdin: { contents: [...shellSheets(), readFileSync(resolve(HERE, 'window.css'), 'utf8'), readFileSync(resolve(HERE, 'refusal.css'), 'utf8')].join('\n'), loader: 'css' },
  bundle: false,
  minify: true,
  write: false,
}).outputFiles[0].text;

const page = (css, body, script) => `<!doctype html>
<html lang="en" data-theme="light" data-chrome-theme="light">
<head>
<meta charset="utf-8">
<meta name="robots" content="noindex">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>moss</title>
<style>${css}</style>
</head>
<body>
${body}<script>window.__TAURI__={core:{}};</script>
<script>${script.replaceAll('</script', '<\\/script')}</script>
</body>
</html>
`;
const html = page(css, '', script);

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

/** The page, and every repo file it is built from: the bundle's inputs, the shell markup, the
 *  stylesheets and their fonts, and this script. A workspace package's files are named where they
 *  live in the repo; a published dependency is pinned by the lockfile instead. */
const inputsOf = (...metas) => metas.flatMap((m) => Object.keys(m.inputs)).filter((p) => !p.includes('node_modules/.pnpm/')).map((p) => relative(REPO, resolve(process.cwd(), p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/'));
const OWN = (...files) => files.map((f) => relative(REPO, resolve(HERE, f)));

export function buildWindow() {
  const repoPath = (p) => relative(REPO, resolve(REPO, 'apps/desktop', p)).replace(/^.*node_modules\/@symbiosis-lab\//, 'packages/');
  const inputs = inputsOf(metafile);
  const sources = [...new Set([...inputs, ...SHEET_SOURCES.map(repoPath), 'apps/desktop/app/index.html', ...OWN('build.mjs', 'shell-parts.mjs', 'window.css', 'refusal.css')])].sort();
  return { html, sources };
}

/** The composer page, and the repo files it is built from, as buildWindow() names them. */
export function buildComposer() {
  const sources = [...new Set([...inputsOf(composerBuild.metafile, composerCss.metafile), ...OWN('build.mjs', 'refusal.css', 'composer.css')])].sort();
  return { html: composerHtml, sources };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  writeFileSync(resolve(REPO, WINDOW_FILE), html);
  writeFileSync(resolve(REPO, COMPOSER_FILE), composerHtml);
  console.log(`wrote ${WINDOW_FILE} (${Math.round(html.length / 1024)} KB) and ${COMPOSER_FILE} (${Math.round(composerHtml.length / 1024)} KB)`);
}
