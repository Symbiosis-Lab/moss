import { resolve } from 'path';
import type { Plugin } from 'vite';
import { IPC_MODULES } from '../../../scripts/asset-aliases.mjs';
import { CM_PEERS, resolveCmPeerAliases } from '../scripts/esbuild-cm-peers.mjs';

const MOCKED = IPC_MODULES;

/**
 * Serve `mockPath` for every import that reaches a mocked module. It matches
 * the file reached, not the specifier's text: `../bindings`, `../../bindings`
 * and an app file's `@symbiosis-lab/moss-ui/ui/engine` each reach a mocked
 * file, and no module a harness serves should get the real IPC.
 */
export function mockAppModules(mockPath: string): Plugin {
  return {
    name: 'mock-app-modules',
    enforce: 'pre',
    // Vite pre-bundles an installed (unlinked) moss-ui with esbuild, where this
    // hook never runs: the page would get the real engine and its IPC.
    config: () => ({ optimizeDeps: { exclude: ['@symbiosis-lab/moss-ui'] } }),
    async resolveId(source, importer) {
      if (!importer || !(source.startsWith('.') || source.startsWith('@symbiosis-lab/moss-ui/'))) return null;
      const reached = (await this.resolve(source, importer, { skipSelf: true }))?.id;
      // A resolved id carries vite's `?v=` version query.
      return reached && MOCKED.includes(reached.split('?')[0]) ? mockPath : null;
    },
  };
}

/**
 * The app's one copy of CodeMirror's peers, as vite.config.js resolves them. A
 * linked moss-ui resolves its own copy otherwise, and the editor's init dies
 * on the second `@codemirror/state`.
 */
export function appCmPeers(): Plugin {
  return {
    name: 'app-cm-peers',
    config: () => ({ resolve: { dedupe: CM_PEERS, alias: resolveCmPeerAliases() } }),
  };
}
