import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { detect } from './harness/layout-audit';

/**
 * The Subscribers panel's Newsletter service row, every scene, in the shipped
 * row over fake deps (`harness/newsletter-service-harness.ts`), in both engines
 * and both colour schemes, at the settings window's width and at 390px, where
 * the row's labels stack. Each scene must fit its row, keep its controls apart
 * and unclipped, and draw the lamp its state calls for.
 *
 *   npx playwright test -c playwright/settings-rail.config.ts newsletter-service
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (p: string): string => stripImports(readFileSync(resolve(ROOT, p), 'utf8'));
const sheets = ['tokens.css', 'primitives.css', 'modal.css'].map((f) => css(`node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/${f}`))
  .concat(css('node_modules/@symbiosis-lab/moss-ui/src/ui/style.css'), css('app/style.css'));
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'newsletter-service-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  loader: { '.css': 'empty' },
  define: { 'import.meta.env.DEV': 'false' },
  write: false,
}).outputFiles[0].text;

type Tone = 'current' | 'pending' | 'attention';
interface Scene {
  /** What the row's `scene()` names it. */
  is: string;
  /** Drawn only once this is in the row: the plugin and seta have answered. */
  ready: string;
  /** Paste a key and press Connect to get here. */
  press?: boolean;
  lamps: Tone[];
  /** The Subscribers tab's lamp. */
  lit: boolean;
}
const LABEL = '.moss-newsletter-service__label';
const SCENES: Record<string, Scene> = {
  seta: { is: 'seta', ready: 'select', lamps: [], lit: false },
  stillConnected: { is: 'stillConnected', ready: '.moss-link--subtle', lamps: [], lit: false },
  offline: { is: 'offline', ready: '.moss-newsletter-service__muted', lamps: [], lit: false },
  key: { is: 'key', ready: '.moss-newsletter-service__steps', lamps: [], lit: false },
  keyError: { is: 'key', ready: '.moss-newsletter-service__error', press: true, lamps: [], lit: false },
  keyAlert: { is: 'key', ready: '.moss-newsletter-service__alert', press: true, lamps: ['attention'], lit: false },
  list: { is: 'list', ready: `select[aria-label="List"]`, press: true, lamps: [], lit: false },
  connected: { is: 'connected', ready: LABEL, lamps: ['pending'], lit: false },
  paused: { is: 'paused', ready: '.moss-newsletter-service__alert', lamps: ['attention', 'attention'], lit: true },
  keyLeft: { is: 'keyLeft', ready: '.moss-newsletter-service__alert', press: true, lamps: ['current', 'attention'], lit: false },
  sendFrom: { is: 'sendFrom', ready: 'select[aria-label="Send from"]', lamps: ['current'], lit: false },
  noSender: { is: 'noSender', ready: '.moss-newsletter-service__alert', lamps: ['current', 'attention'], lit: false },
  cannotSend: { is: 'cannotSend', ready: '.moss-newsletter-service__alert', lamps: ['current'], lit: false },
  senderRefused: { is: 'senderRefused', ready: '.moss-newsletter-service__alert', lamps: ['attention', 'attention'], lit: true },
  fromMoss: { is: 'fromMoss', ready: '.moss-newsletter-service__alert', lamps: ['current', 'attention'], lit: true },
};

const ROW = '.moss-newsletter-service';

async function mount(page: Page, scheme: 'light' | 'dark', name: string): Promise<void> {
  await page.setContent(`<!doctype html><html${scheme === 'dark' ? ' data-theme="dark"' : ''}><head><meta charset="utf-8"><style>body{margin:0;padding:24px;background:var(--moss-color-bg)}</style></head><body></body></html>`);
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.evaluate((n) => (globalThis as unknown as { mountScene(n: string): void }).mountScene(n), name);
  const s = SCENES[name];
  if (s.press) {
    await page.locator(`${ROW} .moss-newsletter-service__steps`).waitFor();
    await page.locator('#moss-newsletter-service-key').fill(await page.evaluate(() => (globalThis as unknown as { __key: string }).__key));
    await page.locator(`${ROW} button`, { hasText: /^Connect$/ }).click();
  }
  await page.locator(`${ROW}[data-scene="${s.is}"] ${s.ready}`).first().waitFor();
}

/** What a person would see as wrong in the row: spill, clipping, controls on each other, a lamp that draws nothing. */
function measure(rowSel: string) {
  const row = document.querySelector(rowSel)!;
  const rb = row.getBoundingClientRect();
  const problems: string[] = [];
  const name = (el: Element) => `${el.tagName.toLowerCase()} “${(el.textContent || el.getAttribute('aria-label') || '').trim().slice(0, 40)}”`;
  if (row.scrollWidth > row.clientWidth + 1) problems.push(`row scrolls sideways: ${row.scrollWidth} in ${row.clientWidth}`);
  if (document.documentElement.scrollWidth > innerWidth + 1) problems.push(`page scrolls sideways: ${document.documentElement.scrollWidth} in ${innerWidth}`);
  const controls = [...row.querySelectorAll('select, input, button, a')].filter((el) => el.getBoundingClientRect().width > 0);
  for (const c of controls) {
    const b = c.getBoundingClientRect();
    if (b.left < rb.left - 1 || b.right > rb.right + 1) problems.push(`${name(c)} ${Math.round(b.left)}…${Math.round(b.right)} outside the row ${Math.round(rb.left)}…${Math.round(rb.right)}`);
    if (c.matches('button, a')) {
      const range = document.createRange();
      range.selectNodeContents(c);
      for (const q of range.getClientRects()) {
        if (q.width && (q.left < b.left - 1 || q.right > b.right + 1)) problems.push(`${name(c)} text ${Math.round(q.left)}…${Math.round(q.right)} past its box ${Math.round(b.left)}…${Math.round(b.right)}`);
      }
      if ((c as HTMLElement).scrollWidth > (c as HTMLElement).clientWidth + 1 && c.matches('button')) problems.push(`${name(c)} clips its text`);
    }
  }
  for (let i = 0; i < controls.length; i++) {
    for (let j = i + 1; j < controls.length; j++) {
      const a = controls[i].getBoundingClientRect(), b = controls[j].getBoundingClientRect();
      const w = Math.min(a.right, b.right) - Math.max(a.left, b.left), h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      if (w > 1 && h > 1) problems.push(`${name(controls[i])} covers ${name(controls[j])} by ${Math.round(w)}×${Math.round(h)}`);
    }
  }
  const lamps = [...row.querySelectorAll('.moss-settings-tabs-dot')].map((dot) => {
    const s = getComputedStyle(dot);
    const r = dot.getBoundingClientRect();
    const painted = (s.backgroundColor !== 'rgba(0, 0, 0, 0)' && s.backgroundColor !== 'transparent') || parseFloat(s.borderTopWidth) > 0;
    if (!(r.width > 0 && r.height > 0 && painted)) problems.push(`a lamp draws nothing: ${r.width}×${r.height}, ${s.backgroundColor}, border ${s.borderTopWidth}`);
    return (dot.className.match(/--(current|pending|attention)\b/) ?? [])[1] ?? dot.className;
  });
  return { problems, lamps };
}

for (const scheme of ['light', 'dark'] as const) {
  for (const width of [900, 390] as const) {
    for (const [name, s] of Object.entries(SCENES)) {
      test(`${scheme}, ${width}px: ${name}`, async ({ page }, info) => {
        const errors: string[] = [];
        page.on('pageerror', (e) => errors.push(e.message));
        await page.setViewportSize({ width, height: 620 });
        await mount(page, scheme, name);
        const bg = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--moss-color-bg'));
        expect(bg.trim() === '#faf8f5', 'the colour scheme applied').toBe(scheme === 'light');

        await page.screenshot({ path: info.outputPath(`${name}-${scheme}-${width}.png`), fullPage: true });
        const read = await page.evaluate(measure, ROW);
        expect(read.problems).toEqual([]);
        expect(read.lamps).toEqual(s.lamps);
        const audit = await page.evaluate(detect);
        expect(audit.findings).toEqual([]);
        expect(await page.evaluate(() => (globalThis as unknown as { __attention: boolean[] }).__attention.at(-1))).toBe(s.lit);
        expect(errors).toEqual([]);
      });
    }
  }
}
