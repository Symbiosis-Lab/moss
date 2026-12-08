// Builds site/home/ui/app-window.html: the moss window the docs show live (window.ts), from the
// shell markup and stylesheets moss ships. `node apps/desktop/scripts/docs-app/build.mjs`.
import { buildSync } from 'esbuild';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { dividerHtml, extractBalanced, indexHtml, railHtml, shellSheets, titlebarHtml } from './shell-parts.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = resolve(HERE, '../../../../site/home/ui/app-window.html');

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

const tauri = (f) => resolve(HERE, 'tauri', f);
const script = buildSync({
  entryPoints: [resolve(HERE, 'window.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  minify: true,
  legalComments: 'none',
  define: { __SHELL_HTML__: JSON.stringify(shellHtml) },
  alias: {
    '@tauri-apps/api/core': tauri('core.ts'),
    '@tauri-apps/api/event': tauri('event.ts'),
    '@tauri-apps/plugin-log': tauri('plugin.ts'),
    '@tauri-apps/plugin-opener': tauri('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

const css = buildSync({
  stdin: { contents: [...shellSheets(), readFileSync(resolve(HERE, 'window.css'), 'utf8')].join('\n'), loader: 'css' },
  bundle: false,
  minify: true,
  write: false,
}).outputFiles[0].text;

writeFileSync(OUT, `<!doctype html>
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
`);
console.log(`wrote ${OUT} (${Math.round((css.length + script.length) / 1024)} KB)`);
