// @vitest-environment node
// A page that bundles a shared component must load that component's stylesheet: a tooltip, a
// toast, a context menu or a modal without its CSS draws as bare text. Both sides are read from
// the real files: the pages from the build config, the scripts through esbuild's metafile, the
// styles through the pages' stylesheet links, CSS imports and @import chains.
import { describe, it, expect } from 'vitest';
import fs from 'fs';
import path from 'path';
import { createRequire } from 'module';
import { fileURLToPath } from 'url';
import { build } from 'esbuild';

const here = path.dirname(fileURLToPath(import.meta.url));
const app = path.resolve(here, '../..');
const root = path.resolve(app, '../..');
const require = createRequire(path.join(app, 'package.json'));
const SHARED = path.resolve(root, 'packages/moss-ui/src/ui/styles/shared');

// Each shared stylesheet and the module path that draws what it styles.
const COMPONENTS = {
  'tooltip.css': /\/components\/tooltip\.ts$/,
  'toast.css': /\/toast\/toast-manager\.ts$/,
  'ctx-menu.css': /\/ctx-menu[^/]*\.ts$/,
  'modal.css': /\/base-modal[^/]*\.ts$/,
};

const pages = [...fs.readFileSync(path.join(app, 'vite.config.js'), 'utf8').matchAll(/resolve\(__dirname, "(app\/[^"]+\.html)"\)/g)].map((m) => path.join(app, m[1]));

const urlPath = (spec, from) => {
  if (spec.startsWith('.')) return path.resolve(path.dirname(from), spec);
  try { return require.resolve(spec); } catch { return null; }
};

/** The stylesheet `file` and everything it @imports. */
function styles(file, seen = new Set()) {
  if (!file || seen.has(file) || !fs.existsSync(file)) return seen;
  seen.add(file);
  for (const m of fs.readFileSync(file, 'utf8').matchAll(/@import\s+(?:url\()?["']([^"']+)["']/g)) styles(urlPath(m[1], file), seen);
  return seen;
}

/** The modules a page's scripts reach, and the stylesheets they import. */
async function reached(html) {
  const source = fs.readFileSync(html, 'utf8');
  const entries = [...source.matchAll(/<script[^>]*type="module"[^>]*src="([^"]+)"/g)].map((m) => path.resolve(path.dirname(html), m[1]));
  const sheets = [...source.matchAll(/<link[^>]*rel="stylesheet"[^>]*href="([^"]+)"/g)].map((m) => path.resolve(path.dirname(html), m[1]));
  const outside = { name: 'outside', setup: (b) => b.onResolve({ filter: /^[^./]/ }, (a) => (a.path.startsWith('@symbiosis-lab/') || a.path.startsWith('@/') ? undefined : { path: a.path, external: true })) };
  const result = await build({
    entryPoints: entries, bundle: true, write: false, metafile: true, outdir: '/tmp/unused', logLevel: 'silent',
    format: 'esm', loader: { '.css': 'css', '.svg': 'empty', '.png': 'empty', '.woff2': 'empty', '.json': 'json' }, plugins: [outside],
  });
  const inputs = Object.keys(result.metafile.inputs).map((i) => path.resolve(root, i.startsWith('..') || path.isAbsolute(i) ? i : path.join(path.relative(root, process.cwd()), i)));
  return { modules: inputs.filter((i) => !i.endsWith('.css')), sheets: [...sheets, ...inputs.filter((i) => i.endsWith('.css'))] };
}

describe('shared component styles reach every page that bundles the component', () => {
  it('finds the pages', () => expect(pages.length).toBeGreaterThanOrEqual(3));
  for (const html of pages) {
    it(`${path.relative(app, html)} loads the stylesheet of each shared component its script uses`, async () => {
      const { modules, sheets } = await reached(html);
      const loaded = new Set(sheets.flatMap((s) => [...styles(s)]).map((s) => path.relative(SHARED, s)));
      const used = Object.entries(COMPONENTS).filter(([, re]) => modules.some((m) => re.test(m.split(path.sep).join('/'))));
      const missing = used.map(([css]) => css).filter((css) => !loaded.has(css));
      expect(missing, `${path.relative(app, html)} bundles the component but not its styles`).toEqual([]);
    });
  }
});
