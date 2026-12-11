import { resolve } from 'path';
import type { Plugin } from 'vite';
import { IPC_MODULES } from '../../../scripts/asset-aliases.mjs';
import { CM_PEERS, resolveCmPeerAliases } from '../scripts/esbuild-cm-peers.mjs';

const MOCKED = IPC_MODULES;

// pnpm gives the app no copy of some of them, so each is reached through moss-ui.
export const MOSS_UI_ONLY_PEERS = [
  '@codemirror/lint',
  '@codemirror/commands',
  '@codemirror/search',
  'codemirror',
  '@codemirror/lang-html',
  '@codemirror/lang-javascript',
  '@codemirror/lang-css',
  '@codemirror/lang-json',
  '@codemirror/legacy-modes/mode/toml',
  '@codemirror/autocomplete',
  '@codemirror/lang-markdown',
  '@lezer/markdown',
];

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
    // An excluded package is not crawled, so vite's start-up scan misses the
    // peers only moss-ui imports and finds them while the first page loads: it
    // re-bundles and reloads that page, which a gate may be mid-click in.
    config: () => ({ optimizeDeps: { exclude: ['@symbiosis-lab/moss-ui'], include: MOSS_UI_ONLY_PEERS.map((dep) => `@symbiosis-lab/moss-ui > ${dep}`) } }),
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
