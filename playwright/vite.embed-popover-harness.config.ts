import { defineConfig } from 'vite';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';
import { gatePort } from './gate-ports';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
// The harness page sits outside the package, so the editor's own dependencies resolve from the package.
// Whole names only: a subpath such as moss-syntax/cm6 resolves through its package's exports, which a directory alias skips.
const alias = ['@codemirror/state', '@codemirror/view', '@codemirror/lang-markdown', '@symbiosis-lab/moss-syntax']
  .map((find) => ({ find: new RegExp(`^${find}$`), replacement: resolve(repoRoot, 'packages/moss-ui/node_modules', find) }));

export default defineConfig({
  root: repoRoot,
  resolve: { alias },
  server: { port: gatePort('embed-popover'), strictPort: true },
  optimizeDeps: { noDiscovery: true, entries: [] },
});
