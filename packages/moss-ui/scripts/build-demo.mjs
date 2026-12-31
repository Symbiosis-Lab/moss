// Builds the docs site's live editor: the editor every host shows, on a folder
// in memory (src/demo/), as one HTML file the docs pages frame.
//
//   node packages/moss-ui/scripts/build-demo.mjs   writes site/home/ui/app-editor.html and its source commit
//
// The same source gives the same bytes, so scripts/check-demo-fresh.mjs can
// build it again and compare.
import { build } from 'esbuild';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const REPO = fileURLToPath(new URL('../../../', import.meta.url));
export const DEMO_FILE = 'site/home/ui/app-editor.html';
export const MANIFEST = 'site/home/ui/capture-manifest.json';
const DEMO_DIR = 'packages/moss-ui/src/demo/';
const PAGE = 'packages/moss-ui/src/browser/editor.html';
const THEME = resolve(REPO, DEMO_DIR, 'theme.ts');
const demoTheme = {
  name: 'demo-theme',
  setup: ({ onResolve }) => onResolve({ filter: /\/shared\/theme$/ }, ({ importer }) => (importer === THEME ? undefined : { path: THEME })),
};

/** The demo's HTML, and the repository's files it is made from, the demo's own left out. */
export async function buildDemo() {
  const { outputFiles, metafile } = await build({
    absWorkingDir: REPO,
    entryPoints: [`${DEMO_DIR}editor.ts`],
    outdir: 'out',
    bundle: true,
    write: false,
    metafile: true,
    format: 'iife',
    target: 'safari15',
    minify: true,
    legalComments: 'none',
    charset: 'utf8',
    loader: { '.md': 'text' },
    define: { 'import.meta.env.DEV': 'false' },
    logLevel: 'warning',
    plugins: [demoTheme],
  });
  const text = (ext) => outputFiles.find((f) => f.path.endsWith(ext)).text.trim();
  const page = readFileSync(resolve(REPO, PAGE), 'utf8');
  const body = page
    .slice(page.indexOf('<body>') + 6, page.lastIndexOf('</body>'))
    .replace(/<script[^>]*><\/script>/g, '')
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/\n\s*\n+/g, '\n')
    .trim();
  const html = `<!doctype html>
<html lang="en" data-theme="light" data-chrome-theme="light">
<head>
<meta charset="utf-8">
<meta name="robots" content="noindex">
<title>moss editor</title>
<style>${text('.css')}</style>
</head>
<body>
${body}
<script>${text('.js').replaceAll('</script', '<\\/script')}</script>
</body>
</html>
`;
  const sources = [PAGE, ...Object.keys(metafile.inputs)]
    .map((path) => relative(REPO, resolve(REPO, path)))
    .filter((path) => !path.includes('node_modules/') && !path.startsWith('..') && !path.startsWith(DEMO_DIR));
  return { html, sources };
}

/** The last commit in `range` that changed one of `sources`. */
export function lastChange(range, sources) {
  return execFileSync('git', ['log', '-1', '--format=%H', range, '--', ...sources], { cwd: REPO, encoding: 'utf8' }).trim();
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { html, sources } = await buildDemo();
  writeFileSync(resolve(REPO, DEMO_FILE), html);
  const manifest = JSON.parse(readFileSync(resolve(REPO, MANIFEST), 'utf8'));
  manifest.app_editor_source = {
    commit: lastChange('HEAD', sources),
    generator: 'packages/moss-ui/scripts/build-demo.mjs',
  };
  writeFileSync(resolve(REPO, MANIFEST), `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`${DEMO_FILE}: ${Buffer.byteLength(html)} bytes from ${sources.length} files, editor last changed in ${manifest.app_editor_source.commit.slice(0, 10)}`);
}
