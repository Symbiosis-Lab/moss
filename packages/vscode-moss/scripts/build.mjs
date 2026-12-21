import * as esbuild from 'esbuild';
import { chmodSync, copyFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const { resolve } = path;
import { resolveCmPeerAliases } from '../../../apps/desktop/scripts/esbuild-cm-peers.mjs';
import { assetAliases } from '../../../scripts/asset-aliases.mjs';

export const PACKAGE = resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const ROOT = resolve(PACKAGE, '../..');
export const DIST = resolve(PACKAGE, 'dist');
const MEDIA = resolve(PACKAGE, 'media');

export function assertWebviewGraph(metafile) {
  const inputs = Object.keys(metafile.inputs ?? {}).map((input) => input.replaceAll('\\', '/'));
  const forbidden = inputs.filter((input) =>
    /(?:^|\/)apps\/desktop\/app\/platform\//.test(input)
    || /(?:^|\/)apps\/desktop\/app\/bindings(?:\.[^/]*)?$/.test(input)
    || /(?:^|\/)node_modules\/(?:@tauri-apps\/|\.pnpm\/@tauri-apps\+)/.test(input),
  );
  if (forbidden.length) throw new Error(`VS Code webview bundle reached desktop-only host code:\n${forbidden.join('\n')}`);
}

export async function buildWebview(entryPoint = resolve(PACKAGE, 'src/webview.ts'), write = true) {
  const openAliases = Object.fromEntries(Object.entries(assetAliases()).filter(([, value]) => value));
  const result = await esbuild.build({
    entryPoints: [entryPoint], bundle: true, platform: 'browser', format: 'iife', target: 'chrome120',
    outfile: resolve(DIST, 'webview.js'), write, metafile: true, alias: { ...openAliases, ...resolveCmPeerAliases() },
    define: { 'import.meta.env': JSON.stringify({ DEV: false, PROD: true, MODE: 'production', TEST: false, E2E_TEST_MODE: false }) },
    loader: { '.css': 'empty', '.svg': 'text', '.png': 'dataurl', '.woff2': 'dataurl', '.woff': 'dataurl' },
    logLevel: 'silent',
  });
  assertWebviewGraph(result.metafile);
  return result;
}

async function build() {
  mkdirSync(DIST, { recursive: true });
  mkdirSync(MEDIA, { recursive: true });
  const host = await esbuild.build({
    entryPoints: [resolve(PACKAGE, 'src/extension.ts')], bundle: true, platform: 'node', format: 'cjs',
    target: 'node18', outfile: resolve(DIST, 'extension.js'), external: ['vscode'],
    packages: 'bundle', sourcemap: false, logLevel: 'info',
  });
  await buildWebview();
  await esbuild.build({
    entryPoints: [resolve(PACKAGE, 'src/webview.css')], bundle: true,
    outfile: resolve(MEDIA, 'editor.css'), alias: Object.fromEntries(Object.entries(assetAliases()).filter(([, value]) => value)),
    loader: { '.woff2': 'dataurl', '.woff': 'dataurl', '.png': 'dataurl', '.svg': 'dataurl' },
    minify: true, logLevel: 'info',
  });
  copyEngine();
  return host;
}

function copyEngine() {
  const source = process.env.MOSS_ENGINE_PATH;
  if (!source) return;
  if (process.platform !== 'darwin' || process.arch !== 'arm64') throw new Error('VSIX packaging targets macOS arm64; set MOSS_ENGINE_PATH only from a darwin-arm64 build host.');
  const engine = resolve(source);
  const bin = resolve(PACKAGE, 'bin');
  mkdirSync(bin, { recursive: true });
  copyFileSync(engine, resolve(bin, 'moss'));
  chmodSync(resolve(bin, 'moss'), 0o755);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await build();
