#!/usr/bin/env node
/**
 * Build the shipping editor for browser mode: an ESM bundle of the browser's
 * host record (`app/platform/browser-host.ts`) and then
 * `node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor-main.ts`, plus its `editor.css`, built with esbuild
 * directly (no Vite/HMR) so the output can be served by a plain static file
 * server with no Tauri shell.
 *
 * This is the one place those options live. Browser mode will ship this
 * bundle from a server binary; `tests/render-gates/carrier/editor-boots-over-http.spec.ts`
 * consumes the same `buildBrowserEditor()` export instead of calling
 * `esbuild.build()` inline, so the server and the render gate can never drift
 * apart on what "the browser build" means.
 *
 *   node scripts/build-browser-editor.mjs   # -> dist-browser/editor-main.js, dist-browser/editor.css
 */

import * as esbuild from 'esbuild';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { assetAliases } from '../../../scripts/asset-aliases.mjs';
import { resolveCmPeerAliases } from './esbuild-cm-peers.mjs';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const OUT_DIR = resolve(ROOT, 'dist-browser');

/**
 * Build the editor's JS + CSS and write them into `outDir`. Returns the
 * written file paths.
 *
 * The esbuild options below are exactly what the carrier-falsifier render
 * gate passed to `esbuild.build()` inline before this script existed — copied,
 * not reinterpreted. `define`'s `import.meta.env` shape matters: Vite injects
 * that global at build time, esbuild does not, and an unguarded
 * `import.meta.env.DEV` read (cm-shortcode-scanner.ts, editor-main.ts) throws
 * "reading 'DEV'" and aborts init without it.
 */
export async function buildBrowserEditor({ root = ROOT, outDir = OUT_DIR } = {}) {
  const openAssetAliases = Object.fromEntries(
    Object.entries(assetAliases()).filter(([, dir]) => dir),
  );

  const js = await esbuild.build({
    // The host first, as each host's entry does: the UI reads it from its first module.
    stdin: {
      contents: "import './platform/browser-host';\nimport '@symbiosis-lab/moss-ui/ui/editor/editor-main';\n",
      resolveDir: join(root, 'app'),
      sourcefile: 'browser-entry.ts',
      loader: 'ts',
    },
    bundle: true,
    format: 'esm',
    platform: 'browser',
    write: false,
    // editor-main.ts reaches moss-syntax; see scripts/esbuild-cm-peers.mjs for
    // why a linked moss-syntax checkout needs its CM6 peers pinned here too.
    alias: { ...openAssetAliases, ...resolveCmPeerAliases() },
    define: {
      'import.meta.env': JSON.stringify({
        DEV: false,
        PROD: true,
        MODE: 'production',
        TEST: false,
        E2E_TEST_MODE: false,
      }),
    },
    // Component-level `import './x.css'` side-effects are dropped — all
    // styling comes from the separately-built editor.css below. The other
    // asset loaders inline any bundled glyph/font so the page makes no
    // request outside the two bundles it's given.
    loader: {
      '.css': 'empty',
      '.svg': 'text',
      '.png': 'dataurl',
      '.woff2': 'dataurl',
      '.woff': 'dataurl',
    },
    logLevel: 'silent',
  });
  const css = await esbuild.build({
    entryPoints: [fileURLToPath(import.meta.resolve('@symbiosis-lab/moss-ui/ui/editor/editor.css'))],
    bundle: true,
    write: false,
    alias: openAssetAliases,
    loader: { '.woff2': 'dataurl', '.woff': 'dataurl', '.png': 'dataurl', '.svg': 'dataurl' },
    logLevel: 'silent',
  });

  mkdirSync(outDir, { recursive: true });
  const jsPath = join(outDir, 'editor-main.js');
  const cssPath = join(outDir, 'editor.css');
  writeFileSync(jsPath, js.outputFiles[0].text);
  writeFileSync(cssPath, css.outputFiles[0].text);
  return { jsPath, cssPath };
}

async function main() {
  const { jsPath, cssPath } = await buildBrowserEditor();
  console.log(`wrote ${jsPath}`);
  console.log(`wrote ${cssPath}`);
}

if (import.meta.url === `file://${process.argv[1]}`) {
  main().catch((err) => {
    console.error(err);
    process.exit(1);
  });
}
