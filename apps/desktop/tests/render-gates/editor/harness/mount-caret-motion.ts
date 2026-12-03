import { expect, type Page } from '@playwright/test';
import { build } from 'esbuild';
import { readFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import type {} from './caret-motion-harness';
import type { EditorReferenceResolution } from '@symbiosis-lab/moss-ui';
import { resolveCmPeerAliases } from '../../../../scripts/esbuild-cm-peers.mjs';
import { resolveCssImport } from '../../../../../../scripts/asset-aliases.mjs';

/**
 * Serve the REAL CmEditor (every extension the app ships) with the REAL
 * stylesheet into a page. `editor.css` is inlined with its whole `@import`
 * tree (tokens, editor-tokens, cm-markdown-style, cm-block-embeds, moss-syntax's
 * cm-shortcode-block.css, ...), because `page.addStyleTag` does not follow
 * `@import`. Earlier hand-authored-DOM gates (hung-markers, caret-invariant)
 * load only a subset and never exercise CM's own DOM, so they cannot see
 * caret/atomic-range/widget interactions. One module is swapped: the command
 * carrier, for harness-invoke.ts, so a gate can answer any command.
 */
const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../../..');
function inline(file: string, seen = new Set<string>()): string {
  if (seen.has(file)) return '';
  seen.add(file);
  return readFileSync(file, 'utf8').replace(/@import\s+['"]([^'"]+)['"];/g, (_m, spec: string) => {
    const target = resolveCssImport(file, spec);
    if (!target) throw new Error(`${file}: @import ${spec} resolves nowhere`);
    return inline(target, seen);
  });
}

export const EDITOR_CSS = inline((import.meta.dirname + "/../../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"));

const bundle = (await build({
  entryPoints: [resolve(HERE, 'caret-motion-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  alias: resolveCmPeerAliases(),
  plugins: [{
    name: 'harness-invoke',
    setup(b) {
      const real = resolve(ROOT, 'app/platform/invoke');
      b.onResolve({ filter: /invoke$/ }, (args) =>
        resolve(args.resolveDir, args.path) === real ? { path: resolve(HERE, 'harness-invoke.ts') } : undefined);
    },
  }],
  define: { 'import.meta.env.DEV': 'false' },
  logLevel: 'error',
  write: false,
})).outputFiles[0].text;

const ORIGIN = 'http://caret-motion.test';
// 16x9 grey PNG: the envelope below claims 640x360 (same aspect), so the image
// widgets lay out at a realistic size without shipping a picture.
const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAABAAAAAJCAIAAAC0SDtlAAAAFElEQVR4nGM4c+UOSYhhVMOg0AAALqVl0LSrJ0kAAAAASUVORK5CYII=',
  'base64',
);

/** A solid grey PNG of the given size, for a picture far taller than the pane
 *  (the 16x9 stand-in above is scaled, never this tall). */
function solidPng(w: number, h: number): Buffer {
  const crc = (b: Buffer) => {
    let c = ~0;
    for (const x of b) {
      c ^= x;
      for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
    }
    return ~c >>> 0;
  };
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(crc(body), body.length + 4);
    return out;
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8; // 8-bit, colour type 0: greyscale
  const raw = Buffer.alloc((w + 1) * h, 0x90); // every row: filter 0 + grey
  for (let y = 0; y < h; y++) raw[y * (w + 1)] = 0;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
const TALL = { w: 100, h: 4000 };
const TALL_PNG = solidPng(TALL.w, TALL.h);
/** `tall.png` is a 100x4000 picture the resolver reports with its size;
 *  `tall-unsized.png` is the same file the resolver reports WITHOUT one (a
 *  format the probe cannot size), so it lays out at the column width. Any
 *  other `*-unsized.png` is the 16x9 stand-in, unsized. */
const isTall = (path: string) => /tall(-unsized)?\.png$/.test(path);

/** Stands in for the Rust side the editor asks about references, over the
 *  preview-carrier HTTP transport the editor falls back to outside Tauri
 *  (platform/invoke.ts): every image embed resolves (so image chips/blocks
 *  render at real size), `.md` targets are pages, a target ending in `/` is a
 *  folder, `http(s)` targets are external. Nothing else is invoked. */
function resolveReferences(targets: { text: string; is_embed: boolean }[]): EditorReferenceResolution[] {
  return targets.map((t) => {
    const base = { target: t.text, is_embed: t.is_embed, resolved: null, url: null, anchor: null, resolved_path: null, message: null, candidates: [], folder: null };
    if (/\.(png|jpe?g)$/i.test(t.text)) {
      const size = /-unsized\.png$/.test(t.text) ? { width: null, height: null } : isTall(t.text) ? { width: TALL.w, height: TALL.h } : { width: 640, height: 360 };
      return { ...base, kind: { kind: 'image' }, resolved: { absolute_path: '/fixture/' + t.text, request_url: '/' + t.text, mime_type: 'image/png', ...size, size_bytes: 1, provenance: 'literal', rung_widths: [], offers_original: false } };
    }
    if (t.text.startsWith('#')) return { ...base, kind: { kind: 'anchor' } };
    if (t.text.endsWith('/')) return { ...base, kind: { kind: 'folder-listing' }, folder: { title: 'Dates', direct_child_count: 4, descendant_count: 4 } };
    if (/^https?:/.test(t.text)) return { ...base, kind: { kind: 'external', data: { url: t.text } }, url: t.text };
    return { ...base, kind: { kind: 'link', data: { anchor: null } }, url: '/' + t.text.replace(/\.md$/, '/'), resolved_path: '/fixture/' + t.text };
  });
}

/** The editor never sees frontmatter (it lives in the chip bar), so the body
 *  alone is what gets mounted. */
export const bodyOf = (doc: string): string => doc.replace(/^---\n[\s\S]*?\n---\n/, '');

/** Extra `/__moss/invoke/<command>` answers a gate supplies, keyed by command name. */
export type InvokeStubs = Record<string, (body: Record<string, unknown>) => unknown>;

export async function mountCaretMotion(page: Page, doc: string, size = { width: 900, height: 700 }, title?: string, stubs: InvokeStubs = {}, frontmatter?: Record<string, unknown>): Promise<void> {
  await page.setViewportSize(size);
  await page.route(`${ORIGIN}/**`, (route) => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith('/__moss/source/')) return route.fulfill({ body: isTall(url.pathname) ? TALL_PNG : PNG, contentType: 'image/png' });
    if (url.pathname === '/__moss/invoke/editor_resolve_references') {
      const { targets } = route.request().postDataJSON() as { targets: { text: string; is_embed: boolean }[] };
      return route.fulfill({ json: resolveReferences(targets) });
    }
    if (url.pathname === '/__moss/events') return; // an event stream that never speaks: held open, not retried
    const stub = stubs[url.pathname.replace('/__moss/invoke/', '')];
    if (stub) return route.fulfill({ json: stub(route.request().postDataJSON() as Record<string, unknown>) });
    if (url.pathname.startsWith('/__moss/')) return route.fulfill({ status: 404, body: '' });
    return route.fulfill({ body: '<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>', contentType: 'text/html' });
  });
  await page.goto(`${ORIGIN}/`);
  await page.addStyleTag({ content: '*,*::before,*::after{transition:none!important;animation:none!important}' });
  await page.addStyleTag({ content: 'html,body{margin:0;height:100%}#moss-editor-root{height:100%;display:flex;flex-direction:column}' });
  await page.addStyleTag({ content: EDITOR_CSS });
  await page.addScriptTag({ content: bundle });
  await page.evaluate(([d, t, f]) => window.mountEditor(d, t, f), [doc, title, frontmatter] as [string, string | undefined, Record<string, unknown> | undefined]);
  await expect(page.locator('.cm-content')).toHaveCount(1);
  // The reference resolver batches 100ms and the images then load; measuring
  // before that records the pre-resolution (zero-width chip) layout, which is
  // not what a reader ever sees at rest.
  // Only the image kinds this fixture resolves have pixels to wait for.
  if (/!\[[^\n]*\.(?:png|jpe?g)/i.test(doc)) {
    await page.waitForFunction(() => {
      const imgs = [...document.querySelectorAll<HTMLImageElement>('img.cm-lp-image')];
      // A block picture below the rendered window is not drawn yet (a long
      // document); only wait for one that should be on screen.
      const v = window.__view;
      const doc = v.state.doc.toString();
      let onScreen = false;
      for (const m of doc.matchAll(/^\[?!\[/gm)) if (m.index! >= v.viewport.from && m.index! <= v.viewport.to) onScreen = true;
      return (!onScreen || imgs.length > 0) && imgs.every((i) => i.complete && i.naturalWidth > 0);
    });
    // Draw and measure every picture once, then return to the top. A picture
    // below the rendered window is only an estimated height until it has been
    // drawn, and a press that scrolls into that region would then record a
    // caret before the scroll settles; the document at rest is fully measured.
    const raf = () => page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    for (const top of [1e9, 0]) {
      await page.evaluate((t) => { window.__view.scrollDOM.scrollTop = t; }, top);
      await raf();
      await page.waitForFunction(() => [...document.querySelectorAll<HTMLImageElement>('img.cm-lp-image')].every((i) => i.complete && i.naturalWidth > 0));
      await raf();
    }
  }
}
