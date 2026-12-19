import { expect, type Page } from '@playwright/test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { resolveCmPeerAliases } from '../../../../scripts/esbuild-cm-peers.mjs';

/**
 * Serve the editor chrome harness into a page: the branch's real stylesheets,
 * plus a bundle of the shipped modules (a real EditorView carrying the real
 * insertBarExtension, and the real spine allocator).
 *
 * Shared by every gate in `playwright/editor-chrome-geometry.config.ts`. Both
 * the stylesheet list and the bundle are module-level, so the esbuild run and
 * the file reads happen once for the whole file rather than once per test.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../../..');

// `page.addStyleTag` does not resolve `@import`, so the partials are loaded by
// hand below and the directives dropped. Anything that moves into a NEW partial
// has to be added to this list, or its subject silently loses its styling and
// the geometry assertions stop meaning anything instead of failing loudly.
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = [
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/editor-tokens.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/inline-status.css'),
  css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tooltip.css'),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"),
  css("node_modules/@symbiosis-lab/moss-ui/src/ui/editor/file-tree.css"),
];

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'editor-chrome-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  // See scripts/esbuild-cm-peers.mjs: editor-chrome-harness.ts reaches
  // moss-syntax (via cm-insert-bar.ts), so under a linked moss-syntax
  // checkout this bundle resolves two @codemirror/state instances without it.
  alias: resolveCmPeerAliases(),
  write: false,
}).outputFiles[0].text;

export async function mountEditorChrome(page: Page): Promise<void> {
  await page.setContent(
    '<!doctype html><html><head><meta charset="utf-8">' +
      // 70vh, NOT 100vh, and deliberately so: with the editor filling the window
      // the pane's bottom edge and the viewport's coincide, and "pinned to the
      // pane" is indistinguishable from the `position: fixed` bug it replaced.
      // Verified by mutation — at 100vh the assertions stayed green with `fixed`
      // restored.
      '<style>html,body{margin:0;height:100%}#moss-editor-root{height:70vh;display:flex;flex-direction:column}</style>' +
      '</head><body></body></html>',
  );
  for (const content of sheets) await page.addStyleTag({ content });
  // Motion off: a mid-glide pill width is not the fact under test.
  await page.addStyleTag({
    content: '*,*::before,*::after{transition:none!important;animation:none!important}',
  });
  await page.addScriptTag({ content: bundle });
  await expect(page.locator('.insert-bar')).toHaveCount(1);
}
