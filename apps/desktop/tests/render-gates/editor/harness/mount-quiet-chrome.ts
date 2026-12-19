import { expect, type Page } from '@playwright/test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { resolveCmPeerAliases } from '../../../../scripts/esbuild-cm-peers.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../../..');
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/editor-tokens.css'),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/editor/file-tree.css"),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tooltip.css'),
];
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'quiet-chrome-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  alias: resolveCmPeerAliases(),
  write: false,
}).outputFiles[0].text;

export async function mountQuietChrome(page: Page): Promise<void> {
  await page.setContent(
    '<!doctype html><html><head><meta charset="utf-8">' +
      '<style>html,body{margin:0;height:100%}#moss-editor-root{height:70vh;display:flex;flex-direction:column}</style>' +
      '</head><body></body></html>',
  );
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await expect(page.locator('.insert-bar')).toHaveCount(1);
}
