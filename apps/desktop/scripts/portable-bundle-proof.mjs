#!/usr/bin/env node
/**
 * What the UI's two entries bundle, recorded so a move of UI code
 * can be shown to change nothing: for each entry, every input module with
 * its content hash, and the minified bundle's size and hash. A move rewrites
 * import specifiers, so the importers' own hashes change; the minified bundle,
 * where specifiers no longer exist, must not.
 *
 *   node scripts/portable-bundle-proof.mjs <out.json>
 *   node scripts/portable-bundle-proof.mjs --compare <before.json> <after.json>
 *
 * The options are the measurement of what the portable editor bundle carries,
 * with the aliases and `import.meta.env` of build-browser-editor.mjs.
 */
import * as esbuild from 'esbuild';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { assetAliases } from '../../../scripts/asset-aliases.mjs';
import { resolveCmPeerAliases } from './esbuild-cm-peers.mjs';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const ENTRIES = {
  'app/editor/editor-main.ts': '@symbiosis-lab/moss-ui/ui/editor/editor-main',
  'app/main.ts': './app/main.ts',
};
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');

function options(entry, minify) {
  const openAssetAliases = Object.fromEntries(Object.entries(assetAliases()).filter(([, dir]) => dir));
  return {
    entryPoints: [ENTRIES[entry]],
    bundle: true,
    format: 'esm',
    platform: 'browser',
    write: false,
    metafile: !minify,
    minify,
    absWorkingDir: ROOT,
    alias: { ...openAssetAliases, ...resolveCmPeerAliases() },
    define: {
      'import.meta.env': JSON.stringify({ DEV: false, PROD: true, MODE: 'production', TEST: false, E2E_TEST_MODE: false }),
    },
    loader: { '.css': 'empty', '.svg': 'text', '.png': 'dataurl', '.woff': 'dataurl', '.woff2': 'dataurl', '.html': 'text' },
    logLevel: 'silent',
  };
}

async function measure() {
  const out = {};
  for (const entry of Object.keys(ENTRIES)) {
    const meta = (await esbuild.build(options(entry, false))).metafile;
    // A virtual input (`<define:…>`) has no file; its name is its content.
    const inputs = Object.keys(meta.inputs).sort().map((path) => ({
      path,
      sha256: path.startsWith('<') ? sha(path) : sha(readFileSync(realpathSync(resolve(ROOT, path)))),
    }));
    const bundle = (await esbuild.build(options(entry, true))).outputFiles[0].contents;
    out[entry] = { inputs, minified: { bytes: bundle.length, sha256: sha(bundle) } };
  }
  return out;
}

function compare(before, after) {
  let same = true;
  for (const entry of Object.keys(ENTRIES)) {
    const [b, a] = [before[entry], after[entry]];
    const bytesMatch = b.minified.sha256 === a.minified.sha256;
    same &&= bytesMatch;
    const count = (list) => list.reduce((m, i) => m.set(i.sha256, (m.get(i.sha256) ?? 0) + 1), new Map());
    const [bc, ac] = [count(b.inputs), count(a.inputs)];
    const changed = [...bc.keys()].filter((h) => bc.get(h) !== ac.get(h)).length;
    console.log(`${entry}: minified ${b.minified.bytes} -> ${a.minified.bytes} bytes, ${bytesMatch ? 'identical' : 'DIFFERENT'}; inputs ${b.inputs.length} -> ${a.inputs.length}, ${changed} contents not found unchanged`);
  }
  return same;
}

const args = process.argv.slice(2);
if (args[0] === '--compare') {
  const read = (p) => JSON.parse(readFileSync(p, 'utf8'));
  process.exit(compare(read(args[1]), read(args[2])) ? 0 : 1);
} else if (args.length === 1) {
  writeFileSync(args[0], `${JSON.stringify(await measure(), null, 1)}\n`);
  console.log(`wrote ${args[0]}`);
} else {
  console.error('usage: portable-bundle-proof.mjs <out.json> | --compare <before.json> <after.json>');
  process.exit(2);
}
