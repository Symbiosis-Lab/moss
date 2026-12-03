// esbuild-cm-peers.mjs — one shared home for the CM6 peer-dedupe every
// esbuild bundle that reaches moss-syntax needs.
//
// @symbiosis-lab/moss-syntax carries @codemirror/state, @codemirror/view,
// @codemirror/language, @codemirror/lint, @lezer/highlight and @lezer/markdown
// as peers. Normally pnpm hoists one copy of each for the app and moss-syntax
// to share. But while moss-syntax is LINKED to a local checkout, it resolves from that checkout's own
// node_modules instead, so an esbuild bundle that follows plain node
// resolution pulls in two copies of each peer. Two copies means two module
// identities: a StateField/Facet one instance writes (the markdown language,
// the insert bar's own fields) reads back as `undefined` through the other —
// `syntaxTree(state).iterate` on `undefined`, "Unrecognized extension value",
// or "multiple instances of @codemirror/state", depending on where the first
// read lands.
//
// vite.config.js solves this for the dev server with `resolve.dedupe`;
// esbuild has no equivalent option, so every esbuild bundle that can reach
// moss-syntax pins each peer's specifier to the single copy THIS APP itself
// resolves, via the `alias` build option — supported by both the async
// `build()` and the synchronous `buildSync()`, so one map serves every caller.
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { readFileSync, existsSync } from 'node:fs';
import { dirname, join } from 'node:path';

export const CM_PEERS = [
  '@codemirror/language',
  '@codemirror/lint',
  '@codemirror/state',
  '@codemirror/view',
  '@lezer/highlight',
  '@lezer/markdown',
];

/**
 * The esbuild `alias` map that pins every CM6 peer to this app's own copy.
 *
 * Resolved with `import.meta.resolve`, not `require.resolve`: the latter picks
 * each package's CommonJS entry, and an esbuild bundle that mixes those with
 * the ESM entries the rest of the graph imports loads `@lezer/highlight` twice
 * (moss-syntax's highlight plugin then dies with "tags is not iterable").
 * This file lives in the app repo, so the resolution starts at the app's own
 * node_modules and never at a linked moss-syntax checkout's — the duplicate
 * this function exists to prevent.
 */
export function resolveCmPeerAliases() {
  // Object.fromEntries over a map, not an incrementally-built `{}`: a plain
  // `const aliases = {}; aliases[pkg] = …` loop infers as the empty-object
  // type with no index signature for a .ts caller (allowJs type inference
  // applies even with checkJs off), which then fails to satisfy esbuild's
  // `alias?: Record<string, string>` at every call site below.
  const aliases = Object.fromEntries(CM_PEERS.map((pkg) => [pkg, fileURLToPath(import.meta.resolve(pkg))]));
  // Linked UI modules and host modules must also share the peers' transitive
  // module identities. Resolve these through their owner, without making the
  // host declare dependencies it never imports.
  for (const [owner, name] of [['@codemirror/language', '@lezer/common'], ['@codemirror/view', 'crelt']]) {
    const entry = createRequire(import.meta.resolve(owner)).resolve(name);
    let dir = dirname(entry);
    while (!existsSync(join(dir, 'package.json'))) dir = dirname(dir);
    const manifest = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
    aliases[name] = manifest.module ? join(dir, manifest.module) : entry;
  }
  return aliases;
}
