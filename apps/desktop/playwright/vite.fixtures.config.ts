// Serves the repo root to fixture pages that link the app's real stylesheets,
// resolving their @imports (the UI package's sheets, the engine's asset aliases)
// the way the app's own Vite build does. A plain static server cannot.
import { defineConfig, searchForWorkspaceRoot } from 'vite';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';
import { assetAliasList } from './asset-alias-list';

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');

export default defineConfig({
  root: repoRoot,
  resolve: { alias: assetAliasList },
  server: {
    strictPort: true,
    fs: { allow: [searchForWorkspaceRoot(repoRoot), ...assetAliasList.map(({ replacement }) => replacement)] },
  },
});
