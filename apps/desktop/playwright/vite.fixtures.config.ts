// Serves the repo root to fixture pages that link the app's real stylesheets,
// resolving their @imports (the UI package's sheets, the engine's asset aliases)
// the way the app's own Vite build does. A plain static server cannot.
import { defineConfig, searchForWorkspaceRoot } from 'vite';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';
import { assetAliases } from '../../../scripts/asset-aliases.mjs';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const aliases = Object.entries(assetAliases()).filter(([, dir]) => dir) as [string, string][];

export default defineConfig({
  root: repoRoot,
  resolve: { alias: aliases.map(([find, replacement]) => ({ find, replacement })) },
  server: {
    strictPort: true,
    fs: { allow: [searchForWorkspaceRoot(repoRoot), ...aliases.map(([, dir]) => dir)] },
  },
});
