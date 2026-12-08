// Vite server for the nested-site threshold screen's render gate.
//
// Root is the repo root (not the fixture dir) so the harness page can import
// the production modules and stylesheet by absolute path — the point of the
// gate is that nothing about the screen is re-declared in the fixture.
//
// No mock aliases are needed: threshold-screen.ts reaches only i18n,
// blueprint-grid and the seam module, none of which touch Tauri.
import { defineConfig } from 'vite';
import { assetAliasList } from './asset-alias-list';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');

export default defineConfig({
  root: repoRoot,
  resolve: { alias: assetAliasList },
  // The dep scan reads only the pages this gate loads. By default it crawls
  // every .html under the root, a checkout under target/ included, and a scan
  // error leaves vite to optimise mid-run and reload the page under a test.
  optimizeDeps: { entries: ['playwright/fixtures/threshold-screen/index.html'] },
  server: {
    port: 5306,
    strictPort: true,
  },
});
