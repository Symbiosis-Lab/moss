import { defineConfig } from 'vite';
import { resolve } from 'path';
import { appCmPeers, mockAppModules } from './mock-app-modules';
import { assetAliases } from '../../../scripts/asset-aliases.mjs';

// This config lives in playwright/; repo root is one level up.
const worktreeRoot = resolve(__dirname, '..');
const editorDir = resolve(worktreeRoot, 'app/editor');
const mocksDir = resolve(editorDir, '__mocks__');

// The composer-harness.html inline script seeds window.__composerHarnessCommands
// before editor-main.ts loads; bindings-composer.ts reads it.
export default defineConfig({
  root: editorDir,
  plugins: [mockAppModules(resolve(mocksDir, 'bindings-composer.ts')), appCmPeers()],
  resolve: {
    alias: [
      // moss-syntax / moss-build stylesheets the editor CSS @imports; same
      // lookup the app's own vite.config.js does.
      ...Object.entries(assetAliases()).map(([find, replacement]) => ({
        find,
        replacement: replacement as string,
      })),
      {
        find: '@tauri-apps/api/event',
        replacement: resolve(mocksDir, 'tauri-event.ts'),
      },
      {
        find: '@tauri-apps/api/webview',
        replacement: resolve(mocksDir, 'tauri-webview.ts'),
      },
      {
        find: '@tauri-apps/api/core',
        replacement: resolve(mocksDir, 'tauri-core.ts'),
      },
      {
        // @tauri-apps/plugin-fs (stat) — no-op in harness
        find: '@tauri-apps/plugin-fs',
        replacement: resolve(mocksDir, 'tauri-plugin-fs.ts'),
      },
    ],
  },
  server: {
    port: 5210,
    strictPort: true,
  },
});
