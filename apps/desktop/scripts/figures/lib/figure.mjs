// Shared pieces for building docs figures: locate rrweb, curate an event
// stream, emit a self-contained HTML figure, compose several side by side.
//
// A "figure" is one HTML file with the rrweb replayer and the recorded event
// stream inlined. No network, no build step. It drops next to the docs markdown
// and embeds through moss's `.html` passthrough (see
// site/Get Started/Reference files & media.md).

import { readFileSync, existsSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const HERE = dirname(fileURLToPath(import.meta.url));

/** rrweb's browser bundle. `pnpm add -D rrweb` at the repo root, or set RRWEB_DIST. */
export function rrwebDist() {
  const candidates = [
    process.env.RRWEB_DIST,
    resolve(HERE, '../../../node_modules/rrweb/dist'),
    resolve(HERE, '../../../../../node_modules/rrweb/dist'),
  ].filter(Boolean);
  for (const dir of candidates) {
    if (existsSync(resolve(dir, 'rrweb.umd.min.cjs'))) return dir;
  }
  throw new Error(
    'rrweb not found. Run `pnpm add -D rrweb` at the repo root, or set RRWEB_DIST ' +
      'to a directory containing rrweb.umd.min.cjs. Looked in:\n  ' + candidates.join('\n  ')
  );
}

export function rrwebAssets() {
  const d = rrwebDist();
  return {
    js: readFileSync(resolve(d, 'rrweb.umd.min.cjs'), 'utf8'),
    css: readFileSync(resolve(d, 'style.min.css'), 'utf8'),
  };
}

/**
 * Squeeze dead air out of a timeline without touching event content: any gap
 * longer than maxGapMs collapses to maxGapMs and everything after shifts back.
 * Driving an app leaves pauses that read as a stalled figure.
 */
export function compressIdle(events, maxGapMs = 700) {
  let shift = 0;
  let squeezed = 0;
  const out = events.map((e, i) => {
    if (i > 0) {
      const gap = e.timestamp - events[i - 1].timestamp;
      if (gap > maxGapMs) {
        shift += gap - maxGapMs;
        squeezed += gap - maxGapMs;
      }
    }
    return { ...e, timestamp: e.timestamp - shift };
  });
  return { events: out, squeezedMs: squeezed };
}

/**
 * Point a captured stream's URLs at something that will still exist after the
 * app stops. The capture origin is a throwaway localhost port (web) or the
 * `asset://` protocol (app), and both are dead the moment the figure is
 * published.
 *
 * Deliberately a string pass over the SERIALISED stream: URLs show up in
 * attributes, srcset, and inline CSS, and a DOM-shaped walk misses some.
 *
 *   rewriteOrigin: { from, to }   plain prefix swap, the common case
 *   rewrite: (s) => s            recipe-supplied, for anything structural
 */
export function applyRewrites(serialised, recipe) {
  let out = serialised;
  let rewrites = 0;
  if (recipe.rewriteOrigin) {
    const { from, to } = recipe.rewriteOrigin;
    const needle = JSON.stringify(from).slice(1, -1);
    rewrites = out.split(needle).length - 1;
    out = out.split(needle).join(JSON.stringify(to).slice(1, -1));
  }
  let custom = false;
  if (typeof recipe.rewrite === 'function') {
    const before = out;
    out = recipe.rewrite(out);
    custom = out !== before;
    // Same reasoning as the hide-selector guard in capture-web: a rule that
    // matches nothing fails silently, and the figure ships broken images that
    // nobody notices until it is published.
    if (!custom) throw new Error('recipe.rewrite matched nothing — did the URL shape change?');
  }
  return { serialised: out, rewrites, custom };
}

const MIME = {
  '.webp': 'image/webp', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg',
  '.png': 'image/png', '.svg': 'image/svg+xml', '.gif': 'image/gif',
};

/**
 * Fold a figure's local media into the HTML as data URIs, so the figure really
 * is one file — no sidecar asset tree to copy, forget, or half-deploy.
 *
 * Prefers the smallest responsive variant on disk (`foo.w800.webp` over
 * `foo.jpg`) and drops `srcset`, because a data URI has no size to negotiate
 * and the other candidates are not going to exist. That trade is the whole
 * point: a figure is displayed at a few hundred CSS pixels, so the largest
 * variant is dead weight either way.
 *
 * Not the default. On a media-heavy site this is the difference between a
 * ~200 KB figure and a multi-megabyte one — see capture-web's inlineImages
 * note. Reach for it when the figure has to travel alone.
 */
export function inlineLocalAssets(html, baseDir, { readFile, exists }) {
  const cache = new Map();
  const pick = (rel) => {
    if (cache.has(rel)) return cache.get(rel);
    const stem = rel.replace(/(\.w\d+)?\.(webp|jpe?g|png)$/i, '');
    const candidates = [`${stem}.w800.webp`, `${stem}.webp`, rel];
    let uri = null;
    for (const c of candidates) {
      const abs = resolve(baseDir, c);
      if (!exists(abs)) continue;
      const ext = c.slice(c.lastIndexOf('.')).toLowerCase();
      uri = `data:${MIME[ext] ?? 'application/octet-stream'};base64,${readFile(abs).toString('base64')}`;
      break;
    }
    cache.set(rel, uri);
    return uri;
  };

  let inlined = 0;
  let out = html
    // srcset first: leaving it would let the browser pick a candidate we are
    // about to stop shipping.
    .replace(/\\"srcset\\":\\"[^"\\]*\\"/g, '\\"srcset\\":\\"\\"')
    .replace(/\.\\?\/((?:assets|_moss)\/[A-Za-z0-9._%\/-]+?\.(?:webp|jpe?g|png|svg|gif))/gi, (m, rel) => {
      const uri = pick(decodeURIComponent(rel));
      if (!uri) return m;
      inlined++;
      return uri;
    });
  return { html: out, inlined, distinct: [...cache.values()].filter(Boolean).length };
}

/**
 * compressIdle across several streams that must stay in sync.
 *
 * Squeezing each stream on its own re-introduces the drift the shared capture
 * clock was there to prevent: a gap that is dead air in one webview is not
 * necessarily dead air in another, so each stream would shift by a different
 * amount and the panes would slide apart. Idle is decided on the MERGED
 * timeline — a moment is only dead if nothing happened anywhere — and every
 * stream gets the same shift.
 */
export function compressIdleShared(streams, maxGapMs = 700) {
  const all = streams.flatMap((s) => s.events.map((e) => e.timestamp)).sort((a, b) => a - b);
  if (!all.length) return { streams, squeezedMs: 0 };

  // Breakpoints: after time `t`, everything shifts back by `shift`.
  const breaks = [];
  let shift = 0;
  for (let i = 1; i < all.length; i++) {
    const gap = all[i] - all[i - 1];
    if (gap > maxGapMs) {
      shift += gap - maxGapMs;
      breaks.push({ t: all[i], shift });
    }
  }
  const shiftAt = (t) => {
    let s = 0;
    for (const b of breaks) {
      if (b.t > t) break;
      s = b.shift;
    }
    return s;
  };

  return {
    streams: streams.map((s) => ({
      ...s,
      events: s.events.map((e) => ({ ...e, timestamp: e.timestamp - shiftAt(e.timestamp) })),
    })),
    squeezedMs: shift,
  };
}

/**
 * Put several streams on one origin, preserving their offsets from each other.
 *
 * rrweb's Replayer starts each stream at its own first event, so two streams
 * that were recorded together but armed 300 ms apart replay 300 ms apart —
 * exactly the drift that made the first figure show the editor and the site on
 * different pages. Padding each stream back to the shared t0 keeps them honest.
 */
export function alignStreams(streams) {
  const t0 = Math.min(...streams.map((s) => s.events[0].timestamp));
  return streams.map((s) => ({ ...s, startOffsetMs: s.events[0].timestamp - t0 }));
}

/** Recorded viewport, read back off the rrweb meta event. */
export function viewportOf(events, fallback = { width: 1200, height: 700 }) {
  const meta = events.find((e) => e.type === 4);
  return { width: meta?.data?.width ?? fallback.width, height: meta?.data?.height ?? fallback.height };
}

const FRAME_CSS = `
html,body{margin:0;background:transparent}
/* The replayer mounts an <iframe>, and WebKit's UA default is a 2px inset
   border. Scaled down it reads as a stray hairline outside the app window. */
.fig-pane iframe,.fig-stage iframe{border:0!important}
/* The replayer's synthetic cursor parks at 0,0 when the capture never moved a
   real mouse (we drive by command, not by pointer). A stray arrow in the corner
   reads as clutter in a figure about structure. */
.replayer-mouse,.replayer-mouse-tail{display:none!important}
.fig-pane{border-radius:10px;overflow:hidden;background:#fff;
  box-shadow:0 1px 3px rgba(0,0,0,.10),0 8px 28px rgba(0,0,0,.12)}
@media (prefers-color-scheme: dark){.fig-pane{background:#1c1c20}}
.fig-row{display:flex;gap:18px;align-items:flex-start;justify-content:center;flex-wrap:wrap}
.fig-cap{font:13px/1.5 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;
  color:#8a8a8a;text-align:center;margin:10px auto 0}
.fig-panecap{font:12px/1.4 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;
  color:#9a9a9a;text-align:center;margin:7px 0 0}
`;

/**
 * Where each child webview sits, in the SHELL's CSS pixels.
 *
 * Preferred source is each webview's own screen origin, which is what the
 * compositor actually used. Tauri does not always report a per-webview
 * screenX/screenY, so the shell's own chrome rects are the fallback:
 * #moss-preview-container is the slot the preview is tiled into, and
 * --action-panel-width is the inset the shell reserves for the editor.
 *
 * Returns the source it used per pane. Guessing silently is how a figure ends
 * up looking almost-but-not-quite like the app.
 */
export function placeOverlays(geometry, panes) {
  const shell = geometry.stage;
  if (!shell) throw new Error('no geometry for the stage pane — did the shell probe run?');
  const out = {};
  for (const p of panes) {
    if (p.pane === 'stage') continue;

    // An HTTP pane (the site, recorded out-of-process because the shell's
    // iframe is cross-origin) declares which shell rect it stands in for.
    if (p.placeAt) {
      const r = shell.rects?.[p.placeAt];
      if (!r || !r.w || !r.h) {
        throw new Error(`pane "${p.pane}" placeAt "${p.placeAt}": shell reported no such rect (${JSON.stringify(shell.rects)})`);
      }
      out[p.pane] = { x: r.x, y: r.y, w: r.w, h: r.h, source: `shell:${p.placeAt}` };
      continue;
    }

    const g = geometry[p.pane];
    if (!g) throw new Error(`no geometry for pane "${p.pane}"`);

    const dx = g.screen.x - shell.screen.x;
    const dy = g.screen.y - shell.screen.y;
    const originUsable = Number.isFinite(dx) && Number.isFinite(dy) && (dx !== 0 || dy !== 0);
    if (originUsable) {
      out[p.pane] = { x: dx, y: dy, w: g.inner.w, h: g.inner.h, source: 'screen-origin' };
      continue;
    }

    const slot = shell.rects?.previewContainer;
    const inset = parseFloat(shell.actionPanelWidth) || 0;
    if (p.window === 'preview' && slot?.w) {
      out[p.pane] = { ...slot, source: 'shell:#moss-preview-container' };
    } else if (p.window === 'action-panel' && inset) {
      const top = shell.rects?.titlebar?.visible ? shell.rects.titlebar.h : 0;
      out[p.pane] = { x: 0, y: top, w: inset, h: shell.inner.h - top, source: 'shell:--action-panel-width' };
    } else {
      throw new Error(
        `cannot place pane "${p.pane}" (window ${p.window}): no per-webview screen origin and no shell rect. ` +
          `geometry: ${JSON.stringify({ shellRects: shell.rects, inset: shell.actionPanelWidth })}`
      );
    }
  }
  return out;
}

/**
 * Emit a figure that reproduces moss's actual window: the shell as the stage,
 * the child webviews composited onto it at the rects the compositor used.
 *
 * The layout is moss's, not ours. Panes play on one clock, each delayed by the
 * offset it was recorded at, so what the figure shows at time t is what the app
 * showed at time t.
 */
export function emitScene({ scene, scale = 0.5, caption, loopRestMs = 1400, frame = true }) {
  const { js, css } = rrwebAssets();
  const shellPane = scene.panes.find((p) => p.pane === 'stage');
  if (!shellPane) throw new Error('scene has no "stage" pane');
  const stageVp = shellPane.viewport;
  const rects = placeOverlays(scene.geometry, scene.panes);

  const layers = scene.panes.map((p) => ({
    pane: p.pane,
    events: p.events,
    startOffsetMs: p.startOffsetMs ?? 0,
    // The stage fills the figure; every other pane goes where moss put it.
    rect: p.pane === 'stage' ? { x: 0, y: 0, w: stageVp.width, h: stageVp.height } : rects[p.pane],
    vp: p.viewport,
  }));

  // In moss the shell's chrome paints OVER the site iframe (glass titlebar,
  // floating control panel), but a flat overlay stack would bury it under the
  // site layer. So the stage plays twice: once at the bottom for the window
  // background, and once on top showing ONLY the chrome — everything else made
  // invisible and the backdrop transparent, via rrweb's insertStyleRules.
  const chromeAbove = scene.chromeAbove ?? ['#moss-titlebar', '#moss-panel', '#moss-panel-shadow'];
  if (chromeAbove.length && layers.length > 1) {
    layers.push({
      pane: 'stage-chrome',
      events: shellPane.events,
      startOffsetMs: shellPane.startOffsetMs ?? 0,
      rect: { x: 0, y: 0, w: stageVp.width, h: stageVp.height },
      vp: stageVp,
      styleRules: [
        'html, body { background: transparent !important; }',
        'body > * { visibility: hidden !important; }',
        ...chromeAbove.map((sel) => `${sel}, ${sel} * { visibility: visible !important; }`),
      ],
    });
  }

  const totalDur = Math.max(...layers.map((l) => l.startOffsetMs + (l.events.at(-1).timestamp - l.events[0].timestamp)));

  const body = layers
    .map(
      (l) => `<div class="fig-layer" id="lay-${l.pane}" style="left:${l.rect.x}px;top:${l.rect.y}px;width:${l.rect.w}px;height:${l.rect.h}px"></div>`
    )
    .join('\n    ');

  const html = `<!doctype html>
<meta charset="utf-8">
<title>moss figure</title>
<style>
${css}
${FRAME_CSS}
.fig-stage{position:relative;overflow:hidden;${frame ? 'border-radius:10px;box-shadow:0 1px 3px rgba(0,0,0,.10),0 12px 40px rgba(0,0,0,.16)' : ''}}
.fig-stage-inner{position:absolute;left:0;top:0;transform-origin:top left}
.fig-layer{position:absolute;overflow:hidden}
</style>
<div class="fig-stage" style="width:${Math.round(stageVp.width * scale)}px;height:${Math.round(stageVp.height * scale)}px;margin:0 auto">
  <div class="fig-stage-inner" style="width:${stageVp.width}px;height:${stageVp.height}px;transform:scale(${scale})">
    ${body}
  </div>
</div>
${caption ? `<div class="fig-cap">${caption}</div>` : ''}
<script>${js}</script>
<script>
const LAYERS = ${JSON.stringify(layers.map((l) => ({ pane: l.pane, events: l.events, startOffsetMs: l.startOffsetMs, rect: l.rect, vp: l.vp, styleRules: l.styleRules ?? [] })))};
const TOTAL = ${totalDur};
let timers = [];
function start(){
  timers.forEach(clearTimeout); timers = [];
  const players = [];
  for (const l of LAYERS) {
    const root = document.getElementById('lay-' + l.pane);
    root.innerHTML = '';
    const r = new rrweb.Replayer(l.events, {root, speed:1, skipInactive:false, showWarning:false, mouseTail:false, insertStyleRules:l.styleRules});
    // The chrome copy must not intercept the reader's cursor.
    if (l.styleRules.length) root.style.pointerEvents = 'none';
    // Each webview was recorded at its native size, so this is ~1 and exists to
    // absorb rounding rather than to shrink anything.
    const wrap = root.querySelector('.replayer-wrapper');
    if (wrap) {
      wrap.style.transformOrigin = 'top left';
      wrap.style.transform = 'scale(' + (l.rect.w / l.vp.width) + ')';
    }
    // Panes were armed a bridge round-trip apart; hold each one back by the
    // offset it was actually recorded at instead of racing them all from zero.
    if (l.startOffsetMs > 0) timers.push(setTimeout(() => r.play(), l.startOffsetMs));
    else r.play();
    players.push(r);
  }
  window.replayers = players;
}
start();
if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
  setTimeout(() => window.replayers.forEach(r => r.pause(TOTAL)), 50);  // hold the final state
} else {
  setInterval(start, TOTAL + ${loopRestMs});
}
</script>
`;

  return {
    html,
    kb: Math.round(Buffer.byteLength(html) / 1024),
    gzipKb: Math.round(gzipSync(Buffer.from(html)).length / 1024),
    durationMs: totalDur,
    stage: stageVp,
    placement: Object.fromEntries(layers.map((l) => [l.pane, l.rect])),
  };
}

/**
 * Emit one self-contained figure from one or more recorded panes.
 *
 * Panes play on a shared clock, each in its own replayer. They are COMPOSED,
 * not fused: each pane is recorded independently and regenerates independently.
 * Frame-accurate causality between panes is explicitly not promised — see
 * README "Compose, don't fuse".
 */
export function emitFigure({ panes, caption, scale = 1, loopRestMs = 1400 }) {
  const { js, css } = rrwebAssets();

  const prepared = panes.map((p, i) => {
    const vp = viewportOf(p.events);
    // `crop` (in RECORDED pixels) is the focus lever: an app window is sized for
    // working in, not for a figure, so a short document leaves most of the pane
    // empty. Cropping trims dead space without re-recording at a fake viewport.
    const crop = { x: 0, y: 0, width: vp.width, height: vp.height, ...(p.crop ?? {}) };
    const s = p.scale ?? scale;
    return {
      i,
      label: p.label ?? '',
      events: p.events,
      vp,
      crop,
      w: Math.round(crop.width * s),
      h: Math.round(crop.height * s),
      innerScale: s,
      durMs: p.events.at(-1).timestamp - p.events[0].timestamp,
    };
  });

  const totalDur = Math.max(...prepared.map((p) => p.durMs));

  const body = prepared
    .map(
      (p) => `<div>
    <div class="fig-pane" id="pane${p.i}" style="width:${p.w}px;height:${p.h}px"></div>
    ${p.label ? `<div class="fig-panecap">${p.label}</div>` : ''}
  </div>`
    )
    .join('\n  ');

  const html = `<!doctype html>
<meta charset="utf-8">
<title>moss figure</title>
<style>
${css}
${FRAME_CSS}
</style>
<div class="fig-row">
  ${body}
</div>
${caption ? `<div class="fig-cap">${caption}</div>` : ''}
<script>${js}</script>
<script>
const PANES = ${JSON.stringify(
    prepared.map((p) => ({ i: p.i, events: p.events, scale: p.innerScale, vp: p.vp, crop: p.crop }))
  )};
const TOTAL = ${totalDur};
const players = [];
function start(){
  players.length = 0;
  for (const p of PANES) {
    const root = document.getElementById('pane' + p.i);
    root.innerHTML = '';
    const r = new rrweb.Replayer(p.events, {root, speed:1, skipInactive:false, showWarning:false, mouseTail:false});
    // rrweb sizes its wrapper to the recorded viewport; scale it into the pane
    // and, if the pane is cropped, shift the crop origin to the pane's corner.
    // Rightmost transform applies first: translate in recorded px, then scale.
    const wrap = root.querySelector('.replayer-wrapper');
    if (wrap) {
      wrap.style.transformOrigin = 'top left';
      wrap.style.transform =
        'scale(' + p.scale + ') translate(' + -p.crop.x + 'px,' + -p.crop.y + 'px)';
    }
    r.play();
    players.push(r);
  }
  window.replayers = players;
  window.replayer = players[0];
}
start();
if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
  players.forEach(r => r.pause(TOTAL));   // hold the final state, no motion
} else {
  setInterval(start, TOTAL + ${loopRestMs});
}
</script>
`;

  return {
    html,
    kb: Math.round(Buffer.byteLength(html) / 1024),
    gzipKb: Math.round(gzipSync(Buffer.from(html)).length / 1024),
    durationMs: totalDur,
    panes: prepared.map((p) => ({
      label: p.label, events: p.events.length, viewport: p.vp, crop: p.crop, w: p.w, h: p.h,
    })),
  };
}
