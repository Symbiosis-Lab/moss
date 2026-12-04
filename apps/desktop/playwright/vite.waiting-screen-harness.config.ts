// Vite server for the full-window screen layout gate.
//
// Root is the repo root (not the fixture dir) so the harness page can import
// the production modules and stylesheet by absolute path — the point of this
// gate is that nothing about the screen is re-declared in the fixture.
//
// No mock aliases are needed: preview/screen/ reaches only i18n,
// blueprint-grid and the i18n string tables, none of which touch Tauri.
import { defineConfig } from 'vite';
import { startingTitles } from '../scripts/vite-starting-titles.mjs';
import { assetAliasList } from './asset-alias-list';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');

export default defineConfig({
  root: repoRoot,
  resolve: { alias: assetAliasList },
  // The static first frame in index.html is served as shipped, translations in.
  plugins: [startingTitles()],
  // The dep scan reads only the pages this gate loads. By default it crawls
  // every .html under the root, a checkout under target/ included, and a scan
  // error leaves vite to optimise mid-run and reload the page under a test.
  optimizeDeps: { entries: ['playwright/fixtures/waiting-screen/index.html', 'app/index.html'] },
  server: {
    port: 5303,
    strictPort: true,
  },
});
