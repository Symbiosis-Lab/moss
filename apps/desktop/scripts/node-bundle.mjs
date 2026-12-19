import { buildSync } from 'esbuild';
import { createHash } from 'node:crypto';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');

/**
 * Load TypeScript modules into code Node runs itself (a Vite config, a
 * render-gate spec) through one esbuild bundle.
 *
 * Node refuses TypeScript under node_modules, and @symbiosis-lab/moss-ui ships
 * its source as `.ts`, so importing it directly fails, but only at a real pin:
 * in link mode the symlink's real path lies outside node_modules. One bundle
 * per caller also keeps one copy of module state, so `setLocale` and `t` share
 * a locale.
 *
 * @template T
 * @param {string} source an ES module whose specifiers resolve from the repo root
 * @returns {Promise<T>}
 */
export async function importBundled(source) {
  const js = buildSync({
    stdin: { contents: source, resolveDir: ROOT, loader: 'ts' },
    bundle: true,
    format: 'esm',
    platform: 'node',
    write: false,
  }).outputFiles[0].text;
  // A file, not a data: URL, which Playwright's loader mistakes for a path.
  const dir = join(ROOT, 'target', 'node-bundles');
  mkdirSync(dir, { recursive: true });
  const file = join(dir, `${createHash('sha256').update(js).digest('hex').slice(0, 16)}.mjs`);
  writeFileSync(file, js);
  return import(pathToFileURL(file).href);
}
