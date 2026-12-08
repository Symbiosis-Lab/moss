#!/usr/bin/env node
// build-figure.mjs — turn one or more captured event streams into a single
// self-contained figure.
//
//   node scripts/figures/build-figure.mjs <out-name> [--caption "..."] \
//        <events.json>[:label][:scale][@WxH+X+Y] ...
//
// The optional @geometry crops the pane, in RECORDED pixels — an app window is
// sized for working in, not for a figure.
//
// Several panes compose side by side on a shared clock. They are COMPOSED, not
// fused: each is captured independently and regenerates independently. See
// README "Compose, don't fuse".
//
//   node scripts/figures/build-figure.mjs wb-structure \
//     --caption "Your folders are your site." \
//     out/wb-editor.events.json:"editor":0.5 \
//     out/wb-site-structure.events.json:"published site":0.62

import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { emitFigure, emitScene, inlineLocalAssets } from './lib/figure.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = process.env.FIGURES_OUT ?? resolve(HERE, 'out');
mkdirSync(OUT, { recursive: true });

const argv = process.argv.slice(2);
const name = argv.shift();
if (!name) {
  console.error('usage: build-figure.mjs <out-name> [--caption "..."] <events.json>[:label][:scale][@WxH+X+Y] ...');
  process.exit(2);
}
let caption = '';
let standalone = false;
let assetDir = OUT;
let sceneFile = null;
let stageScale = 0.5;   // NB: pane specs have their own per-pane scale below
const specs = [];
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--caption') { caption = argv[++i]; continue; }
  if (argv[i] === '--standalone') { standalone = true; continue; }
  if (argv[i] === '--asset-dir') { assetDir = resolve(process.cwd(), argv[++i]); continue; }
  if (argv[i] === '--scene') { sceneFile = resolve(process.cwd(), argv[++i]); continue; }
  if (argv[i] === '--scale') { stageScale = Number(argv[++i]); continue; }
  specs.push(argv[i]);
}
if (!sceneFile && !specs.length) { console.error('no event files given'); process.exit(2); }

const panes = (sceneFile ? [] : specs).map((spec0) => {
  // Optional crop, ImageMagick-style geometry in RECORDED pixels: @WxH+X+Y.
  let crop, spec = spec0;
  const geom = spec.match(/@(\d+)x(\d+)(?:\+(\d+)\+(\d+))?$/);
  if (geom) {
    crop = { width: +geom[1], height: +geom[2], x: +(geom[3] ?? 0), y: +(geom[4] ?? 0) };
    spec = spec.slice(0, geom.index);
  }
  // path[:label][:scale] — split from the right so absolute paths survive.
  const parts = spec.split(':');
  let scale = 1, label = '';
  if (parts.length > 1 && /^[0-9.]+$/.test(parts.at(-1))) scale = Number(parts.pop());
  if (parts.length > 1) label = parts.pop();
  const path = parts.join(':');
  const events = JSON.parse(readFileSync(resolve(process.cwd(), path), 'utf8'));
  if (!Array.isArray(events) || !events.length) throw new Error(`empty event stream: ${path}`);
  return { events, label, scale, crop };
});

// --scene reproduces moss's real window: the shell as the stage, the child
// webviews composited onto it at the rects the compositor used. The pane-spec
// form below arranges independent panes side by side, which is right for
// figures that are genuinely two things, and wrong for one app window.
const fig = sceneFile
  ? emitScene({ scene: JSON.parse(readFileSync(sceneFile, "utf8")), scale: stageScale, caption })
  : emitFigure({ panes, caption });

let html = fig.html;
let inlined = null;
if (standalone) {
  const r = inlineLocalAssets(html, assetDir, { readFile: readFileSync, exists: existsSync });
  html = r.html;
  inlined = { refs: r.inlined, files: r.distinct };
}

const file = `${OUT}/figure-${name}${standalone ? '.standalone' : ''}.html`;
writeFileSync(file, html);
console.log(JSON.stringify({
  wrote: file,
  kb: Math.round(Buffer.byteLength(html) / 1024),
  gzipKb: standalone ? null : fig.gzipKb,
  inlined,
  durationMs: fig.durationMs,
  ...(sceneFile ? { stage: fig.stage, placement: fig.placement } : { panes: fig.panes }),
}, null, 2));
