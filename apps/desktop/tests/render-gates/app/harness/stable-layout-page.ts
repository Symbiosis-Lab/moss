import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../../../..');
const bundle = buildSync({
  entryPoints: [resolve(here, 'stable-layout-harness.ts')], bundle: true,
  format: 'iife', platform: 'browser', target: 'safari15', loader: { '.css': 'empty' },
  define: { 'import.meta.env.DEV': 'false' }, write: false,
}).outputFiles[0].text;
const css = ['styles/shared/tokens.css', 'styles/shared/primitives.css', 'styles/shared/modal.css', 'styles/shared/ctx-menu.css', 'style.css']
  .map((file) => readFileSync(resolve(root, 'node_modules/@symbiosis-lab/moss-ui/src/ui', file), 'utf8')
    .replace(/@import\s+['"][^'"]*['"];/g, '')).join('\n')
  + readFileSync(resolve(root, 'app/style.css'), 'utf8');

async function load(page: Page): Promise<void> {
  await page.setContent('<!doctype html><html><body></body></html>');
  await page.addStyleTag({ content: css });
  await page.addScriptTag({ content: bundle });
}

/**
 * Settings open on `section`, as the shell lays it out beside the editor taking `inset` px of the window,
 * or beside a sign-in page taking `panel` px: that one leaves `body` full-window and insets the dialog only.
 */
export async function openSettings(page: Page, section: string, { locale = 'en', inset = 0, panel = 0, answers = {} as Record<string, unknown> } = {}): Promise<void> {
  await load(page);
  await page.evaluate(([section, locale, inset, panel, answers]) => {
    document.documentElement.style.setProperty('--preview-width-inset', `${inset}px`);
    document.documentElement.style.setProperty('--action-panel-width', `${panel}px`);
    document.body.classList.toggle('moss-action-panel-open', panel > 0);
    Object.assign((window as any).layoutGate.answers, answers);
    return (window as any).layoutGate.openSettings(section, locale);
  }, [section, locale, inset, panel, answers] as const);
}

export async function mountController(page: Page, kind = 'setup', held: string[] = []): Promise<void> {
  await load(page);
  await page.evaluate(({ kind, held }) => {
    for (const cmd of held) (window as any).layoutGate.hold(cmd);
    return (window as any).layoutGate.mount(kind);
  }, { kind, held });
}
export const calls = (page: Page, cmd: string) => page.evaluate(
  (cmd) => (window as any).layoutGate.calls.filter((call: { cmd: string }) => call.cmd === cmd).length, cmd);
