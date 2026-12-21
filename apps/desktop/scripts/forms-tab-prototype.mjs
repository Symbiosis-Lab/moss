#!/usr/bin/env node
// Pictures of the Forms tab prototype:
// the shipped settings rail and the app's own CSS at the default 1600×1000
// window, one PNG per scene and theme, plus the CSV the export would write.
//   node scripts/forms-tab-prototype.mjs <out-dir> [webkit|chromium]
import { buildSync } from 'esbuild';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import playwright from '@playwright/test';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const out = resolve(process.argv[2] ?? '.visual-verification/forms-tab');
const engine = process.argv[3] ?? 'webkit';
mkdirSync(out, { recursive: true });

const bundle = buildSync({
  entryPoints: [resolve(root, 'tests/render-gates/app/harness/forms-tab-prototype.ts')], bundle: true,
  format: 'iife', platform: 'browser', target: 'safari15', loader: { '.css': 'empty' },
  define: { 'import.meta.env.DEV': 'false' }, write: false,
}).outputFiles[0].text;
const ui = resolve(root, 'node_modules/@symbiosis-lab/moss-ui/src/ui');
const css = ['styles/shared/tokens.css', 'styles/shared/primitives.css', 'styles/shared/modal.css', 'style.css']
  .map((f) => readFileSync(resolve(ui, f), 'utf8').replace(/@import\s+['"][^'"]*['"];/g, '')).join('\n')
  + readFileSync(resolve(root, 'app/style.css'), 'utf8');

// Only what the prototype adds; everything else is the app's stylesheet.
const proto = `
body { margin: 0; background: var(--moss-color-bg); font-family: -apple-system, BlinkMacSystemFont, "PingFang TC", sans-serif; }
.proto-back { display: block; width: fit-content; text-align: left; margin-left: 0; margin-bottom: var(--moss-space-xs); font-size: 13px; }
.proto-actions { display: inline-flex; gap: var(--moss-space-xs); margin-left: auto; }
.proto-muted { color: var(--moss-color-text-secondary); font-size: 13px; }
.proto-strong { font-weight: 500; }
.proto-num { text-align: right; font-variant-numeric: tabular-nums; }
.proto-nowrap { white-space: nowrap; }
.proto-none { color: var(--moss-color-muted); font-style: italic; }
.proto-click tbody tr { cursor: pointer; }
.proto-lamp { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
.proto-lamp .moss-settings-tabs-dot { position: static; flex: none; }
.proto-segs { display: flex; width: fit-content; gap: 2px; padding: 2px; margin: var(--moss-space-xs) 0 var(--moss-space-sm); border-radius: 999px; background: var(--moss-color-surface); border: 1px solid var(--moss-border-light); }
.proto-seg { border: 0; background: none; font: inherit; font-size: 13px; padding: 4px 14px; border-radius: 999px; color: var(--moss-color-text-secondary); }
.proto-seg.is-active { background: var(--moss-color-bg); color: var(--moss-color-text); box-shadow: var(--moss-elevation-1); }
.proto-alert { display: flex; align-items: center; gap: 8px; padding: 8px 12px; margin-bottom: var(--moss-space-sm); border-radius: 10px; border: 1px solid var(--moss-border-light); background: var(--moss-color-surface); font-size: 13px; }
.proto-alert .moss-settings-tabs-dot { position: static; flex: none; }
.proto-alert .moss-btn { margin-left: auto; }
.proto-toolbar { display: flex; align-items: center; gap: var(--moss-space-sm); margin-bottom: var(--moss-space-xs); }
.proto-spacer { flex: 1; }
.proto-scroll-x { overflow-x: auto; }
.proto-grid { width: max-content; min-width: 100%; }
.proto-grid .proto-cell { max-width: 220px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.proto-answers { margin: var(--moss-space-sm) 0; }
.proto-qa { padding: 10px 0; border-bottom: 1px solid var(--moss-border-light); }
.proto-qa dt { font-size: 12px; color: var(--moss-color-text-secondary); margin-bottom: 4px; }
.proto-qa dd { margin: 0; font-size: 14px; line-height: 1.6; }
.proto-delivery-row { display: flex; align-items: center; gap: 12px; padding: 8px 0; font-size: 13px; }
.proto-gap { margin-top: var(--moss-space-sm); }
.proto-field { margin-bottom: var(--moss-space-sm); }
.proto-inline { display: flex; align-items: center; gap: 8px; }
.proto-source { margin: 0 0 var(--moss-space-sm); padding: 12px 16px; border-radius: 10px; background: var(--moss-color-surface); border: 1px solid var(--moss-border-light); font: 13px/1.6 ui-monospace, "SF Mono", Menlo, monospace; color: var(--moss-color-text); white-space: pre; }
.proto-sheet-mode .moss-modal, .proto-sheet-mode .moss-modal-backdrop { display: none !important; }
#proto-sheet { position: absolute; top: 40px; left: 40px; background: #fff; color: #222; border: 1px solid #c8c8c8; font: 13px -apple-system, "PingFang TC", sans-serif; }
.proto-sheet-bar { padding: 8px 12px; background: #1e7145; color: #fff; font-weight: 500; }
#proto-sheet table { border-collapse: collapse; }
#proto-sheet th, #proto-sheet td { border: 1px solid #d4d4d4; padding: 4px 8px; white-space: nowrap; max-width: 300px; overflow: hidden; text-overflow: ellipsis; }
#proto-sheet th { background: #f3f3f3; color: #555; font-weight: 400; }
#proto-sheet .proto-sheet-head td { font-weight: 600; }
`;

const SCENES = ['list', 'general', 'responses', 'filtered', 'response', 'delivery', 'grid', 'csv'];
const browser = await playwright[engine].launch();
const page = await browser.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 2 });
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
await page.setContent('<!doctype html><html lang="en"><head><meta charset="utf-8"></head><body></body></html>');
await page.addStyleTag({ content: css + proto });
await page.addScriptTag({ content: bundle });
writeFileSync(resolve(out, 'forms-zh.csv'), await page.evaluate(() => window.formsProto.csv('zh')));
for (const theme of ['light', 'dark']) {
  for (const scene of SCENES) {
    if (scene === 'csv' && theme === 'dark') continue;
    await page.evaluate(([s, t]) => window.formsProto.show(s, t), [scene, theme]);
    await page.waitForTimeout(150);
    const target = page.locator(scene === 'csv' ? '#proto-sheet' : '.moss-modal--settings');
    await target.screenshot({ path: resolve(out, `${scene}-${theme}.png`) });
  }
}
const box = await page.locator('.moss-modal--settings').boundingBox().catch(() => null);
await browser.close();
console.log(JSON.stringify({ out, engine, errors, modal: box }));
if (errors.length) process.exit(1);
