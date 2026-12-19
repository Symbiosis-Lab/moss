import { defineConfig } from 'vite';
import { resolve } from 'path';
import { appCmPeers, mockAppModules } from './mock-app-modules';
import { assetAliasList } from './asset-alias-list';

// This config lives in playwright/; repo root is one level up.
const mockBindingsPath = resolve(__dirname, '..', 'app/editor/__mocks__/bindings.ts');

// Several gate configs (media-density, versions-mode, editor-visual, editor)
// all start this same harness. Each one must claim its own port — sharing
// port 5199 is how a gate in one worktree ends up testing another
// worktree's server. A
// gate's webServer.command sets MOSS_HARNESS_PORT; with none set this falls
// back to 5199, the harness's original fixed port.
const port = Number(process.env.MOSS_HARNESS_PORT ?? 5199);

export default defineConfig({
  root: resolve(__dirname, '..', 'app/editor'),
  plugins: [mockAppModules(mockBindingsPath), appCmPeers()],
  resolve: {
    alias: [
      { find: '@tauri-apps/api/event', replacement: resolve(__dirname, '..', 'app/editor/__mocks__/tauri-event.ts') },
      { find: '@tauri-apps/api/webview', replacement: resolve(__dirname, '..', 'app/editor/__mocks__/tauri-webview.ts') },
      ...assetAliasList,
    ],
  },
  server: {
    port,
    strictPort: true,
  },
});
