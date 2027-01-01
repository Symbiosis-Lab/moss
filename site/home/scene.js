// The composition (the box width is --ed-w, in the stylesheet).
const GEOM = { cellW: 660, cellH: 620, pad: 80 };
// The real homepages' opening text, edited as the vault's index.md.
const landingDE = window.__LANDING_LOCALE === 'de';
const germanVerse = `Ich muss ein eigenes System schaffen, sonst versklavt mich das eines anderen.  
Ich will nicht grübeln und vergleichen. Meine Aufgabe ist es, zu schaffen.`;
const SEED = '';
const TYPED = landingDE ? germanVerse : window.__LANG === 'zh'
  ? '生在曹洞臨濟有，穿過臨濟曹洞有。\n洞曹臨濟兩俱非，羸羸然若喪家之狗。\n還識得此人麼？\n羅漢道底。'
  : `I must Create a System, or be enslav'd by another Man's.${'  '}
I will not Reason & Compare: my business is to Create.`;
// The picture the writer adds under the verse: what is typed of its name, and the file it finds.
const PICTURE = window.__LANG !== 'zh' ? { query: 'New', file: 'Newton.jpg' }
  : window.__LANDING_LOCALE.toLowerCase() === 'zh-hans' ? { query: '个', file: '个山小像.jpg' } : { query: '個', file: '個山小像.jpg' };
const FINAL = `${SEED}${TYPED}\n\n![[${PICTURE.file}]]`;
const BASE_TEX_W = GEOM.cellW + 2 * GEOM.pad, BASE_TEX_H = GEOM.cellH + 2 * GEOM.pad;
const MAX_PRINT_EDGE = 2048;
let printRect = { x: -GEOM.pad, y: -GEOM.pad, w: BASE_TEX_W, h: BASE_TEX_H };
let pendingPrintRect = null, printGeneration = 0;
let printExpanded = false;
const printW = () => printRect.w, printH = () => printRect.h;
function applyPrintRect(next) {
  printRect = next; printGeneration++;
  if (typeof canvas !== 'undefined' && canvas) {
    canvas.style.left = next.x + 'px'; canvas.style.top = next.y + 'px'; canvas.style.right = 'auto'; canvas.style.bottom = 'auto';
    canvas.style.width = next.w + 'px'; canvas.style.height = next.h + 'px';
  }
}
function setPrintRect(next) {
  if (next.x === printRect.x && next.y === printRect.y && next.w === printRect.w && next.h === printRect.h) return;
  if (typeof running === 'function' && running()) { pendingPrintRect = next; return; }
  applyPrintRect(next); pendingPrintRect = null; sheets.fill(null);
}
function flushPrintRect() { if (pendingPrintRect && !running()) { const next = pendingPrintRect; pendingPrintRect = null; applyPrintRect(next); sheets.fill(null); } }
// The scenes, in the order the copy reaches them: the editor, the site, the three windows, the
// publish control and the close.
const PHASE = ['write', 'live', 'ships', 'deploy', 'share'];
const SHIPS = PHASE.indexOf('ships'), DEPLOY = PHASE.indexOf('deploy'), SHARE = PHASE.indexOf('share');
// The box's leftward spill in the widened shape, as the stylesheet's own
// calc(100% + 32px): scene 4 measures against that shape whatever is on screen.
const SPILL = 32;
// Scene 3's own reserved margin: how far past the preview's own edge the
// layout leaves room for, on either side, for whatever scene 3 needs to show
// or drag past that edge — sized once as a sibling's peek, kept now as the
// original card layout, so the composition's
// own width (VIS_W, PAGE_MAX below) never has to move for scene 3's redesign.
// SIB_MS/STAGGER/LEAD still pace the two background layers' own fade-in on
// arrival — unrelated to any drag, kept exactly as tuned. A pacing complaint
// here is a change to these.
const PEEK = 150, SIB_MS = 320, SIB_STAGGER = 170, SIB_LEAD = 140;
// Scene 4's control. PUB_SCALE/PUB_MS grow it, alone, before anything else
// happens. PUB_BEAT is the pause after growth before the
// targets start popping (below). Going back, the control drops last, after
// PUB_OUT_DELAY, so the targets' own (much shorter) retreat finishes first.
const PUB_SCALE = 2.6, PUB_MS = 420, PUB_BEAT = 120, PUB_OUT_DELAY = 450;
// Scene 5's close. SCRIM is how much paper lies over the footage so the line
// reads off it.
const LOOP_SRC = 'home/scene5-loop/out/v8-press.mp4';
const LOOP_POSTER = 'home/scene5-loop/out/v8-press-poster.jpg';
const SCRIM = 0.72;
// Only the three creative artifacts move. Their initial positions are
// measured against the available viewport when Scene 3 opens.
const S3_ORDER = ['sk', 'nb', 'video'];
// the composition is three layers wide still: the cell, its 32px spill, two peeks
const VIS_W = 660 + 32 + 2 * PEEK;
// The width the copy column is never scaled below: its own full measure, not the
// narrowest it can be set in. A third scene's heading is a long line, and the
// composition gives ground to it rather than breaking it in three.
const COPY_MIN = 440;
// The whole composition, capped at what it needs and no more, so a wide screen
// does not pull the sheets and the copy apart: once a fixed 1440, now what
// three sheets and a full measure add up to.
const PAGE_MAX = 56 + VIS_W + 96 + COPY_MIN;
// Text geometry chooses a boundary and progress; the visual track renders it.


for (const [k, v] of Object.entries({ '--peek': PEEK + 'px',
  '--sib-ms': SIB_MS + 'ms', '--sib-stagger': SIB_STAGGER + 'ms', '--sib-lead': SIB_LEAD + 'ms', '--vis-w': VIS_W + 'px', '--page-max': PAGE_MAX + 'px',
  '--pub-k': String(PUB_SCALE), '--pub-ms': PUB_MS + 'ms', '--pub-out-delay': PUB_OUT_DELAY + 'ms', '--scrim': String(SCRIM) }))
  document.documentElement.style.setProperty(k, v);

const $ = (id) => document.getElementById(id);
const stage = $('stage'), box = $('box'), canvas = $('gl'), cell = $('cell');
const edFrame = $('ed'), shFrame = $('sh'), vdFrame = $('vd');
const five = $('five'), loopVid = $('loop');
const page = document.querySelector('.page');
// one frame per scene; scenes 2 and 3 are both moss's shell, around a different
// page, and scene 4 is that same frame cut down to the publish control. Scene 5
// has no frame and is never printed: no wash reaches it.
const FRAMES = [edFrame, shFrame, vdFrame, vdFrame];
const scenesEl = [...document.querySelectorAll('.scene')];
const clamp01 = (v) => Math.min(1, Math.max(0, v));
const clampTo = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const smooth = (a, b, t) => { const x = clamp01((t - a) / (b - a)); return x * x * (3 - 2 * x); };
const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;

// Scene 1's plates: every image the real home
// page uses — blakesnotebook.com's own 9, zhudasnotebook.com's own 7 (two of
// its <img>s repeat a collection cover, so 7 distinct files) — not a crop of
// the article scene 2 shows. The plate directories are 640px, quality-70
// derivatives of those live images, sized for loose sheets that render at
// 160–260 CSS px without making the hidden preview frames use lower-resolution
// article assets.
// Each plate's file and its width / height: a loose sheet has its image's own shape.
const PLATE_SET = window.__LANG === 'zh'
  ? { dir: 'home/zhuda/plates', images: { '376d25daf9aa.jpg': 280 / 640, '3926a51d36d5.jpg': 640 / 622, '9e4725e1101e.jpg': 640 / 472, 'e265c76d268f.jpg': 426 / 640, 'e4772754b3b1.jpg': 337 / 640, 'e65a0ba027e5.jpg': 426 / 640, 'eab0bc5785fa.jpg': 318 / 640 } }
  : { dir: 'home/blake/plates', images: { '3b119ebffab3.jpg': 475 / 640, 'b8dcbfe35cbd.jpg': 640 / 490, '38211f928ad5.jpg': 534 / 640, '171a382c9cc2.jpg': 531 / 640, '771aaf08cedb.jpg': 640 / 456, 'f34b78575d36.jpg': 640 / 326, '50e62b346c5f.jpg': 492 / 640, '5ac4f7fb652f.jpg': 640 / 237, '0bb22b56b263.jpg': 468 / 640 } };
// Where a plate may live, in #cell's own coordinates. The viewport-aware
// bounds let a reader drag beyond the resting sheet while the print rectangle
// grows to include the visible domain; the state textures remain bounded.
function plateScatterBounds() {
  const edW = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--ed-w')) || 520;
  const margin = 14;
  const r = cell.getBoundingClientRect(), scale = r.width / GEOM.cellW || 1;
  return { xMin: Math.max(-360, (margin - r.left) / scale), xMax: GEOM.cellW - edW + 60, yMin: -GEOM.pad + margin, yMax: GEOM.cellH + GEOM.pad - margin };
}
function plateBounds() {
  const r = cell.getBoundingClientRect(), s = Math.max(SCALE, 0.5), margin = 80, limit = 1800;
  const visible = { xMin: -r.left / s, xMax: (innerWidth - r.left) / s, yMin: -r.top / s, yMax: (innerHeight - r.top) / s };
  return { xMin: Math.max(-limit, visible.xMin - margin), xMax: Math.min(limit, Math.max(GEOM.cellW + GEOM.pad, visible.xMax + margin)), yMin: Math.max(-limit, visible.yMin - margin), yMax: Math.min(limit, Math.max(GEOM.cellH + GEOM.pad, visible.yMax + margin)) };
}
// The water around everything printed: a wash that spreads past the canvas's edge is cut off in a
// straight line there, so it must be wider than dense ink spreads before it thins.
const INK_ROOM = 220;
function currentPrintRect() {
  let xMin = -INK_ROOM, yMin = -INK_ROOM, xMax = GEOM.cellW + INK_ROOM, yMax = GEOM.cellH + INK_ROOM;
  for (const pl of document.querySelectorAll('.plate')) { xMin = Math.min(xMin, pl.offsetLeft - INK_ROOM); yMin = Math.min(yMin, pl.offsetTop - INK_ROOM); xMax = Math.max(xMax, pl.offsetLeft + pl.offsetWidth + INK_ROOM); yMax = Math.max(yMax, pl.offsetTop + pl.offsetHeight + INK_ROOM); }
  if (typeof CARDS !== 'undefined') for (const c of Object.values(CARDS)) {
    if (!c.pose) continue;
    xMin = Math.min(xMin, c.pose.x - INK_ROOM); yMin = Math.min(yMin, c.pose.y - INK_ROOM);
    xMax = Math.max(xMax, c.pose.x + c.width * c.pose.s + INK_ROOM); yMax = Math.max(yMax, c.pose.y + c.height * c.pose.s + INK_ROOM);
  }
  xMin = Math.max(-MAX_PRINT_EDGE, xMin); yMin = Math.max(-MAX_PRINT_EDGE, yMin);
  xMax = Math.min(MAX_PRINT_EDGE, xMax); yMax = Math.min(MAX_PRINT_EDGE, yMax);
  return { x: xMin, y: yMin, w: xMax - xMin, h: yMax - yMin };
}
// Random per load; the only requirement is that it reads
// as a scatter and not a grid, and that nothing clips off-viewport (the
// initial scatter uses its own resting bounds, while dragged plates use the
// viewport-aware bounds above, and the print domain follows them).
// margin sits well inside the page's real left gutter at every viewport this
// composition scales to) or piles unreadably (the greedy least-overlap pick
// below). Each plate tries a handful of random rects and keeps the one that
// overlaps existing plates least, rather than a single blind draw.
function scatterPlates(plates) {
  const b = plateScatterBounds();
  const rand = (lo, hi) => lo + Math.random() * (hi - lo);
  const rects = [];
  for (const pl of plates) {
    const aspect = PLATE_SET.images[pl.dataset.lqip] || 1;
    const long = Math.round(rand(190, 280));
    // the short side keeps a floor, and the long side follows it so the plate keeps its image's shape
    const short = Math.max(96, Math.round(aspect >= 1 ? long / aspect : long * aspect));
    const w = aspect >= 1 ? Math.round(short * aspect) : short, h = aspect >= 1 ? short : Math.round(short / aspect);
    const xHi = Math.max(b.xMin, b.xMax - w), yHi = Math.max(b.yMin, b.yMax - h);
    let bx = b.xMin, by = b.yMin, best = Infinity;
    for (let t = 0; t < 40 && best > 0; t++) {
      const x = rand(b.xMin, xHi), y = rand(b.yMin, yHi);
      let score = 0;
      for (const r of rects) score += Math.max(0, Math.min(x + w, r.x + r.w) - Math.max(x, r.x)) * Math.max(0, Math.min(y + h, r.y + r.h) - Math.max(y, r.y));
      if (score < best) { best = score; bx = x; by = y; }
    }
    rects.push({ x: bx, y: by, w, h });
    pl.style.left = bx + 'px'; pl.style.top = by + 'px'; pl.style.width = w + 'px'; pl.style.height = h + 'px';
    pl.style.setProperty('--r', (Math.round(rand(-7, 7) * 10) / 10) + 'deg');
  }
}
function buildPlates() {
  const els = Object.keys(PLATE_SET.images).map((key) => {
    const pl = document.createElement('div');
    pl.className = 'plate'; pl.id = 'p-' + key; pl.dataset.lqip = key;
    const im = document.createElement('img');
    im.alt = ''; im.decoding = 'async'; im.dataset.src = PLATE_SET.dir + '/' + key;
    pl.appendChild(im);
    return pl;
  });
  cell.prepend(...els);
  scatterPlates(els);
  return els;
}
const plateEls = buildPlates();

// Each local homepage image fades in after decoding.
plateEls.forEach((pl) => { const im = pl.querySelector('img'); im.addEventListener('load', () => im.classList.add('in')); im.src = im.dataset.src; });

// Fit: the cell is a fixed composition; smaller windows scale it as one.
let SCALE = 1, baseScale = 1;
const mobileLayout = () => innerWidth <= 900;
const opening = document.getElementById('intro');
const openingTitle = opening.querySelector('h1');
// The title is ink too. On desktop the reader's first scroll lets its ink go into water, in a small
// simulation of its own over the heading, the way the scenes' ink goes (INK), so the paper is clear
// by the time scene 1's copy is at rest; a turn back up gathers the title from the same frames. The
// canvas lies over the heading and TITLE_PAD beyond it for the ink to spread into.
const TITLE_PAD = 90;
// How ink lets go, for the scenes and the title alike: like a painted sheet laid flat on still water.
// No splash, no current and no stirring to one colour: the ink lifts off soon and opens where it lay,
// dense colour running apart faster than thin (bloom, over a reach of a few cells), turning over in
// small eddies with no direction (flow, flowSize), and thinning into the water's depth (dilute) until
// little of it is left to see. Grid cells and steps, as the engine's.
const INK = { splash: 0, mix: 0, stir: 0, curl: 0, flow: .5, flowSize: 35, diffuse: .25, bloom: .8, reach: 4, lift: 3, liftRamp: .4, dilute: .014, diluteFrom: .35, rain: 2, open: 1.5 };
let titleWash = null;   // taken once the page is idle; false where it cannot be
function graphemesOf(text) {
  if (window.Intl?.Segmenter) return [...new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(text)];
  const out = []; let index = 0;
  for (const segment of text) { out.push({ segment, index }); index += segment.length; }
  return out;
}
function titlePrint(w, h, k) {
  const c = document.createElement('canvas'); c.width = Math.round(w * k); c.height = Math.round(h * k);
  // the page's language picks the same fallback faces the heading's own CJK punctuation uses
  c.lang = document.documentElement.lang; c.style.display = 'none'; openingTitle.appendChild(c);
  const g = c.getContext('2d'), cs = getComputedStyle(openingTitle), box = openingTitle.getBoundingClientRect();
  g.lang = c.lang;
  g.scale(k, k); g.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`; g.fillStyle = cs.color;
  const ascent = g.measureText('Hg').fontBoundingBoxAscent;
  // every character where the page set it: the heading's own wrapping, tracking and kerning
  // (by grapheme, so a character outside the BMP stays whole; the heading sets no ligatures)
  const walk = document.createTreeWalker(openingTitle, NodeFilter.SHOW_TEXT), range = document.createRange();
  for (let node = walk.nextNode(); node; node = walk.nextNode()) for (const { segment, index } of graphemesOf(node.data)) {
    if (!segment.trim()) continue;
    range.setStart(node, index); range.setEnd(node, index + segment.length);
    const r = range.getBoundingClientRect();
    g.fillText(segment, r.left - box.left + TITLE_PAD, r.top - box.top + TITLE_PAD + ascent);
  }
  c.remove();
  return c;
}
// ?diag=N shows one state layer raw and opaque in place of the wash, to see
// which carries an artifact (the Mac's GPU path has shown faults the Linux
// harness cannot); the engine compiles it into the display shader only when
// asked for.
const DIAG = parseInt(new URLSearchParams(location.search).get('diag') || '0', 10) || 0;
function takeTitleWash() {
  const w = openingTitle.offsetWidth + 2 * TITLE_PAD, h = openingTitle.offsetHeight + 2 * TITLE_PAD;
  const canvas = document.createElement('canvas'); canvas.id = 'title-gl'; canvas.setAttribute('aria-hidden', 'true');
  openingTitle.appendChild(canvas);
  const s = MossWatercolor.createSim({ canvas, texW: w, texH: h, divisor: 2, diagMode: DIAG, rect: () => ({ x: -TITLE_PAD, y: -TITLE_PAD, w, h }) });
  if (!s) { canvas.remove(); return false; }
  // the title's ink lets go into water over its whole canvas, and is all but gone by the end
  const k = Math.min(2, devicePixelRatio || 1), water = document.createElement('canvas');
  water.width = Math.round(w * k); water.height = Math.round(h * k);
  water.getContext('2d').fillRect(0, 0, water.width, water.height);
  const side = s.sceneSide(titlePrint(w, h, k), water, { look: { ...INK, dilute: .04, diluteFrom: .2 } });
  return { sim: s, side, canvas, w, h, u: 0, raf: 0 };
}
function prepareTitle() {
  if (mobileLayout() || reduce || titleWash !== null) return;
  titleWash = takeTitleWash();
  updateOpening();
}
// After a resize: a heading reflowed is a different print, a page widened past
// the phone layout needs its first, and one narrowed to it needs none. The next
// idle moment takes whatever is owed.
function refitTitle() {
  if (titleWash === false) return;
  if (titleWash && !mobileLayout() && openingTitle.offsetWidth + 2 * TITLE_PAD === titleWash.w && openingTitle.offsetHeight + 2 * TITLE_PAD === titleWash.h) return;
  if (titleWash) {
    cancelAnimationFrame(titleWash.raf); titleWash.sim.dispose(); titleWash.canvas.remove();
    titleWash = null; openingTitle.style.color = '';
  }
  whenIdle(prepareTitle);
}
// u is how far the title has gone, 0 standing and 1 flushed off the sheet.
function titleDissolve(u) {
  if (!titleWash) { openingTitle.style.opacity = titleWash === false ? String(1 - u) : ''; return; }
  const wash = titleWash;
  if (u === wash.drawn) return;   // called every frame; the same place on the page is the same frame
  wash.u = u;
  wash.canvas.style.display = u > 0 && u < 1 ? 'block' : 'none';
  openingTitle.style.color = u > 0 ? 'transparent' : '';
  // the recording runs ahead of the reader over the first few frames, then this is a draw
  const frame = () => {
    wash.raf = 0;
    if (titleWash !== wash) return;
    const more = !wash.sim.sideRecorded(wash.side);
    if (more) wash.sim.recordSide(wash.side, STEPS_PER_FRAME);
    wash.sim.playSides(wash.side, wash.u, null, 0, 0, wash.u * PLAY_OUT);
    wash.canvas.style.opacity = String(1 - smooth(.85, 1, wash.u));   // the last of it goes with the water
    if (more) wash.raf = requestAnimationFrame(frame);
    else wash.drawn = wash.u;
  };
  if (!wash.raf) frame();
}
function updateOpening() {
  // On phones the opening and first scene are ordinary document flow. Their
  // geometry is established once in fit(); scrolling only moves that flow.
  if (mobileLayout()) return;
  const y = scrollY;
  const visible = Math.max(0, opening.getBoundingClientRect().bottom);
  const introP = Math.min(1, visible / Math.max(1, opening.offsetHeight));
  const first = document.querySelector('#c1 .scene-text').getBoundingClientRect();
  // rounded as restY(0) rounds it, so the title is gone on the pixel the page rests on
  const firstRest = Math.max(1, Math.round(scrollY + (first.top + first.bottom) / 2 - innerHeight * .5));
  const titleP = clamp01(1 - y / firstRest);
  // The opening's scale and lift end with its title, so scene 1 arrives at the
  // same stage pose scene 2 morphs from. The copy can still occupy the opening
  // beat; it must not leave the live paper smaller or lower than its print.
  const stageIntroP = introP * titleP;
  const introScale = .4 + .1 * clamp01((innerHeight - 720) / 480);
  SCALE = baseScale * (1 - (1 - introScale) * stageIntroP);
  setRootVar('--s', String(SCALE));
  // the sentence and sign-up under the title leave with it, and take no press or focus once gone
  setRootVar('--opening-more', String(smooth(.55, .95, titleP)));
  setRootVar('--opening-seen', titleP > .55 ? 'visible' : 'hidden');
  // reduced motion: no ink, the opening simply fades as the copy arrives under it
  if (!reduce) titleDissolve(1 - titleP);
  else openingTitle.style.opacity = titleP < 1 ? String(smooth(.7, 1, titleP)) : '';
  // CSS pins the visual from the document opening. Only the intro moves it;
  // once titleP is zero there is no scroll-position compensation to chase.
  const pageStart = parseFloat(document.documentElement.style.getPropertyValue('--page-start')) || 0;
  setRootVar('--opening-lift', (titleP * (Math.max(0, pageStart - y) - visible * .33)) + 'px');
}
// A write to a custom property on the root restyles the whole page even when
// the value is the one it already has, and updateOpening runs every frame.
function setRootVar(name, value) {
  const root = document.documentElement.style;
  if (root.getPropertyValue(name) !== value) root.setProperty(name, value);
}
function fit() {
  const sw = (Math.min(innerWidth, PAGE_MAX) - 56 - 96 - COPY_MIN) / VIS_W;
  const mobileScale = Math.min((innerWidth - 32) / 820, 366 / 750);
  // Mobile browser chrome changes innerHeight while the reader scrolls. Size
  // the visual from width so that an address-bar resize cannot move the band.
  const visualHeight = mobileLayout() ? Math.min(390, Math.max(260, mobileScale * 750 + 24)) : Math.min(innerHeight * .48, 390);
  baseScale = mobileLayout() ? mobileScale : Math.max(.5, Math.min(1, sw, (innerHeight - 96) / GEOM.cellH));
  const root = document.documentElement.style;
  root.setProperty('--layout-s', String(baseScale));
  root.setProperty('--page-start', (document.querySelector('.page').getBoundingClientRect().top + scrollY) + 'px');
  if (mobileLayout()) { SCALE = baseScale; root.setProperty('--s', String(SCALE)); }
  root.setProperty('--mobile-vis-h', visualHeight + 'px');
  if (mobileLayout()) {
    // Scene 1's scattered plates extend about 70 composition pixels above #stage.
    // Keep that paint inside #vis so its sticky top is the visible top.
    root.setProperty('--mobile-stage-overhang', (70 * baseScale) + 'px');
    root.setProperty('--mobile-dwell', Math.min(340, Math.max(220, visualHeight * .9)) + 'px');
  }
  document.getElementById('vis').inert = mobileLayout();
  updateOpening();
  if (printExpanded) setPrintRect(currentPrintRect());
}
// a close frozen across a resize holds its visual where the new layout pins it, or lets it go on a phone
addEventListener('resize', () => { fit(); refitTitle(); if (orbitFrozen) holdVisual(true); }); fit();
  document.fonts.ready.then(() => { fit(); whenIdle(prepareTitle); });
scatterPlates(plateEls);

// The shallow-water pigment simulation (Curtis et al. 1997) that drives every
// scene transition -- the shaders, the solver and the recorded-dispersion
// playback that turns two prints into a three-phase wash -- now lives in
// home/vendor/moss-watercolor/moss-watercolor.js, a checked-in build of
// packages/moss-watercolor (same repo, loaded as a classic script since this
// page has no module bundler). createSim/advance below are that package's.
//
// Phones display the wash at less than half its design size.
const simOptions = () => ({ canvas, texW: BASE_TEX_W, texH: BASE_TEX_H, divisor: mobileLayout() ? 4 : 2, diagMode: DIAG, rect: () => printRect });
let sim = MossWatercolor.createSim(simOptions());
// Wherever the cursor is, a scroll gesture moves the page and nothing else. The
// editor and the preview are live documents with their own scroll containers,
// so each frame has its own scrolling switched off and the browser chains the
// gesture to the page on its own; hover, cursor and clicks are untouched.
// It used to cancel the wheel inside each frame and call `scrollBy` for it,
// which both chained and scrolled: measured 2026-09-14, a wheel over the
// composition moved the page twice as far as the same wheel over the margin,
// and a touch drag over it moved nothing at all. Cancelling the reader's own
// gesture is the one thing this page may never do.
{
  const inert = (doc) => {
    if (!doc || doc.__inert) return; doc.__inert = true;
    // the preview itself stays a real page: it scrolls under the wheel, and
    // hands the wheel up to this page only when it has no further to go
    const fe = doc.defaultView && doc.defaultView.frameElement;
    if ((window.__LANG === 'zh' || landingDE) && (fe?.id === 'ed' || fe?.id === 'sh' || (landingDE && fe?.id === 'vd'))) {
      const hant = window.__LANDING_LOCALE === 'zh-hant';
      const strings = landingDE ? {
        'Date':'Datum', 'Jun 1, 1790':'1. Juni 1790', 'Write, or type / for blocks':'Schreiben oder / für Blöcke eingeben',
        'Numbered List':'Nummerierte Liste', 'Callout':'Hinweis', 'Divider':'Trennlinie', 'Gallery':'Galerie', 'Heading':'Überschrift',
        'New page':'Neue Seite', 'Toggle full width':'Volle Breite umschalten', 'Edit page':'Seite bearbeiten',
        'Go back':'Zurück', 'Go forward':'Vorwärts', 'Toggle desktop/mobile preview':'Zwischen Desktop und Mobilansicht wechseln',
        'Settings':'Einstellungen', 'Add channel':'Kanal hinzufügen', 'Publish site':'Website veröffentlichen',
        'Open editor':'Editor öffnen', 'Import from URL':'Von URL importieren',
        'Publish':'Veröffentlichen', 'Cancel':'Abbrechen', 'Confirm':'Bestätigen', 'Later':'Später',
        'This Page':'Diese Seite', 'Child Pages':'Unterseiten', 'Live preview':'Live-Vorschau', 'Source':'Quelltext',
        'Writing mode':'Schreibmodus', 'Untitled':'Ohne Titel', 'New Page':'Neue Seite', 'New Folder':'Neuer Ordner',
      } : hant ? {
        'New page':'新增頁面', 'Toggle full width':'切換全寬', 'Edit page':'編輯頁面',
        'Go back':'返回', 'Go forward':'前進', 'Toggle desktop/mobile preview':'切換桌面／行動版預覽',
        'Settings':'設定', 'Website':'網站', 'Add channel':'新增管道', 'Publish site':'發布網站',
        'Open editor':'開啟編輯器', 'Import from URL':'從 URL 匯入',
        'Publish':'發布', 'Publish site':'發布網站', 'Cancel':'取消', 'Confirm':'確認', 'Later':'稍後',
        'Settings':'設定',
        'This Page':'此頁面', 'Child Pages':'子頁面', 'Live preview':'即時預覽', 'Source':'原始碼',
        'Writing mode':'寫作模式', 'Untitled':'未命名', 'New Page':'新增頁面', 'New Folder':'新增資料夾',
      } : {
        'New page':'新建页面', 'Toggle full width':'切换全宽', 'Edit page':'编辑页面',
        'Go back':'后退', 'Go forward':'前进', 'Toggle desktop/mobile preview':'切换桌面／移动版预览',
        'Settings':'设置', 'Website':'网站', 'Add channel':'添加渠道', 'Publish site':'发布网站',
        'Open editor':'打开编辑器', 'Import from URL':'从 URL 导入',
        'Publish':'发布', 'Publish site':'发布网站', 'Cancel':'取消', 'Confirm':'确认', 'Later':'稍后',
        'Settings':'设置',
        'This Page':'此页面', 'Child Pages':'子页面', 'Live preview':'实时预览', 'Source':'源代码',
        'Writing mode':'写作模式', 'Untitled':'未命名', 'New Page':'新建页面', 'New Folder':'新建文件夹',
      };
      const translateTree = (root) => {
        if (!root) return;
        if (root.nodeType === 3) { const value = strings[root.nodeValue.trim()]; if (value) root.nodeValue = root.nodeValue.replace(root.nodeValue.trim(), value); return; }
        const walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT);
        const nodes = []; while (walker.nextNode()) nodes.push(walker.currentNode);
        nodes.forEach((node) => { const value = strings[node.nodeValue.trim()]; if (value) node.nodeValue = node.nodeValue.replace(node.nodeValue.trim(), value); });
      };
      translateTree(doc.body);
      const translateAttrs = (el) => {
        if (!el || el.nodeType !== 1) return;
        for (const attr of ['data-tooltip', 'aria-label', 'placeholder', 'title']) {
          const value = strings[el.getAttribute(attr)];
          if (value) el.setAttribute(attr, value);
        }
      };
      doc.querySelectorAll('[data-tooltip], [aria-label], [placeholder], [title]').forEach(translateAttrs);
      new MutationObserver((records) => records.forEach((record) => { translateAttrs(record.target); if (record.type === 'childList') record.addedNodes.forEach(translateTree); })).observe(doc, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-tooltip', 'aria-label', 'placeholder'] });

      doc.documentElement.lang = landingDE ? 'de' : hant ? 'zh-Hant' : 'zh-Hans';
    }
    if (fe && fe.id === 'ed') {
      const style = doc.createElement('style');
      // The editor puts its path away while its writer types, until the pointer moves; here nobody's pointer will.
      style.textContent = '.nav-bc-strip.moss-quiet-chrome-faded { opacity: 1; } .landing-playback .insert-bar, .landing-playback .editor-band { opacity: .42; pointer-events: none; transition: none !important; } .landing-playback .insert-bar *, .landing-playback .editor-band * { transition: none !important; }';
      doc.head.appendChild(style);
    }
    if (fe && fe.id === 'sh') {
      // what the landing adds to the harvested shell (home/landing-shell.js, beside this page), kept out of the harvest so a refresh keeps it
      const additions = doc.createElement('script'); additions.src = '../landing-shell.js'; doc.head.appendChild(additions);
      const preview = doc.getElementById('moss-preview-iframe');
      const suppressPreviewLinks = () => {
        const previewDoc = preview && preview.contentDocument;
        if (!previewDoc || previewDoc.__landingLinksInert) return;
        previewDoc.__landingLinksInert = true;
        previewDoc.addEventListener('click', (event) => {
          if (event.target.closest?.('a')) { event.preventDefault(); event.stopImmediatePropagation(); }
        }, true);
      };
      if (preview) { preview.addEventListener('load', suppressPreviewLinks); suppressPreviewLinks(); }
    }
    // and it is always the light theme: the scene is a light page, whatever the OS prefers
    // and it shows no scrollbar: a classic scrollbar (a mouse plugged into a
    // Mac shows one) narrows the live page by 15px against its print, which is
    // laid out with none, and the picture shifted as the sheet cured
    if (fe && fe.id === 'moss-preview-iframe') {
      doc.documentElement.dataset.theme = 'light';
      const st = doc.createElement('style');
      st.textContent = 'html, body[data-typesetting="vertical"] { scrollbar-width: none; } html::-webkit-scrollbar, body[data-typesetting="vertical"]::-webkit-scrollbar { display: none; }';
      doc.head.appendChild(st);
      // The harvested vertical page keeps native horizontal trackpad scrolling.
      // A conventional mouse wheel moves its columns, without a visible bar.
      if (doc.body?.dataset.typesetting === 'vertical') doc.addEventListener('wheel', (event) => {
        if (event.ctrlKey || Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return;
        const body = doc.body, before = body.scrollLeft;
        const delta = event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? body.clientWidth : 1);
        body.scrollLeft -= delta;
        event.stopImmediatePropagation();
        if (body.scrollLeft !== before) event.preventDefault();
      }, { passive: false, capture: true });
      return;
    }
    doc.documentElement.style.overflow = 'hidden'; if (doc.body) doc.body.style.overflow = 'hidden';
    doc.querySelectorAll('iframe').forEach((f) => { const go = () => inert(f.contentDocument); f.addEventListener('load', go); if (f.contentDocument && f.contentDocument.readyState === 'complete') go(); });
  };
  for (const id of ['ed', 'sh', 'vd']) { const f = document.getElementById(id); const go = () => inert(f.contentDocument); f.addEventListener('load', go); if (f.contentDocument && f.contentDocument.readyState === 'complete') go(); }
}
// The editor's surface takes the page colour: the wash is a multiply layer and
// cannot paint a surface lighter than the page, so the live editor and its
// print must agree on it.
{ const f = document.getElementById('ed');
  const tint = () => f.contentDocument.documentElement.style.setProperty('--moss-color-bg', getComputedStyle(document.documentElement).getPropertyValue('--bg').trim());
  f.addEventListener('load', tint); if (f.contentDocument && f.contentDocument.readyState === 'complete') tint(); }

// ── Scenes: the pinned visual shows one scene at a time ───────────────────
// shown: the scene standing on the stage (0 write, 1 live, ...). target: the scene the copy on screen
// asks for. The chase (below) runs the picture from one to the other.
let shown = 0, target = 0, phase = 'idle';
let ed = null, sh = null, vd = null;
// A change in flight holds the phase at 'morph' until the scene it lands on stands.
const running = () => phase === 'morph';
// T_TOTAL and PLAY_OUT come from the engine's own DEFAULT_PRESET, so this page and the package it
// loads cannot quietly disagree: T_TOTAL paces the carried Publish control, PLAY_OUT is where a leg's
// outgoing wash is fully mixed.
const { stepsPerFrame: STEPS_PER_FRAME, tTotal: T_TOTAL, playOut: PLAY_OUT, playIn: PLAY_IN } = MossWatercolor.DEFAULT_PRESET;
// The stiffness of the spring a scene 3 card settles on: SwiftUI's half-second spring at mass 1,
// critically damped (springStep takes c = 2*sqrt(k)).
const CARD_K = 160;

function sceneClasses(scene) { stage.classList.toggle('live', scene >= 1); stage.dataset.scene = String(scene); }
function editorPlayback(active) {
  const doc = edFrame.contentDocument;
  if (doc) { doc.documentElement.classList.toggle('landing-playback', active); if (active) doc.querySelector('.insert-bar')?.classList.add('dim', 'visible'); }
}
// The grounds' opacity: the shadow of the scene being shown, faded as its
// sheet wets and returned as the next one dries. The approach is eased so a
// late turnaround does not snap the destination ground to nothing.
const gOp = [1, 0];
function ground(a, b) { gOp[0] = a; gOp[1] = b; stage.style.setProperty('--g0', a.toFixed(3)); stage.style.setProperty('--g1', b.toFixed(3)); }
// There are two sheet shapes, not four: the editor's, and the widened one that
// scenes 2 and 3 share. So a 2 to 3 wash never touches the ground at all, and
// scene 4 is under neither of them — the sheet itself has gone and what is left
// on the paper is the control, which carries no window shadow.
const GROUND = [[1, 0], [0, 1], [0, 1], [0, 0], [0, 0]];
function groundAt(scene) { ground(...GROUND[scene]); }

// ── Scene 4's control: the shell's own, measured rather than copied ───────
// Where the control is and how big it is are read from the shell, never written
// here: its frame is a fixed cellW+SPILL by cellH whatever the box is doing, so
// the rect the shell reports is already in the box's own coordinates. What the
// stylesheet needs from it is the circle to cut (centre and radius) and the
// distance from there to the middle of the cell, where the grown control lands
// and where every target orbits.
const fanEl = $('fan');
let pubR = 25;
const publishButton = () => vdFrame.contentDocument?.querySelector('.moss-publish-button');
function measurePub() {
  const btn = publishButton();
  const r = btn && btn.getBoundingClientRect();
  if (!r || !r.width) return false;
  const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
  pubR = r.width / 2;
  for (const [k, v] of Object.entries({ '--pub-cx': cx + 'px', '--pub-cy': cy + 'px', '--pub-r': pubR + 'px',
    '--pub-dx': (GEOM.cellW / 2 + SPILL - cx) + 'px', '--pub-dy': (GEOM.cellH / 2 - cy) + 'px' }))
    stage.style.setProperty(k, v);
  return true;
}

// ── Scene 4's targets: one circle per deploy target, run by d3-force ──────
// The deploy target list itself is never hardcoded here: home/scene4/logos/ is a
// rights audit in progress, other hands add and re-verify entries in
// targets.json while this scene only reads it. Each entry's own `file` and
// `allowed_on_circle` decide whether a circle shows a real mark or the
// fallback name — see buildCircle — so a target moving from unclear to
// cleared needs no code change on this side either.
let TARGETS = [];
let targetsPromise = null;
const loadTargets = () => targetsPromise || (targetsPromise = fetch('home/scene4/logos/targets.json').then((r) => r.json())
  .catch((e) => { console.warn('scene 4: targets.json failed to load, no targets to show', e && e.message); return []; }));
// Fired now, well before the reader could plausibly reach scene 4 (it is the
// fourth of five), so by the time startOrbit awaits it the promise is
// normally already settled — a small same-origin JSON file, not something
// worth gating behind the scene entry the way d3-force itself is.
loadTargets();

// Popping, colliding and huddling are all governed by a real d3-force
// simulation (forceRadial at radius 0 — a point attraction toward the
// control, not a ring to keep to — forceCollide against overlap, with the
// control itself in the node list as a fixed body per the brief, and a
// hand-rolled mutual pull between the targets themselves below; nothing here
// is a keyframed ring). The module is fetched lazily on the scene's first
// entry, so nothing pays for the physics engine before the reader has
// scrolled this far, and only d3-force and its own dependencies come down,
// never the rest of d3. ORBIT_D is a target's own width on the page;
// ORBIT_GAP_FIRST and ORBIT_GAP_LAST are the first and last gaps between
// releases, which quicken like popcorn so every target is out within a few
// seconds of the scene arriving, and a reader who moves on soon still takes
// all their colour into the close; ORBIT_POP_MS one pop's spring, and
// ORBIT_WOBBLE how far a new target rocks while it lands; ORBIT_ATTRACT how
// hard a target is drawn toward the control; ORBIT_HUDDLE a little of that
// same pull between the targets themselves, so a settled pack leans into
// itself rather than sitting in one even, lattice-like ring; ORBIT_ALPHA_DRAG
// is how much hotter the simulation runs while the reader holds one target;
// ORBIT_OUT_MS is the targets' own retreat into the control on exit;
// ORBIT_TANGENT is each new arrival's own clockwise
// velocity, ORBIT_SPEED_MAX bounds collision energy without friction below
// that ceiling, and ORBIT_RETURN_MS is the gentle path home after a drag.
// A pacing complaint here is a change to these numbers.
const ORBIT_D = mobileLayout() ? 60 : 44, ORBIT_GAP_FIRST = 190, ORBIT_GAP_LAST = 55, ORBIT_POP_MS = 560, ORBIT_WOBBLE = .2;
const ORBIT_ATTRACT = 0.1, ORBIT_HUDDLE = 0.35, ORBIT_ALPHA_DRAG = 0.4, ORBIT_OUT_MS = 380;
const ORBIT_TANGENT = 0.42, ORBIT_SPEED_MAX = 0.65, ORBIT_RETURN_MS = 1100, ORBIT_ALPHA_IDLE = 0.025;
document.documentElement.style.setProperty('--orbit-d', ORBIT_D + 'px');

const orbitCx = GEOM.cellW / 2, orbitCy = GEOM.cellH / 2;
const buttonR = () => pubR * PUB_SCALE;
// Where a target rests once it has packed against the control: touching its
// edge, not standing off at a fixed ring radius — the "bump directly" the
// brief asks for. Read fresh each time rather than cached, since buttonR()
// itself can change (a resize re-measures the control) and nothing here may
// repeat forceCollide's own known bug of pinning a radius at its first read.
const restR = () => buttonR() + ORBIT_D / 2;
// Target i's own even slice of the ring, starting at 12 o'clock — used only
// for reduced motion's static layout (startOrbit, at restR()). Full motion's
// targets land at a random arrival angle instead (popAll) and pack against
// the control and each other from there, so no fixed slice governs where
// they end up.
const ringAngle = (i, n) => (i / n) * Math.PI * 2 - Math.PI / 2;
// A pop is a damped spring: the target swells about 15% past its size, dips
// a hair under, and settles, rocking by ORBIT_WOBBLE either way as it lands.
// Position needs no such curve — it is the simulation's own attraction that
// carries a target out from the control.
const popT = (n, now) => clamp01((now - n.popAt) / ORBIT_POP_MS);
const popScale = (n, now) => { if (!n.popAt) return 0; const t = popT(n, now); return t >= 1 ? 1 : 1 - Math.exp(-6 * t) * Math.cos(3.2 * Math.PI * t); };
const popTurn = (n, now) => { if (!n.popAt || !n.spin) return 0; const t = popT(n, now); return t >= 1 ? 0 : n.spin * Math.exp(-5 * t) * Math.sin(4 * Math.PI * t); };
// A released drag returns without a snap or exaggerated overshoot.
const easeOutCubic = (t) => 1 - (1 - t) ** 3;

let d3fPromise = null, orbitStartPromise = null, orbitStartToken = 0, orbitExitFrame = 0;
function loadVendorScript(src) {
  return new Promise((resolve, reject) => {
    const script = document.createElement('script');
    script.src = src; script.async = false;
    script.onload = resolve;
    script.onerror = () => reject(new Error(`could not load ${src}`));
    document.head.appendChild(script);
  });
}
// Load the checked-in official UMD builds in dependency order. Keeping these
// local makes the interaction work offline and avoids CDN ESM rewrites whose
// bare dependency URLs resolve against this site in some browsers.
const loadD3Force = () => d3fPromise || (d3fPromise = (async () => {
  for (const file of ['d3-dispatch.min.js', 'd3-quadtree.min.js', 'd3-timer.min.js', 'd3-force.min.js']) {
    await loadVendorScript(`home/vendor/d3-force/${file}`);
  }
  return window.d3;
})());

// The targets' own mutual pull, separate from their shared attraction to the
// control: without it, attraction plus collide alone settle into one evenly
// spaced ring, which reads as a lattice rather than a huddle. A weak pairwise
// draw between neighbours — inverse-distance, and cut off past a few
// diameters so it is a local lean rather than the whole cluster bunching into
// one corner — lets targets lean on each other instead, so the pack jostles,
// settles and nudges. Collide still has the final word on actual
// overlap; this only decides who leans toward whom while it does.
function makeHuddle() {
  let nodes = [];
  function force(alpha) {
    for (let i = 0; i < nodes.length; i++) {
      const a = nodes[i];
      if (a.fx != null || !a.popAt || a.exiting) continue;
      for (let j = i + 1; j < nodes.length; j++) {
        const b = nodes[j];
        if (b.fx != null || !b.popAt || b.exiting) continue;
        const dx = b.x - a.x, dy = b.y - a.y, dist = Math.hypot(dx, dy) || 1;
        if (dist > ORBIT_D * 3) continue;
        const k = ORBIT_HUDDLE * alpha / dist;
        const fx = dx * k, fy = dy * k;
        a.vx += fx; a.vy += fy; b.vx -= fx; b.vy -= fy;
      }
    }
  }
  force.initialize = (ns) => { nodes = ns; };
  return force;
}
// Collision can concentrate several targets' momentum into one. Preserve
// frictionless motion below this ceiling while preventing a crowded contact
// from catapulting one target out of the composition.
function makeSpeedLimit(max) {
  let nodes = [];
  function force() {
    for (const n of nodes) {
      const speed = Math.hypot(n.vx, n.vy);
      if (speed > max) { n.vx *= max / speed; n.vy *= max / speed; }
    }
  }
  force.initialize = (ns) => { nodes = ns; };
  return force;
}

// pointer coordinates -> the cell's own 660×620 space, whatever --s has
// scaled the composition to on screen
function toCell(x, y) {
  const r = $('cell').getBoundingClientRect();
  return { x: (x - r.left) * (GEOM.cellW / r.width), y: (y - r.top) * (GEOM.cellH / r.height) };
}
let dragging = null;
// A released drag's own gentle path back into the pack. fx/fy stay pinned to
// the tween itself, exactly like a
// synthetic drag, so collide keeps pushing any target already sitting where
// this one is about to land — the same force that resolves two targets
// dropped on each other (the collision test) resolves a bounced-back one
// arriving into a crowded pack. Independent of the simulation's own tick
// cadence for the same reason stopOrbit's retreat is: a fixed, authored curve
// is what this one motion asks for, not more simulation.
function bounceBack(node) {
  const from = { x: node.fx, y: node.fy };
  const th = Math.atan2(from.y - orbitCy, from.x - orbitCx);
  const to = { x: orbitCx + restR() * Math.cos(th), y: orbitCy + restR() * Math.sin(th) };
  const t0 = performance.now(), g = gen;
  const step = () => {
    if (gen !== g || dragging === node || node.exiting) return;
    const t = clamp01((performance.now() - t0) / ORBIT_RETURN_MS), e = easeOutCubic(t);
    node.fx = from.x + (to.x - from.x) * e;
    node.fy = from.y + (to.y - from.y) * e;
    if (orbitNodes) render();
    if (t < 1) requestAnimationFrame(step);
    else {
      node.fx = null; node.fy = null;
      node.vx = -Math.sin(th) * ORBIT_TANGENT;
      node.vy = Math.cos(th) * ORBIT_TANGENT;
    }
  };
  requestAnimationFrame(step);
}
// The standard d3 drag pattern, by hand rather than by importing d3-drag: on
// down, fx/fy pin the target to the pointer and the simulation is asked to
// run hotter so its neighbours give way; on release the pin lifts and
// bounceBack returns the target over a readable interval — reduced motion
// skips that path and lands directly. Pointer capture
// keeps the events coming even once the pointer has left the target's own
// small circle, and touch-action:none on the element (styled above) is what
// stops a touch drag from also scrolling the page.
function bindDrag(el, node) {
  // render() is called directly too, not only left to the simulation's own
  // tick: a drag started before d3-force has finished loading would otherwise
  // move fx/fy with nothing to paint it, since nothing ticks yet.
  const move = (e) => { e.preventDefault(); const p = toCell(e.clientX, e.clientY); node.fx = p.x; node.fy = p.y; if (orbitNodes) render(); };
  const release = (e) => {
    el.removeEventListener('pointermove', move);
    try { el.releasePointerCapture(e.pointerId); } catch {}
    if (dragging === node) dragging = null;
    if (reduce) {
      const th = Math.atan2(node.fy - orbitCy, node.fx - orbitCx);
      node.x = orbitCx + restR() * Math.cos(th); node.y = orbitCy + restR() * Math.sin(th);
      node.fx = null; node.fy = null;
      if (orbitSim) { orbitSim.alphaTarget(0); render(); }
      return;
    }
    if (orbitSim) orbitSim.alpha(Math.max(orbitSim.alpha(), 0.2)).alphaTarget(ORBIT_ALPHA_IDLE).restart();
    bounceBack(node);
  };
  el.addEventListener('pointerdown', (e) => {
    if (node.exiting || e.button > 0) return;
    e.preventDefault();
    try { el.setPointerCapture(e.pointerId); } catch {}   // no capture, no fallout: the listeners below still track this pointer by its move/up
    dragging = node;
    const p = toCell(e.clientX, e.clientY);
    node.fx = p.x; node.fy = p.y;
    if (orbitNodes) render();
    if (orbitSim) orbitSim.alpha(Math.max(orbitSim.alpha(), ORBIT_ALPHA_DRAG)).alphaTarget(ORBIT_ALPHA_DRAG).restart();
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', release, { once: true });
    el.addEventListener('pointercancel', release, { once: true });
  });
}
// Shrinks a fallback label's own type until its wrap fits inside the circle,
// rather than truncating it: a name set in the page's own typeface reads as
// a name and is honest about not being the target's mark, where two letters
// ("CF") used to read as a bad fake logo. Measured against the element's own
// rendered layout — it must already be attached to the document for this to
// mean anything, which is why buildCircle only creates the element and
// ensureOrbitNodes calls this after appending it — since the page's type is
// proportional and no two labels cost the same width at the same size.
const FALLBACK_MAX_PX = 10, FALLBACK_MIN_PX = 7, FALLBACK_STEP_PX = 0.5;
function fitFallback(el) {
  let px = FALLBACK_MAX_PX;
  el.style.fontSize = px + 'px';
  // Two lines' worth at the current size (line-height is the 1.05 ratio set
  // in CSS), not a fraction of the circle — a fixed height budget would let
  // several short, dense lines slip through as "small enough" even though
  // that reads as three or four lines, not two. A name long enough to still
  // overflow this at FALLBACK_MIN_PX is left to wrap past two lines rather
  // than truncated or invented-abbreviated — there is no shorter form of it
  // on record to fall back to.
  while (px > FALLBACK_MIN_PX && el.scrollHeight > px * 1.05 * 2 + 0.5) {
    px -= FALLBACK_STEP_PX;
    el.style.fontSize = px + 'px';
  }
}
// `display_file` records an explicit product decision to show the official
// source asset. It stays separate from the provenance audit's
// `allowed_on_circle`: displaying a mark must not rewrite that evidence into
// a permission claim. The fallback remains in the DOM in case an image fails.
function buildCircle(t, node) {
  const el = document.createElement('div');
  el.className = 'orbit-circle'; el.dataset.id = t.id;
  const planned = t.availability === 'planned';
  const accessibleLabel = `${t.label}${planned ? (landingDE ? ' — geplant' : ' — planned') : ''}`;
  el.setAttribute('role', 'img'); el.setAttribute('aria-label', accessibleLabel);
  el.title = accessibleLabel;
  const fb = document.createElement('span'); fb.className = 'orbit-fallback'; fb.textContent = t.label.toLowerCase();
  const logoFile = t.display_file || (t.allowed_on_circle === true && t.file ? t.file : null);
  if (logoFile) {
    const img = document.createElement('img');
    img.alt = ''; img.draggable = false; img.decoding = 'async';
    img.addEventListener('load', () => el.classList.add('has-logo'));
    img.addEventListener('error', () => img.remove());
    img.src = `home/scene4/logos/${logoFile}`;
    el.append(img, fb);
  } else el.append(fb);
  bindDrag(el, node);
  return el;
}

// Every position a target's element shows on the page — orbiting, mid-pop, or
// tweening back into the control — reads off orbitNodes here and nowhere
// else, so there is exactly one place that turns "where is it" into pixels.
let orbitSim = null, orbitNodes = null, orbitEls = null, buttonNode = null, orbitCollide = null;
// The close holds the composition it took its print of: while it does, the
// targets neither move nor arrive, and no scene change starts or ends the
// orbit, so through scene 5 and back its print gathers into these same targets.
// popRun is the one release allowed to run. The release belongs to the orbit,
// not to the scene: stopOrbit() ends it and a newer release replaces it, but
// the scene change back from scene 5 (which resumes it) does not.
let orbitFrozen = false, popRun = 0;
function render(now = performance.now()) {
  for (let i = 0; i < orbitNodes.length; i++) {
    const n = orbitNodes[i], el = orbitEls[i];
    let x = n.x, y = n.y, s, op, turn = 0;
    if (n.exiting) {
      const t = clamp01((now - n.exitAt) / ORBIT_OUT_MS), e = smooth(0, 1, t);
      x = n.exitFrom.x + (orbitCx - n.exitFrom.x) * e;
      y = n.exitFrom.y + (orbitCy - n.exitFrom.y) * e;
      s = n.exitFrom.s * (1 - e); op = 1 - e;
    } else { s = popScale(n, now); turn = popTurn(n, now); op = n.popAt ? 1 : 0; }
    el.style.transform = `translate(${(x - ORBIT_D / 2).toFixed(1)}px, ${(y - ORBIT_D / 2).toFixed(1)}px) scale(${Math.max(0, s).toFixed(3)}) rotate(${turn.toFixed(3)}rad)`;
    el.style.opacity = op.toFixed(3);
  }
}
// Releases the targets in one quickening cascade, each a golden angle on
// round the control's edge from the one before, so they bloom evenly all
// round it instead of bunching — collide and attraction carry each the rest
// of the way into the pack, so the spread the reader sees is the
// simulation's, not a layout this function computed. Only the new target
// receives the clockwise tangent; an arrival never shakes the standing pack.
async function popAll(from = 0) {
  const run = ++popRun, last = orbitNodes.length - 1;
  for (let i = from; i <= last; i++) {
    if (run !== popRun || orbitFrozen) return;
    const n = orbitNodes[i], th = orbitSpiral + i * Math.PI * (3 - Math.sqrt(5));
    const r0 = Math.max(1, buttonR() - ORBIT_D * 0.6);
    n.spawnAngle = th; n.spawnR = r0;
    n.x = orbitCx + r0 * Math.cos(th); n.y = orbitCy + r0 * Math.sin(th);
    n.vx = -Math.sin(th) * ORBIT_TANGENT; n.vy = Math.cos(th) * ORBIT_TANGENT;
    n.spawnVx = n.vx; n.spawnVy = n.vy;
    n.fx = null; n.fy = null; n.popAt = performance.now(); n.spin = Math.random() < .5 ? -ORBIT_WOBBLE : ORBIT_WOBBLE;
    if (orbitCollide) orbitCollide.radius((d) => d === buttonNode ? buttonR() : d.popAt ? ORBIT_D / 2 : 0);
    if (i === last) break;
    // each gap a little uneven, so the cascade never ticks like a metronome
    const gap = ORBIT_GAP_FIRST + (ORBIT_GAP_LAST - ORBIT_GAP_FIRST) * Math.sqrt(i / Math.max(1, last - 1));
    await wait(gap * (.8 + .4 * Math.random()));
  }
}
// Where this visit's spiral starts: a cascade resumed after the close picks
// up the same spiral, so the rest still fall between the ones already out.
let orbitSpiral = 0;
function ensureOrbitNodes() {
  orbitSpiral = Math.random() * Math.PI * 2;
  if (orbitNodes) {
    for (const n of orbitNodes) { n.x = orbitCx; n.y = orbitCy; n.fx = orbitCx; n.fy = orbitCy; n.vx = 0; n.vy = 0; n.popAt = 0; n.exiting = false; }
    return;
  }
  orbitNodes = TARGETS.map(() => ({ x: orbitCx, y: orbitCy, vx: 0, vy: 0, fx: orbitCx, fy: orbitCy, popAt: 0, exiting: false }));
  orbitEls = orbitNodes.map((n, i) => {
    const el = buildCircle(TARGETS[i], n);
    fanEl.appendChild(el);
    const fb = el.querySelector('.orbit-fallback');
    if (fb) fitFallback(fb);   // needs a real layout box, hence after appendChild
    return el;
  });
}
async function startOrbit() {
  if (orbitSim) return;
  // a start begun under an earlier scene gives itself up once it resolves, so it is not this one
  if (orbitStartPromise?.gen === gen) return orbitStartPromise;
  cancelAnimationFrame(orbitExitFrame); orbitExitFrame = 0;
  const startToken = ++orbitStartToken;
  const run = (async () => {
  const g = gen;
  TARGETS = TARGETS.length ? TARGETS : await loadTargets();
  if (gen !== g || startToken !== orbitStartToken) return;   // the reader left before the target list resolved
  ensureOrbitNodes();
  if (reduce) {
    // The static pack an unwilling-to-move reader gets, standing the instant
    // the scene does rather than once a network fetch resolves: every target
    // already touching the control at its own even slice, nothing popped in
    // and nothing turning. d3-force is still loaded below (so a drag has a
    // simulation to collide and settle against), but nothing about the
    // reader's first look at the scene waits on it.
    let placed = 0, ring = 0;
    while (placed < orbitNodes.length) {
      const radius = restR() + ring * ORBIT_D;
      const capacity = Math.max(1, Math.floor(Math.PI * 2 * radius / (ORBIT_D * 1.05)));
      const count = Math.min(capacity, orbitNodes.length - placed);
      for (let j = 0; j < count; j++) {
        const n = orbitNodes[placed + j], th = ringAngle(j, count) + ring * 0.21;
        n.x = orbitCx + radius * Math.cos(th); n.y = orbitCy + radius * Math.sin(th);
        n.fx = null; n.fy = null; n.popAt = -Infinity;
      }
      placed += count; ring++;
    }
  }
  render();
  let mod;
  try { [mod] = await Promise.all([loadD3Force(), reduce ? null : wait(PUB_MS + PUB_BEAT)]); }
  catch (e) { console.warn('scene 4: d3-force failed to load, targets stay' + (reduce ? ' static' : ' unpopped'), e && e.message); return; }
  if (gen !== g || startToken !== orbitStartToken) return;   // the reader left before this resolved
  const { forceSimulation, forceCollide, forceRadial } = mod;
  buttonNode = buttonNode || { id: 'button', x: orbitCx, y: orbitCy, vx: 0, vy: 0, fx: orbitCx, fy: orbitCy };

  orbitCollide = forceCollide((n) => n === buttonNode ? buttonR() : n.popAt ? ORBIT_D / 2 : 0).iterations(4);
  orbitSim = forceSimulation([buttonNode, ...orbitNodes])
    .velocityDecay(0)
    // A point attraction, not a ring: radius 0 is the standard forceRadial
    // idiom for a plain pull toward (cx, cy), so every target is drawn
    // straight at the control rather than held off at a fixed distance from
    // it — what stops it there is forceCollide below, not this force easing
    // off.
    .force('attract', forceRadial(0, orbitCx, orbitCy).strength(ORBIT_ATTRACT))
    // A fixed radius per node, not one keyed on n.popAt: forceCollide reads
    // its radius accessor once, at initialize, and caches it — a target not
    // yet popped is still pinned exactly to the control's own centre either
    // way, so collide never has reason to move it, and every already-packed
    // target still collides against where an unpopped one is standing. The
    // radius itself is each circle's own, with no added gap, so a settled
    // pack touches rather than keeps a courteous distance.
    // Default collide only relaxes overlap by one pass a tick, which a hub
    // this small and a dozen-plus targets converging on it can outrun,
    // leaving a soft overlap standing rather than a second shell forming
    // cleanly outside the first; a few more iterations a tick is what a
    // crowded packing needs to actually resolve (d3-force's own remedy for
    // this, not a workaround).
    .force('huddle', makeHuddle())
    // Resolve contact after attraction and huddling have applied their
    // velocities, so neither pull can re-introduce overlap in the same tick.
    .force('collide', orbitCollide)
    .force('speed-limit', makeSpeedLimit(ORBIT_SPEED_MAX))
    .alphaTarget(ORBIT_ALPHA_IDLE)
    .on('tick', render);
  if (reduce) orbitSim.alpha(0);
  else await popAll();
  })();
  orbitStartPromise = run; run.gen = gen;
  try { await run; } finally { if (orbitStartPromise === run) orbitStartPromise = null; }
}
// The reverse of a pop: each target tweens, by its own current position and
// pop-scale, straight back to the control over ORBIT_OUT_MS — a plain
// interpolation rather than more simulation, since this is the one part of
// the scene a fixed duration is asked of. The simulation itself is stopped first, which also cancels
// whatever the cluster's alpha was still cooling down from — leaving the
// scene ends the physics outright rather than waiting for it to settle.
function stopOrbit() {
  orbitStartToken++; popRun++;
  orbitStartPromise = null;
  if (!orbitNodes) return;
  if (dragging) { dragging.fx = null; dragging.fy = null; dragging = null; }
  if (orbitSim) { orbitSim.stop(); orbitSim = null; }
  const g = gen, now0 = performance.now();
  for (const n of orbitNodes) { n.exiting = true; n.exitAt = now0; n.exitFrom = { x: n.x, y: n.y, s: popScale(n, now0) }; }
  const step = () => {
    const now = performance.now();
    render(now);
    const active = orbitNodes.some((n) => now - n.exitAt < ORBIT_OUT_MS);
    if (active && gen === g) { orbitExitFrame = requestAnimationFrame(step); return; }
    for (const n of orbitNodes) n.exiting = false;
  };
  orbitExitFrame = requestAnimationFrame(step);
}
// The targets are scene 4's and no other scene's; leaving either way sends
// them back into the control, and the simulation stops with them.
const setFan = (on) => { stage.classList.toggle('fanned', on); if (orbitFrozen) return; if (on) startOrbit(); else stopOrbit(); };
// For the harness, and for nothing the page itself reads: raw node state
// rather than anything computed from the DOM, so a check can tell a target
// apart from its own rendering.
window.__orbit = () => ({ running: !!orbitSim, r: restR(), d: ORBIT_D, cx: orbitCx, cy: orbitCy,
  buttonR: buttonR(), nodes: orbitNodes ? orbitNodes.map((n, i) => ({ id: TARGETS[i].id, x: n.x, y: n.y, vx: n.vx, vy: n.vy,
    popAt: n.popAt, spawnAngle: n.spawnAngle, spawnR: n.spawnR, spawnVx: n.spawnVx, spawnVy: n.spawnVy,
    exiting: n.exiting, held: dragging === n, returning: n.fx != null && dragging !== n && !n.exiting })) : null });
// ── Scene 5: the loop, and whether it is running ──────────────────────────
// The footage is asked for once, at the first crossing toward it, and never
// under reduced motion — a <video> with no source fetches nothing, so the
// poster is the whole scene there and no request for the loop is made. Whether
// the loop runs is then the reader's: the control below is a real button, and a
// hand that stops it keeps it stopped through every crossing after.
loopVid.poster = LOOP_POSTER;
const closingPoster = new Image(); closingPoster.src = LOOP_POSTER;
closingPoster.addEventListener('load', () => { filmPrint = null; });   // the close's print is drawn from it
// loopOn starts unknown rather than false, so the first call after the source
// is mounted always says something to the element. It has to: the tag carries
// `autoplay`, and left alone the browser would start decoding the moment the
// source arrives — at the first crossing toward the scene, while the scrub has
// not begun and nothing has asked for it. An explicit pause there is what
// clears the autoplay flag and leaves the running state the script's to decide.
let xf = 0, loopMounted = false, loopWanted = true, loopOn = null;
function mountLoop() {
  if (loopMounted || reduce) return;
  loopMounted = true;
  loopVid.src = LOOP_SRC;
  syncLoop();
}
// One place decides: the loop runs when it is on the page and the reader has
// not stopped it. Called every frame of the scrub, so it acts only on a change.
function syncLoop() {
  const want = !document.hidden && !reduce && loopMounted && loopWanted && xf > 0;
  if (want === loopOn) return;
  loopOn = want;
  if (want) loopVid.play().catch(() => {}); else loopVid.pause();
}
// How far the film has come up over the page, and the only thing that moves it.
// Once the close is more than half there it takes the pointer, and gives it back below that on the
// way out: a button the reader can see must answer a click, and the page behind it is by then faded.
const TAKES_POINTER = .5;
const setCross = (q) => { if (q === xf) return; xf = q; document.documentElement.style.setProperty('--xf', q.toFixed(3));
  // the header turns once, a little either side of the middle, so a page resting there does not flicker
  if (q > .55 || q < .45) document.documentElement.classList.toggle('nav-dark', q > .55); syncLoop(); fiveOn(q >= TAKES_POINTER); };
// The close takes the pointer and the tab order only where it is mostly there: while it is
// still faint it is paint, and behind the page it is not there at all. The page
// is the other side: where the close is settled the
// page is faded to nothing, and a control faded to nothing is still a tab stop
// until the element it sits in is inert.
const fiveOn = (on) => {
  const entering = on && !five.classList.contains('on');
  five.classList.toggle('on', on); five.inert = !on; page.inert = on;
  if (entering) requestAnimationFrame(() => { restSince = performance.now(); });
};
// The canvas shows the scene's print, the pixels on screen, so the DOM under it can change without a
// visible frame.
function holdCanvas(print, scene) {
  groundAt(scene); sim.setPrints(print, print); sim.reset(); sim.draw(true, 0, -.2, 0);
  stage.classList.add('morphing');
}
function releasePigmentCover() {
  // The print the wash lands on already shows the scene whole, so the live
  // scene must stand finished the frame the print goes: without this, dropping
  // `morphing` starts the siblings' staggered entrance fade from 0 (scene 3's
  // sketch and notebook), and the art blinks out for about a third of a second
  // just after it consolidated. A scene reached with no wash never had
  // `morphing`, so its entrance still plays.
  if (stage.classList.contains('morphing')) snapStage();
  stage.classList.remove('morphing', 'mobile-handoff');
  stage.style.removeProperty('--wash-cover');
  cell.style.transform = '';
}
function still(scene) {
  // Install the no-transition guard before changing data-scene. Otherwise a
  // publish frame can paint once with the shell's lower-right source pose
  // before the centred end-state transform is applied.
  if (scene === DEPLOY) stage.classList.add('snap');
  sceneClasses(scene);
  groundAt(scene);
  fiveOn(scene === SHARE);
  if (scene < DEPLOY) releaseClose(false);   // before scenes(), which then retires the targets
  scenes(PHASE[scene]);
  // Place scene furniture while the wash still covers the live DOM. This
  // keeps the clipped Publish control from flashing once in its source
  // position at the shell's lower-right before its centred transform lands.
  if (scene === DEPLOY) snapStage();
  // A final wash owns the pixels while the reader turns around. Keep its
  // cached source covered until the next frame can set the reverse direction;
  // otherwise the live Publish control flashes in its shell corner.
  releasePigmentCover();
  if (mobileLayout() && scene === SHIPS) { sketchVisible(true); videoActive(true); }
}

// The signup link is navigation: it skips the scene performance.
window.mossLanding = { openSignup() {
  dropLeg(); standAtTerminalClose();
} };

// ── The close: the page gives way to the full-bleed film ──────────────────
// On a phone, how far a scene's copy has crossed the pinned visual: 0 when its top touches the
// visual's bottom, 1 when its bottom clears the visual's top.
function mobileInkProgress(text) {
  const band = mobileVisualBand();
  const rect = text.getBoundingClientRect();
  return clamp01((band.bottom - rect.top) / (band.height + rect.height));
}
const copyEls = scenesEl.map((sec) => sec.querySelector('.scene-text')).filter(Boolean);
// Whether any line or button of a copy lies over the picture as `scene` draws it: scene 1's scattered
// plates reach the top of the pinned box, the later scenes start at the stage.
function copyOverPicture(scene) {
  const band = mobileVisualBand(), top = scene === 0 ? band.top : stage.getBoundingClientRect().top;
  return copyEls.some((text) => text.getBoundingClientRect().top < band.bottom && text.lastElementChild.getBoundingClientRect().bottom > top);
}
function mobileVisualBand() {
  const visual = document.getElementById('vis');
  const top = parseFloat(getComputedStyle(visual).top);
  const height = visual.offsetHeight;
  return { top, bottom: top + height, height };
}
// The crossfade that whitens the copy and brings in the film runs over the
// last part of the close, after the logos have gone to pigment.
const crossAt = (q) => smooth(.45, 1, q);
// Scene 5's own scrolling: from the close's rest down to the footer, the page is the browser's.
const inClose = () => scrollY >= restY(SHARE) - 2;
// A scene put in place under the canvas arrives already standing: the fan is scene 4's end state,
// not a performance to replay each time the reader crosses back.
let snapToken = 0;
function snapStage() {
  const token = ++snapToken;
  stage.classList.add('snap');
  requestAnimationFrame(() => requestAnimationFrame(() => { if (token === snapToken) stage.classList.remove('snap'); }));
}

// A change the wash cannot make (no GPU, or no print) lays the print of the scene being left over
// the canvas's place and thins it away while the live scene stands beneath, which needs no GPU.
let dissolvesRun = 0;
const DISSOLVE = { duration: 360, easing: 'ease-out' };
function dissolveFrom(print) {
  if (!print || reduce) return;
  const veil = document.createElement('canvas');
  veil.width = print.width; veil.height = print.height;
  veil.getContext('2d').drawImage(print, 0, 0);
  veil.setAttribute('aria-hidden', 'true');
  veil.style.cssText = `position:absolute;left:${printRect.x}px;top:${printRect.y}px;width:${printRect.w}px;height:${printRect.h}px;z-index:6;pointer-events:none;`;
  cell.append(veil); dissolvesRun++;
  const gone = () => veil.remove();
  veil.animate([{ opacity: 1 }, { opacity: 0 }], DISSOLVE).finished.then(gone, gone);
}
const toward = (x, goal, step) => goal > x ? Math.min(goal, x + step) : Math.max(goal, x - step);
function publishBridge(from, to, prints) {
  if (Math.min(from, to) !== SHIPS || Math.max(from, to) !== DEPLOY) return null;
  const button = publishButton();
  if (!button) return null;
  const r = button.getBoundingClientRect(), size = r.width;
  const clone = button.cloneNode(true);
  const originals = [button, ...button.querySelectorAll('*')], copies = [clone, ...clone.querySelectorAll('*')];
  originals.forEach((el, i) => {
    const style = el.ownerDocument.defaultView.getComputedStyle(el);
    for (const property of style) copies[i].style.setProperty(property, style.getPropertyValue(property));
  });
  clone.id = 'publish-bridge'; clone.setAttribute('aria-hidden', 'true'); clone.tabIndex = -1;
  Object.assign(clone.style, { position: 'absolute', right: 'auto', bottom: 'auto', margin: '0', zIndex: '110', pointerEvents: 'none', visibility: 'visible', transformOrigin: 'center' });
  stage.appendChild(clone);
  const priorVisibility = button.style.visibility;
  button.style.visibility = 'hidden';
  const cs = button.ownerDocument.defaultView.getComputedStyle(button);
  const x = 120 + 540 - (parseFloat(cs.right) || 6) - size / 2;
  const y = 30 + 560 - (parseFloat(cs.bottom) || 6) - size / 2;
  // The live control survives independently; remove its ink from both sheets.
  for (const scene of [SHIPS, DEPLOY]) {
    const source = prints[scene], copy = document.createElement('canvas');
    copy.width = source.width; copy.height = source.height;
    const context = copy.getContext('2d');
    if (scene === SHIPS) {
      context.drawImage(source, 0, 0);
      const k = copy.width / printW();
      context.clearRect((x - size / 2 - 2 - printRect.x) * k, (y - size / 2 - 2 - printRect.y) * k, (size + 4) * k, (size + 4) * k);
    }
    prints[scene] = copy;
  }
  return {
    draw(t) {
      const q = smooth(0, T_TOTAL, t), p = from === SHIPS ? q : 1 - q;
      const cx = (x + (GEOM.cellW / 2 - x) * p) * SCALE;
      const cy = (y + (GEOM.cellH / 2 - y) * p) * SCALE + (mobileLayout() ? 0 : (1 - SCALE) * GEOM.cellH / 2);
      const scale = SCALE * (1 + (PUB_SCALE * (mobileLayout() ? 1.4 : 1) - 1) * p);
      clone.style.left = (cx - size / 2) + 'px'; clone.style.top = (cy - size / 2) + 'px';
      clone.style.transform = `scale(${scale})`;
      if (mobileLayout()) {
        const expansion = (from === DEPLOY ? 1.4 : 1) + (to === DEPLOY ? .4 : -.4) * smooth(.35, T_TOTAL, t);
        fanEl.style.transformOrigin = `${orbitCx}px ${orbitCy}px`;
        fanEl.style.transform = `translate(${(x - orbitCx) * (1 - p) / expansion}px, ${(y - orbitCy) * (1 - p) / expansion}px) scale(${scale / (SCALE * expansion * PUB_SCALE)})`;
      }
    },
    remove() { button.style.visibility = priorVisibility; clone.remove(); fanEl.style.transform = ''; fanEl.style.transformOrigin = ''; }
  };
}
// ?washdbg: on a phone, a readout of where the picture stands and what it waits on (a leg waits for
// the incoming scene's recording, and for a print nobody has taken).
if (new URLSearchParams(location.search).has('washdbg')) {
  const hud = document.createElement('pre');
  hud.setAttribute('style', 'position:fixed;left:6px;bottom:6px;z-index:9999;margin:0;padding:6px 8px;font:11px/1.35 ui-monospace,monospace;background:rgba(0,0,0,.72);color:#fff;border-radius:6px;pointer-events:none;white-space:pre');
  let frames = 0, fps = 0, last = performance.now();
  const count = (now) => { frames++; if (now - last >= 1000) { fps = frames; frames = 0; last = now; } requestAnimationFrame(count); };
  requestAnimationFrame(count);
  (document.body || document.documentElement).appendChild(hud);
  setInterval(() => {
    const p = mobileLayout() ? progressAt() : restProgress();
    hud.textContent = `shown ${shown} → ${target}  at ${p.toFixed(2)}\nleg ${leg ? `${leg.x.scene ?? 'mix'}→${leg.y.scene} ${leg.p.toFixed(2)}${leg.y.side && sim.sideRecorded(leg.y.side) ? '' : ' recording'}` : '-'}  capturing ${retaking}\ncapture ${captureMs}ms  fps ${fps}` +
      (simLost ? '\nGPU context LOST' : '') + (washError ? `\nerror: ${washError}` : '');
  }, 250);
}
// The wash needs the scene as pixels, and a browser will not hand over its own
// rendering, so the scene is re-rendered by the same engine: each document
// (the stage, the editor, the preview's chrome, the page inside it) is cloned,
// its images and stylesheets inlined, drawn as an SVG foreignObject image, and
// the images are composited at the rects the live frames occupy. One document
// per image, because a single SVG has one stylesheet namespace and three
// documents' `body`, `h1` and `:root` rules would fight in it. Same engine,
// same fonts, same pixels as the live scene, on whatever machine is looking.
// (A blob: URL taints the canvas in Chromium; a data: URL does not.)
// A print must never wait on the network. Its resources are already on the
// page, so a fetch here is a re-read, and a re-read that hangs (a pooled
// socket gone stale behind an ssh forward, seen on the Mac: the first print
// never finished, so the poem never typed and no wash could arm) must give up
// and print without. Successes are cached for good; a failure is remembered
// for a while so the prints that follow do not each pay the wait, then tried again.
const FETCH_MS = 2500, RETRY_MS = 20000;
const fetchT = (url) => fetch(url, { signal: AbortSignal.timeout(FETCH_MS) });
// Nothing a print waits for may wait forever. Everything that can hang gets the
// same budget as a re-read: the browser's own font loading, and its decode of
// the finished SVG.
const capped = (p, ms, msg) => { let t; return Promise.race([p, new Promise((_, no) => { t = setTimeout(() => no(new Error(msg)), ms); })]).finally(() => clearTimeout(t)); };
// A print must not be taken while the document is still loading a face, or it
// is folded and laid out on fallback metrics. `fonts.ready` settles when the
// faces are loaded and the last layout that wanted them is done; nothing here
// waited for it. It buys less than it looks: the glyphs themselves already
// travel, because `inlineCss` embeds a src `url()` as a data url like any other
// (and the moss faces are all `local()`), so a Chromium print carries the face
// with or without this wait — and a WebKit print does not carry it either way,
// because a WebKit SVG image will not load a data-url @font-face at all
// (measured 2026-09-13: the WebKit fallback-font gap is still open). A face that never arrives is not worth a hung capture: it
// gets a re-read's budget and the print goes out on the fallback, which is
// off-brand, not broken.
const fontsReady = (doc) => capped(doc.fonts ? doc.fonts.ready : Promise.resolve(), FETCH_MS, 'fonts timed out').catch(() => {});
const cached = (cache, key, get) => {
  const c = cache.get(key);
  if (c && (!c.failedAt || performance.now() - c.failedAt < RETRY_MS)) return c.p;
  const p = get().catch((e) => { cache.set(key, { p, failedAt: performance.now() }); throw e; });
  cache.set(key, { p });
  return p;
};
const dataCache = new Map(), cssCache = new Map();
function toData(url) {
  if (url.startsWith('data:')) return Promise.resolve(url);
  return cached(dataCache, url, () => fetchT(url).then((r) => r.blob()).then((bl) => new Promise((ok) => { const fr = new FileReader(); fr.onload = () => ok(fr.result); fr.readAsDataURL(bl); }))).catch(() => url);
}
const cssText = (href) => cached(cssCache, href, () => fetchT(href).then((r) => r.text())).catch(() => '');
async function inlineCss(css, base) {
  const urls = [...new Set([...css.matchAll(/url\((['"]?)([^'")]+)\1\)/g)].map((m) => m[2]).filter((u) => !u.startsWith('data:') && !u.startsWith('#')))];
  const got = await Promise.all(urls.map((u) => { let abs; try { abs = new URL(u, base).href; } catch { return null; } return toData(abs).then((d) => [u, d]); }));
  for (const g of got) if (g) css = css.split(g[0]).join(g[1]);
  return css;
}
const svgDoc = new DOMParser().parseFromString('<svg xmlns="http://www.w3.org/2000/svg"/>', 'image/svg+xml');
// A print is flat paint: no shadows, no filters. Safari draws a box-shadow or a
// backdrop-filter inside a foreignObject image as a hard offset block (the pill
// buttons of the shell grew shadow-shaped slabs beside them as the sheet cured),
// and the live page paints them again the moment it returns.
const FLAT = '*, *::before, *::after { box-shadow: none !important; text-shadow: none !important; filter: none !important; backdrop-filter: none !important; -webkit-backdrop-filter: none !important; }';
const flatStyle = (doc) => { const st = doc.createElement('style'); st.textContent = FLAT; return st; };
// One document's element tree, cloned to render standalone: scripts out,
// frames and canvases become empty blocks of their size, images and
// stylesheet urls inlined, comments out (a `--` inside one breaks XML).
// Whether a live element's own box, in its own document's current viewport
// (already what getBoundingClientRect() reads against — no scroll-offset
// math of its own needed, whatever document this is), falls inside the
// frame a print actually shows. Shared by `fold` (which reads it to decide
// what to inline) and `withholdOffscreen` (which reads it to decide what the
// live DOM should be allowed to fetch at all) so the two can never disagree
// about where "on screen" ends.
const rectInFrame = (vw, vh, r) => r.bottom > 0 && r.top < vh && r.right > 0 && r.left < vw;
// A document's own current viewport box — `fold` and `offscreenImgs` both
// need just the size (not `rasterDoc`'s scroll offsets too), so this is the
// one place either reads `scrollingElement` for it.
const docViewport = (doc) => { const vp = doc.scrollingElement || doc.documentElement; return [vp.clientWidth, vp.clientHeight]; };
async function fold(doc, liveRoot, options = {}) {
  const root = liveRoot.cloneNode(true);
  const live = [liveRoot, ...liveRoot.querySelectorAll('*')], copy = [root, ...root.querySelectorAll('*')];
  const drop = [], work = [];   // the inlining runs in parallel: one slow resource must not hold the rest
  // A print only ever shows the frame the reader is looking at — this doc's
  // own current viewport, the same box `rasterDoc` rasters into. An article
  // can carry many images below that (27 plates behind scene 1); DOM
  // `loading=lazy` already keeps the live page from fetching them until
  // scrolled to, and the fold must not undo that by reading every one of
  // them into a data url just to build a print of the first screen. Measured
  // 2026-09-17: fetching all of them at boot cost
  // Chromium +2.21MB/+170ms and WebKit +6MB/+287ms over the pre-article baseline.
  const [vw, vh] = docViewport(doc);
  for (let i = 0; i < live.length; i++) {
    const L = live[i], C = copy[i]; if (!C) break;
    const tag = L.tagName;
    if (tag === 'SCRIPT' || tag === 'NOSCRIPT' || tag === 'META' || tag === 'TITLE' || (tag === 'LINK' && L.rel !== 'stylesheet')) { drop.push(C); continue; }
    if (L.classList && L.classList.contains('cm-cursorLayer')) { drop.push(C); continue; }
    // A <picture>'s <source srcset> is never rewritten to an absolute or
    // inlined URL (only its sibling <img> is, below) — serialized as-is into
    // the print's foreignObject, its relative path resolves against the TOP
    // page's URL instead of the source document's, 404ing. The <img> already
    // carries the browser's own picked resource via currentSrc, srcset and
    // all, so the source is redundant for a print and safe to drop.
    if (tag === 'SOURCE') { drop.push(C); continue; }
    if (tag === 'IFRAME' || tag === 'CANVAS') {
      if (tag === 'CANVAS' && options.snapshotCanvases && L.width && L.height) {
        try {
          const im = doc.createElement('img');
          im.setAttribute('style', `display:block;width:${L.clientWidth || L.width}px;height:${L.clientHeight || L.height}px;`);
          im.id = L.id; im.className = L.className;
          im.src = L.mossCaptureFrame ? L.mossCaptureFrame() : L.toDataURL('image/png'); C.replaceWith(im); continue;
        } catch (e) { /* a tainted sketch canvas falls back to its sized hole */ }
      }
      const hole = doc.createElement('div'); hole.setAttribute('style', `display:block;width:${L.clientWidth}px;height:${L.clientHeight}px;` + (L.getAttribute('style') || '')); if (L.id) hole.id = L.id; hole.className = L.className; C.replaceWith(hole); continue;
    }
    // A video draws nothing inside a foreignObject image, so the print takes the
    // frame that is on screen: the element the sheet actually shows, frozen, the
    // same as every other pixel of a print. Its poster if no frame has decoded
    // yet, and a plain box if there is not even that.
    if (tag === 'VIDEO') {
      const cs = getComputedStyle(L);
      const im = doc.createElement('img');
      im.setAttribute('style', `display:block;width:${L.clientWidth}px;height:${L.clientHeight}px;object-fit:${cs.objectFit};border-radius:${cs.borderRadius};`);
      let frame = null;
      if (L.readyState >= 2 && L.videoWidth) {
        try { const cv = document.createElement('canvas'); cv.width = L.videoWidth; cv.height = L.videoHeight; cv.getContext('2d').drawImage(L, 0, 0); frame = cv.toDataURL('image/jpeg', 0.9); } catch (e) { frame = null; }
      }
      if (frame) im.setAttribute('src', frame);
      else if (L.poster) work.push(toData(L.poster).then((d) => im.setAttribute('src', d)));
      C.replaceWith(im); continue;
    }
    if (tag === 'IMG') { C.removeAttribute('srcset'); C.removeAttribute('loading'); const src = L.currentSrc || L.src;
      if (doc !== document && L.complete && L.naturalWidth) C.style.opacity = '1';
      // the plates are drawn onto the print from their loaded images, not through the raster (capture): no need to read them again.
      // `[data-lqip]` (not bare .plate): moss's own site CSS gives a hero image the
      // class "plate" too (its fit-mode, unrelated to this page's decorative sheets),
      // and without the attribute check a nested preview's own hero silently kept its
      // un-inlined, page-relative src — fine on its own document, a 404 once serialized
      // into this document's print.
      // A .sib card (scene 3's own background/chrome layers) is the same story
      // one level further: takePrint hides `.sib` outright (`.plate, .sib {
      // display: none }`, near takePrint below) because the wash never touches
      // them — they sit on top of the print as ordinary live DOM, page
      // furniture the same as the centre sheet's shadow. So nothing under
      // one is worth reading into a print, at any weight: this is what lets the
      // notebook window hold its real, heavy baked animation
      // (home/scene3/notebook/breed/mandelbrot-smooth-zoom.webp) instead of a shrunk
      // stand-in — a print never asks for its bytes, heavy or not, in the first
      // place. Before this exclusion, that read scaled with the source file's
      // own bytes and reliably stalled a capture long enough for a drag's
      // pointerdown to land on the wrong element underneath.
      if (L.closest('.sib')) { C.removeAttribute('src'); continue; }
      // getBoundingClientRect() is already relative to this element's own
      // scrolling viewport (the doc's, whatever doc that is), so it needs no
      // scroll-offset math of its own to say whether the print's frame shows it.
      const onScreen = rectInFrame(vw, vh, L.getBoundingClientRect());
      // An offscreen clone keeps no src at all, inlined or not: a bare src
      // left on it is not inert (the comment above already found the
      // relative-path half of this — a page-relative one 404s once
      // serialized), an absolute one resolves fine and the foreignObject
      // fetches it for real, which is the same network cost `toData` would
      // have paid. Only an on-screen image is worth reading at all.
      if (!onScreen) { C.removeAttribute('src'); continue; }
      // A LQIP plate is drawn manually for the landing editor, but the same
      // class is used by the harvested preview article. Its visible image is
      // part of that document's print and must be inlined there; otherwise the
      // wash captures only the placeholder and the article image pops in live.
      if (src) work.push(toData(src).then((d) => {
        if (typeof d === 'string' && d.startsWith('data:')) maxPrintImgBytes = Math.max(maxPrintImgBytes, d.length);
        C.setAttribute('src', d);
      })); continue; }
    if (tag === 'STYLE') { work.push(inlineCss(L.textContent, doc.baseURI).then((css) => { C.textContent = css; })); continue; }
    if (tag === 'LINK') { const st = doc.createElement('style'); C.replaceWith(st); work.push(cssText(L.href).then((css) => inlineCss(css, L.href)).then((css) => { st.textContent = css; })); continue; }
    if (L.style && L.style.backgroundImage && L.style.backgroundImage.includes('url(')) work.push(inlineCss(L.style.backgroundImage, doc.baseURI).then((v) => { C.style.backgroundImage = v; }));
  }
  await Promise.all(work);
  drop.forEach((n) => n.remove());
  { const tw = doc.createTreeWalker(root, NodeFilter.SHOW_COMMENT); const cs = []; while (tw.nextNode()) cs.push(tw.currentNode); cs.forEach((c) => c.remove()); }
  return root;
}
// Render an element tree (plus the stylesheets it needs) at w x h into an Image.
async function raster(nodes, w, h, srcDoc = document) {
  await fontsReady(srcDoc);   // the engine must have the faces before it draws the image
  const host = document.createElement('div'); host.setAttribute('xmlns', 'http://www.w3.org/1999/xhtml');
  host.setAttribute('style', `position:relative;width:${w}px;height:${h}px;overflow:hidden;`);
  nodes.forEach((n) => host.appendChild(n));
  host.querySelectorAll('style').forEach((st) => { const css = st.textContent; st.textContent = ''; st.appendChild(svgDoc.createCDATASection(css.replace(/]]>/g, ']]]]><![CDATA[>'))); });
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><foreignObject width="100%" height="100%">${new XMLSerializer().serializeToString(host)}</foreignObject></svg>`;
  const img = new Image();
  // a decode that never finishes (a malformed serialization, an engine stall)
  // would hold the retake loop or a pour open for good; a distinct message so
  // the caller can tell a slow print from an impossible one
  await capped(new Promise((ok, no) => { img.onload = ok; img.onerror = () => no(new Error('scene raster failed')); img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg); }), FETCH_MS, 'scene raster timed out');
  return img;
}
// A whole document, laid out at w x h, scrolled as it is on screen.
async function rasterDoc(doc, w, h, options = {}) {
  const se = doc.scrollingElement || doc.documentElement;
  const html = await fold(doc, doc.documentElement, options);
  // inside the SVG image `:root` is the <svg>, so a document's `:root` rules
  // (and its `prefers-color-scheme: dark` guard on `:root:not([data-theme=light])`)
  // would land on the wrong element and inherit down as the OS theme
  html.querySelectorAll('style').forEach((st) => { st.textContent = st.textContent.replace(/:root\b/g, 'html'); });
  // percentage heights in the document resolve against these, as they did against the frame
  // at the width the live document lays out in (a scrollbar, if it has one, takes the rest)
  html.style.width = (se.clientWidth || w) + 'px'; html.style.height = h + 'px'; html.style.overflow = 'visible';
  // in a real document body's overflow propagates to the viewport; inside the
  // foreignObject there is none, so body would become a scroll container and
  // grow a scrollbar that steals width from everything it centres
  const body = html.querySelector('body'); if (body) { body.style.height = h + 'px'; body.style.overflow = 'visible'; }
  html.appendChild(flatStyle(doc));
  // `imagesUnder`: the document's images are its backdrop (the notebook's
  // window chrome), so the raster leaves them out and they are composited
  // beneath it instead of over it. `canvasesOver`: its live canvases are
  // composited on top from a fresh frame — WebKit can drop the snapshot <img>
  // a foreignObject is given, and the notebook's output is its whole point.
  // The page's own background then goes first, beneath the images, as it paints live.
  const ground = options.imagesUnder ? doc.defaultView.getComputedStyle(doc.body).backgroundColor : null;
  if (options.imagesUnder) {
    html.querySelectorAll('img').forEach((im) => { im.style.visibility = 'hidden'; });
    html.style.background = 'transparent'; if (html.querySelector('body')) html.querySelector('body').style.background = 'transparent';
  }
  const shift = document.createElement('div'); shift.setAttribute('style', `position:absolute;left:${-se.scrollLeft}px;top:${-se.scrollTop}px;width:${w}px;height:${h}px;`);
  shift.appendChild(html);
  const base = await raster([shift], w, h + se.scrollTop, doc);
  // WebKit can paint an image's LQIP background but omit its decoded <img>
  // inside SVG foreignObject. Composite those same live pixels directly,
  // with their real fit and clipping, so photos share the pigment surface.
  const images = [...doc.images].filter(im => im.complete && im.naturalWidth && rectInFrame(w, h, im.getBoundingClientRect()));
  const canvases = options.canvasesOver ? [...doc.querySelectorAll('canvas')].filter(cv => cv.width && cv.height && rectInFrame(w, h, cv.getBoundingClientRect())) : [];
  if (!images.length && !canvases.length) return base;
  const result = document.createElement('canvas'); result.width = base.width; result.height = base.height;
  const g = result.getContext('2d');
  // clip to the element's own box and every ancestor that clips it, as the live page does
  const clipTo = (node) => {
    g.beginPath(); g.rect(0, 0, w, h); g.clip();
    for (let el = node; el && el !== doc.body; el = el.parentElement) {
      const style = doc.defaultView.getComputedStyle(el);
      if (el === node || /hidden|clip|auto|scroll/.test(style.overflow)) {
        const rect = el.getBoundingClientRect();
        g.beginPath(); g.roundRect(rect.x, rect.y, rect.width, rect.height, parseFloat(style.borderRadius) || 0); g.clip();
      }
    }
  };
  if (!options.imagesUnder) g.drawImage(base, 0, 0);
  else if (ground) { g.fillStyle = ground; g.fillRect(0, 0, result.width, result.height); }
  for (const im of images) {
    const r = im.getBoundingClientRect(), css = doc.defaultView.getComputedStyle(im);
    if (css.visibility === 'hidden' || css.display === 'none' || !r.width || !r.height) continue;
    g.save(); clipTo(im);
    const fit = css.objectFit, scale = fit === 'contain' ? Math.min(r.width / im.naturalWidth, r.height / im.naturalHeight) : Math.max(r.width / im.naturalWidth, r.height / im.naturalHeight);
    const dw = fit === 'fill' ? r.width : im.naturalWidth * scale, dh = fit === 'fill' ? r.height : im.naturalHeight * scale;
    const pos = css.objectPosition.split(/\s+/).map(v => v.endsWith('%') ? parseFloat(v) / 100 : .5);
    g.drawImage(im, r.x + (r.width - dw) * (pos[0] ?? .5), r.y + (r.height - dh) * (pos[1] ?? .5), dw, dh);
    g.restore();
  }
  if (options.imagesUnder) g.drawImage(base, 0, 0);
  for (const cv of canvases) {
    const frame = new Image(); frame.src = cv.mossCaptureFrame ? cv.mossCaptureFrame() : cv.toDataURL('image/png');
    await capped(frame.decode(), FETCH_MS, 'canvas frame timed out');
    const r = cv.getBoundingClientRect();
    g.save(); clipTo(cv); g.drawImage(frame, r.x, r.y, r.width, r.height); g.restore();
  }
  return result;
}
// A shell frame's own chrome and, when it wraps a moss preview page, that
// page too — the two-layer print every scene from 'live' on needs for its
// own capture (takePrint). Coordinates are local to the frame's own w x h; a
// caller compositing at an offset onto a larger canvas adds it.
async function rasterFrame(frame, w, h, withInner) {
  const jobs = [rasterDoc(frame.contentDocument, w, h)];
  let innerR = null, innerRadius = 0;
  if (withInner) {
    const f = frame.contentDocument.getElementById('moss-preview-iframe');
    if (f && f.contentDocument) {
      const fr = f.getBoundingClientRect();
      innerR = { x: Math.round(fr.left), y: Math.round(fr.top), w: Math.round(fr.width), h: Math.round(fr.height) };
      innerRadius = parseFloat(getComputedStyle(f).borderRadius) || 0;
      jobs.push(rasterDoc(f.contentDocument, innerR.w, innerR.h));
    }
  }
  const [frameImg, innerImg] = await Promise.all(jobs);
  return { frameImg, innerImg, innerR, innerRadius };
}
// Each plate as the page shows it: its layout box (transform leaves offset*
// alone), turned by --r about its centre, the image fitted as object-fit
// contain with object-position, the LQIP colour under it until the image is in.
function drawPlates(g, k) {
  for (const pl of document.querySelectorAll('.plate')) {
    const cs = getComputedStyle(pl);
    const x = pl.offsetLeft - printRect.x, y = pl.offsetTop - printRect.y, w = pl.offsetWidth, h = pl.offsetHeight;
    const rot = parseFloat(cs.getPropertyValue('--r')) * Math.PI / 180 || 0, radius = parseFloat(cs.borderRadius) || 0;
    g.save();
    g.translate((x + w / 2) * k, (y + h / 2) * k); g.rotate(rot); g.translate(-w / 2 * k, -h / 2 * k);
    g.beginPath(); g.roundRect(0, 0, w * k, h * k, radius * k); g.clip();
    g.fillStyle = cs.backgroundColor; g.fillRect(0, 0, w * k, h * k);
    const im = pl.querySelector('img');
    if (im && im.complete && im.naturalWidth) {
      const pos = (cs.getPropertyValue('--pos') || '50% 50%').trim().split(/\s+/).map((v) => parseFloat(v) / 100);
      const sc = Math.min(w / im.naturalWidth, h / im.naturalHeight), sw = w / sc, sh = h / sc;
      const sx = (im.naturalWidth - sw) * (pos[0] ?? 0.5), sy = (im.naturalHeight - sh) * (pos[1] ?? 0.5);
      g.drawImage(im, sx, sy, sw, sh, 0, 0, w * k, h * k);
    }
    g.restore();
  }
}
function roundClip(g, r, k, radius) { g.beginPath(); g.roundRect(r.x * k, r.y * k, r.w * k, r.h * k, radius * k); g.clip(); }
// Scene 3's three artifacts are live layers rather than part of the shell
// print. Mobile needs their current pixels in the wash target, so rasterize
// the two same-origin documents (including a live sketch canvas) and freeze
// the detached video's already-decoded frame without asking for new assets.
async function rasterScene3Artifact(id) {
  const c = CARDS[id], el = c && c.el;
  if (!c || !el) return null;
  if (id === 'video') {
    const v = el.querySelector('video');
    if (!v) return null;
    if (v.readyState < 2 || !v.videoWidth) {
      const poster = new Image(); poster.src = v.poster || v.dataset.poster;
      try { await capped(poster.decode(), FETCH_MS, 'video poster timed out'); return poster; } catch (e) { return null; }
    }
    try {
      const cv = document.createElement('canvas'); cv.width = v.videoWidth; cv.height = v.videoHeight;
      cv.getContext('2d').drawImage(v, 0, 0);
      const im = new Image(); im.src = cv.toDataURL('image/jpeg', .9); await im.decode();
      return im;
    } catch (e) { return null; }
  }
  const frame = el.querySelector('iframe');
  const doc = frame && frame.contentDocument;
  if (!doc) return null;
  if (id === 'sk') {
    const canvas = doc.querySelector('canvas');
    if (!canvas) return null;
    const image = new Image(); image.src = canvas.mossCaptureFrame ? canvas.mossCaptureFrame() : canvas.toDataURL();
    await capped(image.decode(), FETCH_MS, 'sketch frame timed out');
    return image;
  }
  try { return await rasterDoc(doc, Math.round(c.width), Math.round(c.height), id === 'nb' ? { imagesUnder: true, canvasesOver: true } : { snapshotCanvases: true }); }
  catch (e) { console.warn(`Artifact ${id}: ${e.message}`); return null; }
}
function drawScene3Artifacts(g, k, images, raised = null) {
  const ids = [...S3_ORDER].sort((a, b) => (+(CARDS[a].el.style.zIndex || 0)) - (+(CARDS[b].el.style.zIndex || 0)));
  const ox = -printRect.x, oy = -printRect.y;
  for (const id of ids) {
    const im = images[id], c = CARDS[id], p = c.pose;
    if (!im || !p) continue;
    const isRaised = !!(c.docked || s3Drag?.id === id || c.el.matches(':focus-visible'));
    if (raised !== null && isRaised !== raised) continue;
    const w = c.width * p.s, h = c.height * p.s;
    g.save();
    // Docked artifacts are clipped by the article's measured paper aperture;
    // outside artifacts retain their full current pose. Normal outside cards
    // are drawn before the preview window; held/focused and docked cards are
    // drawn after it, matching cardDepths() and the live z-order.
    if (c.docked) {
      const x = Math.max(p.x, s3Paper.x), y = Math.max(p.y, s3Paper.y);
      const r = Math.min(p.x + w, s3Paper.x + s3Paper.w), b = Math.min(p.y + h, s3Paper.y + s3Paper.h);
      if (r <= x || b <= y) { g.restore(); continue; }
      g.beginPath(); g.rect((x + ox) * k, (y + oy) * k, (r - x) * k, (b - y) * k); g.clip();
    }
    g.drawImage(im, (p.x + ox) * k, (p.y + oy) * k, w * k, h * k);
    g.restore();
  }
}
async function prepareScene3Capture() {
  warmScene3Media();
  const waitFrame = (frame) => {
    if (frame.contentDocument?.readyState === 'complete' && frame.contentDocument.location.href !== 'about:blank') return Promise.resolve();
    return new Promise((resolve) => frame.addEventListener('load', resolve, { once: true }));
  };
  await capped(Promise.all([waitFrame($('sk')), waitFrame($('nb'))]), FETCH_MS, 'scene 3 media timed out').catch(() => {});
  await nestedPreviewReady(SHIPS);
  const video = $('s3-video-el');
  // A paused, preload-none video uses its existing poster until playback starts.
  // Capture can warm scene 3 while another scene is shown. Establish the same
  // deterministic poses enterScene3() would have supplied before measuring or
  // rasterizing any artifact.
  if (!s3Initialized) { placeScene3Artifacts(); s3Initialized = true; }
  cardDepths();
  let ready = false;
  for (let i = 0; i < 8 && !ready; i++) {
    ready = layoutScene3Layers();
    if (!ready) await new Promise((resolve) => requestAnimationFrame(resolve));
  }
  tellArtifacts(true);
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  tellArtifacts(sketchOn);
  if (!ready) throw new Error('scene 3 layers not ready');
}
// The print of the scene the DOM is showing now (the wash switches the DOM
// under its own canvas before asking for the target's print).
let captureMs = 0;
// Counters for the harness only; nothing in the page reads them. A wrapper so
// that the count is right however `takePrint` leaves (returned, thrown, timed out).
let captures = 0, inFlight = 0, peakInFlight = 0;
// The heaviest single <img> any print has actually inlined (fold(), IMG
// branch below) — a general trip-wire, not keyed to any one file: a heavy
// image that slips into a print despite the .sib/.plate exclusions shows up
// here as a byte count instead of as an intermittent drag failure.
let maxPrintImgBytes = 0;
async function capture(scene) {
  captures++; inFlight++; peakInFlight = Math.max(peakInFlight, inFlight);
  const generation = printGeneration;
  try {
    const c = await takePrint(scene);
    c.__printGeneration = generation;
    return c;
  } finally { inFlight--; }
}
async function takePrint(scene) {
  const t0 = performance.now();
  if (scene === 1) {
    await nestedPreviewReady(scene);
    const doc = shFrame.contentDocument?.getElementById('moss-preview-iframe')?.contentDocument;
    if (doc) {
      const [width, height] = docViewport(doc);
      const images = [...doc.querySelectorAll('img[src]')].filter(im => rectInFrame(width, height, im.getBoundingClientRect()));
      await capped(Promise.all(images.map(im => { im.loading = 'eager'; return im.decode().catch(() => {}); })), FETCH_MS, 'preview image decode timed out').catch(() => {});
    }
  }
  const artifactIds = scene === SHIPS ? [...S3_ORDER] : [];
  if (artifactIds.length) await prepareScene3Capture();
  const k = Math.min(mobileLayout() ? 1 : 2, devicePixelRatio || 1, MAX_PRINT_EDGE / Math.max(printW(), printH()));
  const c = document.createElement('canvas'); c.width = printW() * k; c.height = printH() * k;
  const g = c.getContext('2d');
  // the stage: plates, the box's shadow and ground, frames as holes
  const stageC = await fold(document, stage);
  // A print is the sheet at rest: not mid-wash, and not with scene 4's fan
  // already out. The strokes are page furniture the same as the siblings and
  // the shadow — they are drawn after the sheet has dried, and the sheet the
  // wash dissolves and cures is the control at the size it was left.
  stageC.classList.remove('morphing', 'fanned'); stageC.querySelector('#cell').style.transform = '';
  stageC.querySelector('#gl')?.remove(); stageC.querySelector('#fan')?.remove(); stageC.querySelectorAll('.ground').forEach((n) => n.remove());
  const styles = [...document.querySelectorAll('style')].map((st) => st.cloneNode(true));
  // The plates are drawn straight onto the print from their loaded images,
  // not through the SVG raster: Safari tiles an <img> inside a foreignObject
  // image, and a tiled plate dissolves into a grid.
  // The siblings are not in the print at all: the wash dissolves the centre
  // sheet, and they are page furniture around it, the same as its shadow.
  const noPlates = document.createElement('style'); noPlates.textContent = '.plate, .sib, #s3-video { display: none !important; }'; styles.push(noPlates, flatStyle(document));
  const at = document.createElement('div'); at.setAttribute('style', `position:absolute;left:${-printRect.x}px;top:${-printRect.y}px;width:${GEOM.cellW}px;height:${GEOM.cellH}px;--s:1;`);
  at.appendChild(stageC);
  // the box's own layout box, not its rect: in scene 4 the grown control has a
  // transform on it, and a transform moves the rect while the print is of the
  // sheet at rest
  const boxR = { x: box.offsetLeft - printRect.x, y: box.offsetTop - printRect.y, w: box.offsetWidth, h: box.offsetHeight };
  const radius = parseFloat(getComputedStyle(box).borderRadius) || 0;
  const frame = FRAMES[scene];
  // every scene but the editor is the shell around a page of its own; scene 4 keeps none of the page
  const jobs = [
    raster([...styles, at], printW(), printH()),
    rasterFrame(frame, Math.round(boxR.w), Math.round(boxR.h), scene >= 1 && scene !== DEPLOY),
  ];
  const artifactJobs = artifactIds.map((id) => rasterScene3Artifact(id));
  const [stageImg, shell, ...artifactImages] = await Promise.all([...jobs, ...artifactJobs]);
  if (artifactIds.some((_, i) => !artifactImages[i])) throw new Error('scene 3 artifact raster failed: ' + artifactIds.filter((_, i) => !artifactImages[i]).join(', '));
  const { frameImg, innerImg, innerRadius } = shell;
  // The inner frame's own rect (rasterFrame's, local to the shell) is
  // shifted onto the box's, in the cell's coordinates: the shell's viewport
  // is the box's own width in the shell's own CSS pixels, whatever the whole
  // composition is scaled to on screen. Dividing it by that scale again drew
  // the inner page 753 wide inside a 692 window at a 1440 one — latent while
  // the page's max-width was 1440 and --s was 1 there, live since the third
  // scene's two siblings widened it to 1584.
  const innerR = shell.innerR && { x: boxR.x + shell.innerR.x, y: boxR.y + shell.innerR.y, w: shell.innerR.w, h: shell.innerR.h };
  g.drawImage(stageImg, 0, 0, c.width, c.height);
  if (scene === 0) drawPlates(g, k);
  if (artifactIds.length) drawScene3Artifacts(g, k, Object.fromEntries(artifactIds.map((id, i) => [id, artifactImages[i]])), false);
  g.save();
  // Scene 4's sheet is the shell cut to the control's own circle, the same cut
  // the stylesheet makes on the live box: the print carries the real pixels of
  // the real control and nothing of the window around it.
  if (scene === DEPLOY) { const cs = getComputedStyle(stage);
    const cut = (n) => parseFloat(cs.getPropertyValue(n)) || 0;
    g.beginPath(); g.arc((boxR.x + cut('--pub-cx')) * k, (boxR.y + cut('--pub-cy')) * k, cut('--pub-r') * k, 0, Math.PI * 2); g.clip();
  } else roundClip(g, boxR, k, radius);
  g.drawImage(frameImg, boxR.x * k, boxR.y * k, boxR.w * k, frameImg.height * k); g.restore();
  if (innerImg) { g.save(); roundClip(g, boxR, k, radius); roundClip(g, innerR, k, innerRadius); g.drawImage(innerImg, innerR.x * k, innerR.y * k, innerR.w * k, innerImg.height * k); g.restore(); }
  if (artifactIds.length) drawScene3Artifacts(g, k, Object.fromEntries(artifactIds.map((id, i) => [id, artifactImages[i]])), true);
  captureMs = Math.round(performance.now() - t0);
  return c;
}
window.__capture = capture;
// The prints on hand, so a trigger never waits for a capture. The scene off
// screen is at rest (the poem finished, or the shell held), so its print is
// taken once, when the other scene is reached: the canvas shows the print of
// the scene on screen while the DOM switches under it for two frames. The
// scene on screen moves (the poem is typed), so its print is retaken every
// second the page rests, and at once when a sheet is put down.
const sheets = new Array(PHASE.length).fill(null);
// The scenes a change from here reaches first, and so the prints worth having on hand. The close's
// print is drawn, not captured, so it is no one's neighbour and needs none of its own.
const neighbours = (s) => s === SHARE ? [] : [s - 1, s + 1].filter((n) => n >= 0 && n < SHARE);
// This scene's own print and its neighbours'; the close needs none.
const needed = (s) => { const ns = neighbours(s); return ns.length ? [s, ...ns] : []; };
// Every scene with a captured print: the idle tick fills these, so a jump has its print on hand.
const washable = PHASE.map((_, s) => s).filter((s) => neighbours(s).length);
// When the shown print was replaced, and by which capture: a capture that
// started before the print now on hand was put there is stale, and a stale
// print must never take the place of a newer one.
let shownAt = 0, shownSeq = 0;
const setSheet = (scene, c) => {
  if (!c || c.__printGeneration !== printGeneration) return false;
  sheets[scene] = c; shownAt = performance.now(); shownSeq++; return true;
};
// Prints are the wash's. Reduced motion cuts, a machine without float render
// targets cuts, and a scene whose print has proved impossible cuts too; none of
// them needs a capture, and the retake loop was taking one every second anyway.
let printable = true, printFailures = 0, printRetryAt = 0;
// A phone short of GPU memory can take the context away. Nothing then draws,
// so changes cut instead of washing: a page that answers is better than a
// canvas frozen over it.
let simLost = false, washError = null;
canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); simLost = true; console.warn('watercolor: GPU context lost; transitions cut until it returns'); });
// The browser hands a lost context back, but the programs, textures and recordings of the old one died
// with it, so the simulation is built again.
canvas.addEventListener('webglcontextrestored', () => {
  try {
    const next = MossWatercolor.createSim(simOptions());
    if (!next) return;
    // the old context's recordings went with it: a leg in flight lands where it was going
    const flying = !!leg;
    dropLeg(); sim = next; sideCache.clear(); foot = null;
    if (flying) cutTo(target);
    simLost = false;
    console.info('watercolor: GPU context restored; transitions wash again');
    warmSoon();
  } catch (e) { console.warn('watercolor: could not build again after the GPU context returned:', e.message); }
});
const washing = () => !!sim && !reduce && printable && !simLost;
const primed = () => !washing() || needed(shown).every((n) => sheets[n]);   // a cut needs no prints
// The article iframe nested inside a scene's own shell (the preview pane),
// if this scene has one, and its offscreen `<img>`s by the same on-screen
// test `fold` uses. Not `fold`'s own clone — the LIVE elements, because what
// forces them to load lives one layer up from the fold.
// The nested moss-preview-iframe's own navigation (kicked off by the shell's
// own `setPreview`, home/ui/shell.html) is independent of `__shell` becoming
// available on its parent frame — `when()` above only proves the shell's own
// script has run, not that the article it just pointed the preview at has
// finished loading. `offscreenImgs()` below reads that iframe's live
// `<img>` elements to decide what to withhold from a reveal (2ec26e2); read
// too early, before the navigation lands, it finds none and withholds
// nothing, so every one of those images (not just the ones on screen) is
// free to fetch the moment the frame is revealed. `readyState === 'complete'`
// alone doesn't prove the article has loaded — the still-blank starting
// document the iframe is created with is 'complete' too — so this also
// checks the navigation has actually landed before trusting it.
async function nestedPreviewReady(scene) {
  const frame = FRAMES[scene], outer = frame && frame.contentDocument;
  const f = outer && outer.getElementById('moss-preview-iframe');
  if (!f || !f.src) return;
  const navigated = () => f.contentDocument && f.contentDocument.readyState === 'complete' && f.contentDocument.location.href !== 'about:blank';
  if (navigated()) return;
  await capped(new Promise((resolve) => f.addEventListener('load', resolve, { once: true })), FETCH_MS, 'preview iframe load timed out').catch(() => {});
}
function offscreenImgs(scene) {
  if (scene < 1 || scene === DEPLOY) return [];
  const frame = FRAMES[scene], outer = frame && frame.contentDocument;
  const f = outer && outer.getElementById('moss-preview-iframe');
  const doc = f && f.contentDocument; if (!doc) return [];
  const [vw, vh] = docViewport(doc);
  return [...doc.querySelectorAll('img[src]')].filter((im) => !rectInFrame(vw, vh, im.getBoundingClientRect()));
}
// `sceneClasses(other)` below is the one thing that can make this preview
// iframe visible for the first time — and a same-origin iframe going from
// unseen to seen flushes every `loading=lazy` image inside it at once, not
// just the ones its own viewport shows (the earlier article had 27 plates in
// one burst, confirmed independent of `fold`'s own inlining — CDP shows the
// browser's own loader as the initiator, not this page's script). Pulling an
// offscreen image's src off for exactly the reveal-and-capture window, and
// putting it back once captured, keeps that flush from ever seeing them:
// restoring while the frame is already visible (not freshly unfrozen) lets
// native lazy loading re-evaluate them correctly, which is what the
// resource-stall-free steady state already does for the shown scene.
function withholdOffscreen(scene) {
  // A decoded image is already safe from the reveal burst and is valid print
  // input. Keep its source in place so a warm capture cannot serialize a blank
  // hole or leave the live preview waiting on restoration.
  const imgs = offscreenImgs(scene).filter((im) => !(im.complete && im.naturalWidth));
  if (!imgs.length) return () => {};
  const saved = imgs.map((im) => {
    const pic = im.parentElement && im.parentElement.tagName === 'PICTURE' ? im.parentElement : null;
    const sources = pic ? [...pic.querySelectorAll('source[srcset]')] : [];
    const entry = { im, src: im.getAttribute('src'), srcset: im.getAttribute('srcset'), sources: sources.map((s) => [s, s.getAttribute('srcset')]) };
    im.removeAttribute('src'); im.removeAttribute('srcset');
    sources.forEach((s) => s.removeAttribute('srcset'));
    return entry;
  });
  let restored = false;
  return () => {
    if (restored) return; restored = true;
    for (const { im, src, srcset, sources } of saved) {
      if (src != null) im.setAttribute('src', src);
      if (srcset != null) im.setAttribute('srcset', srcset);
      for (const [s, v] of sources) if (v != null) s.setAttribute('srcset', v);
    }
  };
}
// Which scenes is the caller's: a wash refreshes the neighbours it might run to
// next, and a jump or the idle tick asks for one the prints on hand are missing.
async function takeOthers(list = neighbours(shown)) {
  // Neighbour prints are immutable handoff state once warmed. Re-entering a
  // live scene to refresh an already-held print changes its measured shell
  // width and data-scene for several frames; that mutation is visible even
  // when the capture itself is hidden under the wash canvas. A neighbour keeps
  // the print taken while the reader stood in it.
  list = list.filter((other) => !sheets[other]);
  if (!list.length) return;
  const from = shown;
  let held = false, pinned = '';
  for (const other of list) {
    // Two frames pass before the capture, and a reader can start a wash inside
    // them: the print is then the next rest's, not this one's.
    if (running()) break;
    await nestedPreviewReady(other);
    if (running() || shown !== from) break;
    if (!held) {
      holdCanvas(sheets[from], from); held = true;
      // The held canvas is inside the cell, and scene 4's phone zoom follows the
      // stage's scene: pin the scale the reader sees while the stage is switched.
      pinned = cell.style.transform; cell.style.transform = getComputedStyle(cell).transform;
    }
    const restoreImgs = withholdOffscreen(other);
    sceneClasses(other);
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    if (running()) { restoreImgs(); break; }
    // An unprintable neighbour must not lock every transition behind primed()
    // and repeatedly switch the live stage while retrying. Use the existing
    // cut fallback for this visit, then restore the visible scene below.
    try { setSheet(other, await capture(other)); printFailures = 0; }
    catch (e) {
      // Cut for now, and try again a little later: a print that failed while images and fonts were still
      // arriving is not one that is impossible, and switching the morph off for the whole visit is why a
      // first visit could cut where a reload washed.
      printable = false; printFailures++; printRetryAt = performance.now() + 4000 * printFailures;
      console.warn('Watercolor unavailable:', e.message); break;
    }
    finally { restoreImgs(); }
  }
  // The reader may have crossed a boundary while the foreignObject capture was
  // drawing. Restore the scene that actually won, not the one the warmer began
  // on, or its old width and morph cover flash after the new scene has arrived.
  sceneClasses(shown);
  if (held && !running()) cell.style.transform = pinned;   // a wash begun meanwhile owns the transform
  // The scene comes back already standing. Its furniture — the siblings, the
  // control, the fan — has not been anywhere the reader could see, and replaying
  // the transitions that bring it in is a flicker every time a print is taken.
  if (held) snapStage();
  if (held && !running()) stage.classList.remove('morphing');   // a wash that has begun meanwhile keeps the canvas up
  if (held && !running() && shown === SHIPS) layoutScene3Layers();
}
// One retake at a time. A capture slower than the tick (WebKit's foreignObject
// path, or a document that has grown) used to let the next tick start a second
// one: the two competed for the same work, each made the other slower, and they
// could finish out of order and put a stale print back on hand. A tick that
// finds one running is skipped, not queued.
let retaking = false;
// A scene reached without a wash (the harness's `__still`, a capture that failed
// once) leaves a print missing, and `primed()` then blocks every wash and every
// retake — including the retake that would have filled it. The tick that retakes
// fills whatever gap it finds first, the scene on screen before its neighbours.
// `booted` is what keeps the tick off the boot: until ready() has taken its own
// prints nothing is primed, and a fill that starts meanwhile is a second capture
// drawing beside the first — which is exactly what the retake flag exists to stop.
// It fills past what this scene needs, as far as every scene a wash can reach,
// because the scene a jump asks for is not one of this scene's neighbours.
let booted = false;
async function fillPrints() {
  if (!booted || retaking || running() || !washing() || !needed(shown).length) return false;   // scene 5 has no print to hold the canvas with
  // one a tick: each capture holds the canvas up over a reader who is resting
  const scene = [...needed(shown), ...washable].find((s) => !sheets[s]);
  if (scene == null) return false;
  if (mobileLayout() && scene >= SHIPS && shown < 1 && target < 1) return false;
  retaking = true;
  try {
    if (scene === shown) { const c = await capture(scene); if (scene === shown) setSheet(scene, c); }
    else await takeOthers([scene]);
  } catch (e) { console.warn('print fill skipped:', e.message); }
  finally { retaking = false; }
  return true;
}
async function retakeShown() {
  if (mobileLayout() || retaking || running() || !washing() || !needed(shown).length) return;
  retaking = true;
  const scene = shown, seq = shownSeq;
  try {
    const c = await capture(scene);
    // Not if a wash has begun meanwhile, not if a newer print landed while this
    // one drew, and not if the scene changed under it: with three scenes the
    // print of the one that was showing is not the print of the one that is.
    if (!running() && scene === shown && seq === shownSeq && c.__printGeneration === printGeneration) setSheet(scene, c);
  } catch (e) {
    console.warn('retake skipped:', e.message);   // late or failed: the print on hand is still good
  } finally { retaking = false; }
}
// Every print the page takes for itself is discretionary work, and none of it
// may run under a reader who is moving. A capture is 14 to 54ms of clone and
// serialize on the main thread (measured 2026-09-14), and `takeOthers` switches
// the DOM under the canvas besides — a reader still scrolling would see a page
// that had stopped answering. So the warmer waits for a real rest — the scroll
// still for IDLE_REST and nothing running — and then the browser's own idle
// callback picks the frame (WebKit shipped one late, hence the fallback). One
// piece of work a tick, so no rest pays for two captures at once.
const IDLE_REST = 180, WARM_MS = 1000, IDLE_WAIT = 300;
const whenIdle = window.requestIdleCallback ? (fn) => requestIdleCallback(fn, { timeout: IDLE_WAIT }) : (fn) => setTimeout(fn, 1);
const atRest = () => !running() && !document.hidden && performance.now() - restSince >= IDLE_REST;
// A neighbour keeps the print taken while the reader stood in it, and only the
// scene on screen is retaken: a wash back is better run onto a print that is a
// moment old than cut, and `takeOthers` never re-enters a scene that has one.
let warmTimer = null;
function warmSoon(ms = WARM_MS) { if (warmTimer != null) return; warmTimer = setTimeout(() => { warmTimer = null; whenIdle(warm); }, ms); }
const PRINT_TRIES = 4;
async function warm() {
  if (document.documentElement.dataset.static) return;
  warmSoon();            // the next tick is a second from this one's start, not from its end
  if (!printable && printFailures < PRINT_TRIES && performance.now() >= printRetryAt) printable = true;
  // On mobile nothing is captured while the reader crosses a boundary — a
  // capture holds the canvas still over a moving page, and a wash no longer
  // waits for one — but a reader standing in a scene is enough, rest or not.
  const standing = mobileLayout() && !running() && target === shown && Math.abs(progressAt() - shown) < .002;
  if (!atRest() && !standing) return;
  // One thing a tick, in this order: a print a jump may ask for that nobody has
  // taken, then the scene on screen, whose print goes off because the scene moves.
  if (!await fillPrints()) await retakeShown();
}
warmSoon();
// The closing scene has no captured print or embedded app dependency. A cold
// load can reach the document bottom while those earlier scenes are still
// loading; let the terminal position stand immediately instead of queuing it
// behind prints the reader has already passed. If they reverse before boot,
// onScroll keeps the new target and the chase takes the page back after boot.
function standAtTerminalClose() {
  shown = target = SHARE;
  still(SHARE);
  mountLoop();
  setCross(1);
}
// The scene at the middle of the window is the one being read.
const LINE = 0.5;
const textTop = (sec) => sec.firstElementChild.getBoundingClientRect().top;
const textBottom = (sec) => sec.lastElementChild.getBoundingClientRect().bottom;
// Where the reader is on a phone, read whole rather than counted up one crossing at a time: the
// scene whose text is being read, or a fraction between two scenes while the page travels from
// one text to the next. Because this is a position and not a tally, a swipe that clears three
// texts names the scene it landed on from its first frame, and the wash in flight is re-pointed
// at it. On desktop the same question is answered by restProgress, from the rests.
const progressAt = () => {
  if (mobileLayout()) {
    for (let scene = 0; scene < DEPLOY; scene++) {
      const q = mobileInkProgress(scenesEl[scene].firstElementChild);
      if (q < 1) return scene + q;
    }
    return DEPLOY + mobileInkProgress(scenesEl[DEPLOY].firstElementChild);
  }
  return 0;
};
// Where the real page stands between rests on desktop: the scene it rests on, or a fraction
// toward the next rest. It moves as soon as the page sets off, so the wash starts with the gesture.
const restProgress = () => {
  const ys = rests();   // ys[i + 1] is scene i's
  for (let i = 0; i < SHARE; i++) if (scrollY < ys[i + 2]) return i + clamp01((scrollY - ys[i + 1]) / Math.max(1, ys[i + 2] - ys[i + 1]));
  return SHARE;
};
let asked = null;
// warmScene3Media (defined with the rest of scene 3's own script, below)
// needs this declared up here, ahead of watchScroll's own IIFE (further
// down): that IIFE's first call is synchronous, part of this same top-level
// script's own run, and on a reload that restores scrollY past scene 1 it
// reaches onScroll's `t >= SHIPS - 1` check below before the script has gone
// anywhere near warmScene3Media's own definition — a `let` declared down
// there would throw "before initialization" on that very first tick, an
// uncaught exception that stops the rest of this script cold (`window.__state`
// and everything after it would never be defined). A `let` this early has no
// such window.
let s3MediaWarmed = false;
// The scene being read. On desktop: the nearest, held until the page is HYST of a scene past the
// halfway mark, so a reader resting on a boundary does not turn the picture back and forth. On a phone
// the copy crossing the picture is the change itself: the picture sets off toward the next scene as
// soon as its copy touches the picture, and back as soon as the reader turns (dir, the sign of the
// page's last movement; 0 keeps the scene asked for).
const HYST = .15;
function onScroll(dir = 0) {
  const phone = mobileLayout(), p = phone ? progressAt() : restProgress(), near = Math.round(p);
  const t = phone
    ? Math.abs(p - near) < .002 ? near : dir > 0 ? Math.ceil(p) : dir < 0 ? Math.floor(p) : asked ?? near
    : asked != null && Math.abs(p - asked) < .5 + HYST ? asked : near;
  if (t >= SHIPS - 1) warmScene3Media();
  // The position asks for a scene when the scene it names changes, so a scene set by another
  // hand (the signup link, the harness's `__still`) is left standing until the reader moves.
  // Before boot nothing can wash, and the close needs no print: a page loaded at the bottom stands on
  // it at once, and while it stands there the film follows the page directly, so a reader who scrolls
  // back up uncovers scene 4 rather than waiting behind the film for the demos to load.
  if (!booted && shown === SHARE) {
    const q = mobileLayout() ? mobileInkProgress(scenesEl[DEPLOY].firstElementChild) : clamp01((scrollY - restY(DEPLOY)) / Math.max(1, restY(SHARE) - restY(DEPLOY)));
    setCross(crossAt(q));
  }
  if (t !== asked) asked = target = t;
  // a phone asks for the close as its copy starts crossing; before boot it stands there only once nearer
  if (!booted && (phone ? near : t) === SHARE && shown !== SHARE) standAtTerminalClose();
}
// The sheets are loose: while the editor is on screen a plate can be dragged
// anywhere plateBounds() allows, and the print rectangle expands on drop when
// it leaves the resting domain. The wash then takes the live layout from that
// expanded print, using the same single watercolor engine.
{
  let held = null;
  stage.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    const pl = e.target.closest('.plate'); if (!pl || running() || shown !== 0) return;
    held = { pl, x: e.clientX, y: e.clientY, left: pl.offsetLeft, top: pl.offsetTop };
    pl.classList.add('held'); pl.setPointerCapture(e.pointerId); e.preventDefault();
  });
  stage.addEventListener('pointermove', (e) => {
    if (!held) return;
    const b = plateBounds(), w = held.pl.offsetWidth, h = held.pl.offsetHeight;
    const x = clampTo(held.left + (e.clientX - held.x) / SCALE, b.xMin, Math.max(b.xMin, b.xMax - w));
    const y = clampTo(held.top + (e.clientY - held.y) / SCALE, b.yMin, Math.max(b.yMin, b.yMax - h));
    held.pl.style.left = x + 'px'; held.pl.style.top = y + 'px';
  });
  const drop = () => {
    if (!held) return;
    const { pl } = held;
    pl.classList.remove('held'); held = null;
    const outsideBase = pl.offsetLeft < -GEOM.pad || pl.offsetTop < -GEOM.pad ||
      pl.offsetLeft + pl.offsetWidth > GEOM.cellW + GEOM.pad ||
      pl.offsetTop + pl.offsetHeight > GEOM.cellH + GEOM.pad;
    if (outsideBase) { printExpanded = true; setPrintRect(currentPrintRect()); }
    retakeShown();
  };
  stage.addEventListener('pointerup', drop); stage.addEventListener('pointercancel', drop);
}
// Read the position every frame rather than listening for scroll events: the
// events arrive a frame late at best and were seen not to arrive at all after a
// long frame, and a comparison per frame costs nothing.
let lastScrollY = null;
let lastWatchT = performance.now();
// Another width is another layout: read the scene afresh from where the page stands, not from the
// direction the browser's own scroll correction took.
let readWidth = innerWidth;
addEventListener('resize', () => { if (innerWidth !== readWidth) { readWidth = innerWidth; lastScrollY = null; asked = null; } });
// restY: the scroll position that rests on a scene, at the centre of its text (textTop() to
// textBottom()) on the reading line. rests() collects these, and restProgress reads positions back
// against them, so a rest and the judgement of where the page landed share one definition.
// Frame the title and signup together; the footer remains a natural scroll away.
function closingRestY() {
  const max = Math.max(0, document.documentElement.scrollHeight - innerHeight);
  if (mobileLayout()) return max;
  const top = scrollY + document.querySelector('#five h2').getBoundingClientRect().top;
  const bottom = scrollY + document.querySelector('#beta input[type="email"]').getBoundingClientRect().bottom;
  const centered = (top + bottom - innerHeight) / 2;
  const withFormVisible = Math.max(centered, bottom - innerHeight + 56);
  return Math.round(Math.max(0, Math.min(max, withFormVisible)));
}
const restY = (scene) => {
  if (scene < 0) return 0;
  if (scene === SHARE) return closingRestY();
  if (mobileLayout()) {
    // the first copy just below the pinned art; after it, the copy before has just cleared it
    // (rounded up: a sub-pixel short of clearing is still the transition, not the rest)
    const band = mobileVisualBand();
    return Math.ceil(scrollY + (scene === 0 ? textTop(scenesEl[0]) - band.bottom - 24 : textBottom(scenesEl[scene - 1]) - band.top));
  }
  const top = textTop(scenesEl[scene]), bot = textBottom(scenesEl[scene]);
  return Math.round(scrollY + (top + bot) / 2 - innerHeight * LINE);
};
let restSince = performance.now();
// The rests in order: the top of the document, then each scene's, then the close's. Entry i is
// scene i - 1's.
const rests = () => Array.from({ length: SHARE + 2 }, (_, i) => restY(i - 1));
// the rest nearest a position (the page's, by default), the top of the document counting as one
const nearestRest = (y = scrollY) => { const ys = rests(); return ys.reduce((best, r, i) => (Math.abs(y - r) < Math.abs(y - ys[best]) ? i : best), 0) - 1; };
// One substep of a critically damped spring (c = 2*sqrt(k) is always
// critical): given the current displacement from target and velocity, the
// next of each after dt seconds. Substepped at 240Hz regardless of the
// caller's own dt, which is what keeps the integration stable whatever the
// frame length is. A scene-3 card's release (settleCard) and the page's own
// settle on a scene (settleTo) both use it.
function springStep(x, v, dt, k) {
  const c = 2 * Math.sqrt(k);
  for (let n = Math.max(1, Math.ceil(dt * 240)), h = dt / n; n-- > 0;) { v += (-k * x - c * v) * h; x += v * h; }
  return [x, v];
}
// Keys are scene steps: PageDown, Space and ArrowDown scroll to the next rest, PageUp,
// Shift+Space and ArrowUp to the one before, Home and End to the top and the close. A step is a
// smooth scroll to a rest and has no pacing of its own: the browser moves the page and the
// picture follows. Typing, a focused control's own Space, a modified key, and scene 5's own
// scrolling below its rest keep the browser's, as do Shift with anything but Space (it extends
// a selection) and a focused control that uses the arrows itself; so does a phone. The editor
// demo takes focus to show its caret, so keys also arrive in the demos' frames: there they are
// the page's until the reader works in that demo, and from then they are the demo's.
const KEY_STEP = { PageDown: 1, ArrowDown: 1, ' ': 1, PageUp: -1, ArrowUp: -1, Home: -1, End: 1 };
let demoInUse = false;
// The rest a step or a carried-on notch is heading for, until the page has stopped moving: a
// held key or a quick second press goes on from there, not from where the page still stands.
let aimed = null;
const scrollToRest = (scene) => { aimed = scene; settling = null; scrollTo({ top: restY(scene), behavior: reduce ? 'auto' : 'smooth' }); };
function sceneKey(e, fromDemo) {
  if (mobileLayout() || e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || (fromDemo && demoInUse)) return;
  if (e.shiftKey && e.key !== ' ') return;
  if (!fromDemo && (e.target.closest?.('input, textarea, select, video, audio, [contenteditable="true"], [role="slider"], [role="listbox"], [role="tablist"], [role="radiogroup"], [role="menu"], [role="grid"], [role="tree"], [role="spinbutton"], [role="combobox"]') || (e.key === ' ' && e.target.closest?.('button, a, summary')))) return;
  const dir = e.key === ' ' && e.shiftKey ? -1 : KEY_STEP[e.key];
  if (dir == null || (inClose() && !(dir < 0 && scrollY <= restY(SHARE) + 2))) return;
  e.preventDefault();
  const far = e.key === 'Home' || e.key === 'End';
  scrollToRest(far ? (dir < 0 ? -1 : SHARE) : Math.max(-1, Math.min(SHARE, (aimed ?? nearestRest()) + dir)));
}
addEventListener('keydown', (e) => sceneKey(e, false));
// pointerdown on the page itself (a frame's own never reaches here): no demo is in use
addEventListener('pointerdown', () => { demoInUse = false; aimed = null; settling = null; }, true);
// Paging on desktop, as a paged scroll view does it: the reader's own scroll is the browser's, and
// once their fingers have let go the page goes on to a scene in one motion. A trackpad's glide (the
// decaying wheel events a system sends after the fingers lift) commits the page to the scene the glide
// was heading for, never short of the next one past where the gesture began; a wheel notch commits at
// once to the next. From there the page carries on at the speed it had and settles on that scene
// (settle(), a critically damped spring), and the rest of the glide's events are absorbed so they do not
// fight it. The reader's own scroll is never cancelled: a push the other way, or a harder one, hands the
// page straight back. A slow drag that ends with no glide is settled once the wheel is quiet, onto the
// next scene if it went past PAGE_MIN, otherwise back where it began. ?snap=off scrolls freely.
const PAGING = new URLSearchParams(location.search).get('snap') !== 'off';
const PAGE_MIN = 30, QUIET_MS = 80, SETTLE_K = 150, GLIDE_R = .95, GLIDE_TAIL_MS = 400;
let stoodAt = 0, gesture = null, settling = null, lastV = 0;
const restsBeyond = (from, dir) => rests().filter((r) => (r - from) * dir > 2);
function settleTo(to) {
  const y0 = scrollY;
  settling = { to, y: y0, v: lastV, set: y0, t: performance.now() };
  const step = (now) => {
    if (!settling || settling.to !== to) return;
    // what the browser still had of the wheel's own scroll is taken in, not fought; the reader's own
    // input (another wheel, a key, a pointer) is what stops a settle
    if (Math.abs(scrollY - settling.set) > 3) settling.y = scrollY;
    const dt = Math.min(.05, (now - settling.t) / 1000); settling.t = now;
    const [x, v] = springStep(settling.y - to, settling.v, dt, SETTLE_K);
    settling.y = to + x; settling.v = v;
    if (Math.abs(x) < .5 && Math.abs(v) < 8) { scrollTo({ top: to, behavior: 'instant' }); settling = null; return; }
    settling.set = Math.round(settling.y); scrollTo({ top: settling.set, behavior: 'instant' });
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}
// the scene a gesture commits to: the rest nearest where the page would end, never short of the next
function commit(projected) {
  const g = gesture, ahead = restsBeyond(g.from, g.dir);
  if (!ahead.length || (g.dir > 0 && g.from >= restY(SHARE) - 2)) { g.done = true; return false; }   // scene 5's own scrolling is the reader's
  const to = ahead.reduce((a, b) => (Math.abs(b - projected) < Math.abs(a - projected) ? b : a));
  g.done = true; settleTo(to); return true;
}
// an event that goes on a committed glide: the same way, and no harder than its last few
const tailOf = (g, dir, size) => dir === g.dir && size <= Math.max(...g.sizes.slice(-3), 1) * 1.15;
function onPagingWheel(e) {
  if (!PAGING || reduce || mobileLayout() || e.ctrlKey || !e.deltaY) return;
  if (e.view && e.view !== window && usable(e.view)) return;   // a frame the reader can use scrolls itself
  const now = performance.now(), d = e.deltaY, dir = Math.sign(d), size = Math.abs(d) * (e.deltaMode ? 40 : 1);
  // a committed glide's tail can come in late on a busy page; it is still the glide's, not a new scroll
  const tail = gesture?.done && now - gesture.at < GLIDE_TAIL_MS && tailOf(gesture, dir, size);
  if (!tail && (!gesture || now - gesture.at > QUIET_MS || (dir !== gesture.dir && !gesture.done))) {
    settling = null;
    gesture = { from: Math.abs(scrollY - stoodAt) < 300 ? stoodAt : scrollY, dir, at: now, sizes: [], done: false };
  }
  const g = gesture; g.at = now;
  if (g.done) {
    // the glide's tail goes to the settle; a push the other way or a harder one is the reader's again
    if (tailOf(g, dir, size)) { e.preventDefault(); g.sizes.push(size); return; }
    settling = null; gesture = { from: scrollY, dir, at: now, sizes: [size], done: false }; return;
  }
  g.sizes.push(size);
  if (g.sizes.length === 1 && (e.deltaMode || size >= 50)) { e.preventDefault(); commit(g.from + dir * size); return; }   // a notch
  const n = g.sizes.length, peak = Math.max(...g.sizes);
  const gliding = n >= 4 && g.sizes.slice(-3).every((s, i, a) => i === 0 || s < a[i - 1] * .99) && size <= peak * .85;
  if (gliding && commit(scrollY + dir * size * GLIDE_R / (1 - GLIDE_R))) e.preventDefault();
}
// Wheel events over a frame are the frame's own, so every same-origin frame hears them for the page.
const heardFrames = new WeakSet();
function hearWheel(frame) {
  const hook = () => {
    let win; try { win = frame.contentWindow; if (!win) return; win.document; } catch { return; }
    if (!win.__landingWheel) { win.__landingWheel = true; win.addEventListener('wheel', onPagingWheel, { passive: false, capture: true }); }
    for (const inner of win.document.querySelectorAll('iframe')) hearWheel(inner);
  };
  if (!heardFrames.has(frame)) { heardFrames.add(frame); frame.addEventListener('load', hook); }
  hook();
}
const usable = (win) => {
  for (let w = win; w && w !== window; w = w.parent) { const fe = w.frameElement; if (!fe || fe.ownerDocument.defaultView.getComputedStyle(fe).pointerEvents === 'none') return false; }
  return true;
};
addEventListener('wheel', onPagingWheel, { passive: false, capture: true });
for (const frame of document.querySelectorAll('iframe')) hearWheel(frame);

// The close has let go of its composition: its print no longer describes
// targets that move again, and the next close takes a fresh one. Back in scene
// 4 the targets resume, and any not yet out follow in the same cascade.
function releaseClose(resume) {
  if (!orbitFrozen) return;
  orbitFrozen = false; holdVisual(false);
  if (!resume) return;
  orbitSim?.restart();
  const next = orbitNodes ? orbitNodes.findIndex((n) => !n.popAt) : -1;
  if (next >= 0 && !reduce) popAll(next);
}
// Desktop's visual is pinned in a page that ends before the close does, so
// while the close holds its composition the visual is held fixed where the pin
// left it: scene 4 dissolves and turns into scene 5 in place, not scrolling away.
// Placed from its column, which stays in flow, so a resize can place it again
// (and let it go if the page has become the phone layout).
function holdVisual(on) {
  const vis = document.getElementById('vis');
  on = on && !mobileLayout();
  if (on) { const r = document.getElementById('col').getBoundingClientRect(); vis.style.left = r.left + 'px'; vis.style.width = r.width + 'px'; }
  else vis.style.left = vis.style.width = '';
  vis.classList.toggle('held', on);
}
const wrapWords = (g, text, width) => text.split(/\s+/).reduce((lines, word) => {
  const last = lines[lines.length - 1];
  if (last && g.measureText(last + ' ' + word).width <= width) lines[lines.length - 1] = last + ' ' + word; else lines.push(word);
  return lines;
}, []);
function deployPrint(withControl = true) {
  const copy = document.createElement('canvas'); copy.width = printW(); copy.height = printH();
  const g = copy.getContext('2d'), ox = -printRect.x, oy = -printRect.y, now = performance.now();
  // Each target as the page shows it at its current physics position: the
  // circle with its shadow and hairline ring (the two layers of .orbit-circle's
  // box-shadow, which a canvas cannot read back: change them together), and
  // its logo, or its name where it has none.
  for (let i = 0; i < (orbitNodes?.length || 0); i++) {
    const n = orbitNodes[i], el = orbitEls[i], im = el.querySelector('img');
    const s = Math.max(0, popScale(n, now)), radius = ORBIT_D * s / 2, x = n.x + ox, y = n.y + oy;
    if (!n.popAt || !radius) continue;
    g.save();
    g.beginPath(); g.arc(x, y, radius, 0, Math.PI * 2);
    g.shadowColor = 'rgba(0,0,0,.12)'; g.shadowBlur = 2 * s; g.shadowOffsetY = s;
    g.fillStyle = getComputedStyle(el).backgroundColor; g.fill();
    g.shadowColor = 'transparent';
    g.beginPath(); g.arc(x, y, radius + s / 2, 0, Math.PI * 2); g.lineWidth = s; g.strokeStyle = 'rgba(0,0,0,.08)'; g.stroke();
    g.beginPath(); g.arc(x, y, radius, 0, Math.PI * 2); g.clip();
    g.translate(x, y); g.rotate(popTurn(n, now)); g.translate(-x, -y);   // a target caught still rocking from its pop
    if (el.classList.contains('has-logo') && im?.complete && im.naturalWidth) {
      const k = Math.min(radius * 1.24 / im.naturalWidth, radius * 1.24 / im.naturalHeight);
      g.drawImage(im, x - im.naturalWidth * k / 2, y - im.naturalHeight * k / 2, im.naturalWidth * k, im.naturalHeight * k);
    } else {
      const fb = el.querySelector('.orbit-fallback'), fs = getComputedStyle(fb), size = parseFloat(fs.fontSize) * s;
      g.font = `${fs.fontWeight} ${size}px ${fs.fontFamily}`; g.fillStyle = fs.color; g.textAlign = 'center'; g.textBaseline = 'middle';
      const lines = wrapWords(g, fb.textContent, ORBIT_D * .88 * s);
      lines.forEach((line, j) => g.fillText(line, x, y + (j - (lines.length - 1) / 2) * size * 1.05));
    }
    g.restore();
  }
  if (withControl) drawControl(g, GEOM.cellW / 2 + ox, GEOM.cellH / 2 + oy);
  return copy;
}
// The grown control, drawn from its own markup rather than cut from scene 4's print, so the close
// never waits for a capture: the disc in its colour and the icon's paths where the button places them.
// The shell's icon is paths alone; another element in it would be left out of the close.
function drawControl(g, x, y) {
  const button = publishButton(), b = button?.getBoundingClientRect();
  if (!b?.width) return;
  const style = button.ownerDocument.defaultView.getComputedStyle(button), k = PUB_SCALE;
  g.save();
  g.beginPath(); g.arc(x, y, b.width / 2 * k, 0, Math.PI * 2); g.fillStyle = style.backgroundColor; g.fill();
  const icon = [...button.querySelectorAll('svg')].find((svg) => svg.getClientRects().length), r = icon?.getBoundingClientRect();
  const box = icon?.viewBox.baseVal || (r && { x: 0, y: 0, width: r.width, height: r.height });
  if (box?.width) {
    // the icon's rendered box, its CSS nudge included, placed relative to the button's centre
    g.translate(x + (r.left + r.width / 2 - b.left - b.width / 2) * k, y + (r.top + r.height / 2 - b.top - b.height / 2) * k);
    g.scale(r.width * k / box.width, r.height * k / box.height); g.translate(-box.x - box.width / 2, -box.y - box.height / 2);
    g.strokeStyle = style.color; g.lineWidth = +icon.getAttribute('stroke-width') || 2; g.lineCap = g.lineJoin = 'round';
    for (const path of icon.querySelectorAll('path')) g.stroke(new Path2D(path.getAttribute('d')));
  }
  g.restore();
}
function closingPigmentPrint() {
  const sheet = document.createElement('canvas'); sheet.width = printW(); sheet.height = printH();
  const g = sheet.getContext('2d');
  if (closingPoster.complete && closingPoster.naturalWidth) {
    const k = Math.max(sheet.width / closingPoster.naturalWidth, sheet.height / closingPoster.naturalHeight);
    g.globalAlpha = .45;
    g.drawImage(closingPoster, (sheet.width - closingPoster.naturalWidth * k) / 2, (sheet.height - closingPoster.naturalHeight * k) / 2, closingPoster.naturalWidth * k, closingPoster.naturalHeight * k);
    g.globalAlpha = 1;
  } else { g.fillStyle = '#777777'; g.fillRect(0, 0, sheet.width, sheet.height); }
  g.globalCompositeOperation = 'destination-in';
  const gradient = g.createRadialGradient(sheet.width / 2, sheet.height / 2, 35, sheet.width / 2, sheet.height / 2, sheet.width * .5);
  gradient.addColorStop(0, '#000'); gradient.addColorStop(.55, '#000b'); gradient.addColorStop(1, '#0000');
  g.fillStyle = gradient; g.fillRect(0, 0, sheet.width, sheet.height);
  return sheet;
}
// Leaving scene 4 for the close, its logos give up their colour as ink heavier than they show
// (CLOSE_DOSE), slowly (CLOSE_LIFT of the usual rate), so each bleeds its own colour before the blooms
// meet, and the wash is never thinned (CLOSE_SIDE's rinse); the film's print then gathers out of it.
const CLOSE_DOSE = 30, CLOSE_LIFT = .3;

// The page's real position decides when the pinned visual leaves its sticky range, so a
// page that has already moved on to the close must hold the visual in place while the picture
// is still catching up. Fixed at the top is where the sticky visual already stands, so holding
// a quarter screen early changes nothing on screen and covers a native jump past the margin.
function syncHeldVisual() {
  if (mobileLayout() || reduce) return;
  const want = orbitFrozen || scrollY > restY(DEPLOY) - innerHeight / 4;
  if (want !== document.getElementById('vis').classList.contains('held')) holdVisual(want);
}
// Each frame: the page's own movement names the scene the reader is reading (onScroll), and the
// chase runs the picture toward it.
function drivePicture(now) {
  const first = lastScrollY == null, real = first ? 0 : scrollY - lastScrollY;
  lastScrollY = scrollY;
  if (real) restSince = now;
  if (now - restSince > 150) aimed = null;
  if (!real && now - restSince > 100 && !settling) stoodAt = scrollY;
  lastV = lastV * .5 + (real / Math.max(1e-3, (now - lastWatchT) / 1000)) * .5;
  // A gesture that ended with no glide goes on to the next scene once it went PAGE_MIN; a shorter one
  // goes back to the scene it began on, or, begun between scenes (a settle interrupted by a stray
  // event), to the nearest. Below the close the page is the reader's.
  if (gesture && !gesture.done && !settling && now - gesture.at > QUIET_MS && !real) {
    const g = gesture; g.done = true;
    if (Math.abs(scrollY - g.from) >= PAGE_MIN) commit(scrollY);
    else if (scrollY <= restY(SHARE) + 2) {
      const ys = rests(), to = ys.find((r) => Math.abs(r - g.from) <= 2) ?? ys.reduce((a, b) => (Math.abs(b - scrollY) < Math.abs(a - scrollY) ? b : a));
      if (Math.abs(scrollY - to) > 1) { lastV = 0; settleTo(to); }
    }
  }
  if (!mobileLayout() || real || first) onScroll(Math.sign(real));
  syncHeldVisual();
  const dt = Math.min(0.25, Math.max(0, (now - lastWatchT) / 1000)); lastWatchT = now;
  try { chaseFrame(now, dt); }
  catch (e) { washError = e.message; console.error('chase frame failed; cutting to the target:', e); cutTo(target); }
}

// ── The chase: the picture runs toward the scene being read ───────────────
// The picture is always somewhere along one leg, from x toward y, at p in [0, 1]: x dissolves into
// its mixed wash, the two washes mix, and y gathers out of its own wash (legAt). p moves at the
// page's own speed, toward 1 while y is the target and back toward 0 while x is. A new target turns the leg from where it stands (turnTo), so
// the frame on screen never jumps: a slow reader sees every scene in turn, and a fast one sees the
// wash keep turning toward the newest scene and gather only where they stop. Each scene's
// dispersion is recorded once over one shared footprint (footprint()), which is what lets any two
// mix. Until y's recording is whole the leg waits in x's wash.
// The pace of a leg is the page's: the picture is as far through its leg as the page is through its
// way to the scene, so a slow scroll is a slow change and a flick a quick one that lands with the copy.
// It never moves faster than a leg in LEG_FAST seconds, so a dissolve is always seen, nor slower than
// one in LEG_SLOW, so a page that has stopped short still finishes. Where the page stood when the leg
// last set off toward its present end is leg.track.
const LEG_FAST = .8, LEG_SLOW = 2.2;
const PUBLISH_MS = 1200;
const CLOSE_SIDE = { dose: CLOSE_DOSE, rinse: 0, look: { ...INK, lift: INK.lift * CLOSE_LIFT } };
let leg = null, chasing = null, foot = null, filmPrint = null, deployOut = null;
// The Publish control between scenes 3 and 4 is no ink: the real control is carried across (publishBridge)
// while both prints, with its ink taken out, wash around it. Leaving scene 4 the logos go as ink.
let bridging = null;
// A leg that turns toward the other of the two has its control in its ink already, so the carried
// one comes up over it (fadeIn) rather than appearing at once.
function startBridge(from, to, fadeIn = false) {
  if (bridging || reduce || from == null || Math.min(from, to) !== SHIPS || Math.max(from, to) !== DEPLOY || !sheets[SHIPS]) return;
  const prints = { [SHIPS]: sheets[SHIPS], [DEPLOY]: sheets[DEPLOY] || sheets[SHIPS] };
  const bridge = publishBridge(from, to, prints);
  if (!bridge) return;
  if (from === DEPLOY) { orbitSim?.stop(); orbitFrozen = true; prints[DEPLOY] = deployPrint(false); }
  bridging = { bridge, prints, progress: 0, last: null };
  if (fadeIn) document.getElementById('publish-bridge')?.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 240, easing: 'ease-out' });
}
const sideCache = new Map();   // print -> its scene side
function footprint() {
  if (foot?.gen === printGeneration) return foot.c;
  const c = document.createElement('canvas'); c.width = printW(); c.height = printH();
  // the ink lets go into water that fills the whole picture, not a sheet shaped like the prints
  const g = c.getContext('2d');
  g.fillStyle = '#000'; g.fillRect(0, 0, c.width, c.height);
  for (const side of sideCache.values()) sim.freeSide(side);
  sideCache.clear();
  foot = { gen: printGeneration, c };
  return c;
}
function sideFor(print) {
  if (!print) return null;
  const f = footprint();
  let side = sideCache.get(print);
  if (!side) {
    side = sim.sceneSide(print, f, print === deployOut ? CLOSE_SIDE : { look: INK });
    sideCache.set(print, side);
    for (const [k, old] of sideCache) {
      if (sideCache.size <= (mobileLayout() ? 2 : 3)) break;   // a leg needs its two ends; desktop keeps one more for a turn back
      if (old === leg?.x.side || old === leg?.y?.side || old === side) continue;
      sim.freeSide(old); sideCache.delete(k);
    }
  }
  return side;
}
// Scene 4 leaves as the page shows it, logos and all, frozen where they stand; the close comes
// back to that same print. Scene 5 is the film's.
function printFor(scene, leaving) {
  if (bridging?.prints[scene]) return bridging.prints[scene];
  if (scene === SHARE) return filmPrint?.gen === printGeneration ? filmPrint.c : (filmPrint = { gen: printGeneration, c: closingPigmentPrint() }).c;
  if (scene === DEPLOY && (leaving || orbitFrozen)) {
    if (!deployOut) { orbitSim?.stop(); orbitFrozen = true; deployOut = deployPrint(); }
    return deployOut;
  }
  return sheets[scene];
}
const zoomOf = (scene) => (mobileLayout() && scene === DEPLOY ? 1.4 : 1);
const { legAt, turnAt } = MossWatercolor;
function aimAt(scene) {
  if (scene === SHARE) mountLoop();
  leg.y = { scene, side: sideFor(printFor(scene, false)) };
}
function startLeg() {
  const next = shown === SHIPS && target === SHARE ? DEPLOY : target;
  startBridge(shown, next);
  const from = shown, print = printFor(from, true);
  if (!print) return false;
  leg = { x: { scene: from, side: sideFor(print), zoom: zoomOf(from) }, y: null, p: 0, on: from };
  aimAt(next);
  scenes('morph');
  if (mobileLayout()) { stage.classList.add('mobile-handoff'); stage.style.setProperty('--wash-cover', '0'); }
  else stage.classList.add('morphing');
  return true;
}
// The leg turns to a scene that is neither of its ends, from where it stands.
function turnTo(scene) {
  const { p } = leg, turn = turnAt(p);
  if (turn.from === 'x') { startBridge(leg.x.scene, scene, true); aimAt(scene); return; }
  if (turn.from === 'y') {
    if (leg.x.side.baked) sim.freeSide(leg.x.side);
    leg.x = { ...leg.y, zoom: zoomOf(leg.y.scene) };
    leg.p = turn.p;
    startBridge(leg.x.scene, scene, true); aimAt(scene); return;
  }
  const { ux, uy, k } = legAt(p);
  const baked = sim.bake(leg.x.side, ux, leg.y.side, uy, k, p);
  if (leg.x.side.baked) sim.freeSide(leg.x.side);
  leg.x = { scene: null, side: baked, zoom: leg.x.zoom + (zoomOf(leg.y.scene) - leg.x.zoom) * k, share: xf };
  leg.p = turn.p;
  aimAt(scene);
}
// A print the leg needs and nobody has taken is taken now, under the wash: the leg is waiting in it.
async function takeUnderCover(scene) {
  if (chasing != null || retaking) return;
  chasing = scene; retaking = true;
  try {
    sceneClasses(scene);
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    const c = await capture(scene);
    setSheet(scene, c);
  } catch (e) {
    console.warn('print under the wash failed; cutting:', e.message);
    if (leg?.y.scene === scene) cutTo(target);
  }
  finally { retaking = false; chasing = null; }
}
let s3Taken = false;
function takeScene3() {
  retaking = true;
  for (const id of S3_ORDER) stopCard(id);
  capture(SHIPS).then((c) => setSheet(SHIPS, c), (e) => console.warn('scene 3 outgoing print:', e.message))
    .finally(() => { retaking = false; s3Taken = true; });
}
function dropLeg() {
  bridging?.bridge.remove();
  bridging = null;
  if (leg?.x.side.baked) sim.freeSide(leg.x.side);
  leg = null;
}
// Where every change ends, washed or cut: the scene stands, the close's frozen composition is let go,
// and a print rectangle held back while the leg ran is applied.
function standOn(scene) {
  shown = scene;
  if (scene === SHARE) standAtTerminalClose();
  else {
    still(scene); setCross(0);
    if (orbitFrozen) releaseClose(scene === DEPLOY);
    if (scene === DEPLOY && !orbitSim) startOrbit();   // frozen before they ever ran, there was none to resume
    deployOut = null;
    if (scene === SHIPS) { sketchVisible(true); videoActive(true); }
  }
  flushPrintRect();
}
function cutTo(scene) {
  if (scene !== SHARE && !reduce) dissolveFrom(sheets[shown]);
  dropLeg(); standOn(scene);
}
function arrive(scene) { dropLeg(); standOn(scene); }
function chaseFrame(now, dt) {
  if (!booted || document.documentElement.dataset.static) return;
  if (!leg) {
    if (target === shown || retaking) return;
    // cards the reader has moved are printed where they were left before the wash takes them
    if (shown === SHIPS && s3Touched && washing() && !s3Taken) { takeScene3(); return; }
    s3Taken = false;
    if (!washing() || !startLeg()) { cutTo(target); return; }
  }
  if (!washing()) { cutTo(target); return; }
  // Finish carrying Publish even if a flick has already reached the film.
  if (!bridging && target !== leg.y.scene && target !== leg.x.scene) turnTo(target);
  if (!leg.y.side) {
    leg.y.side = sideFor(printFor(leg.y.scene, false));
    if (!leg.y.side && leg.p >= PLAY_OUT - 1e-3) takeUnderCover(leg.y.scene);
  }
  const unrecorded = [leg.x.side, leg.y.side].find((s) => s && !s.baked && !sim.sideRecorded(s));
  if (unrecorded) sim.recordSide(unrecorded, STEPS_PER_FRAME);
  const back = bridging
    ? (leg.x.scene === SHIPS ? target <= SHIPS : target >= DEPLOY)
    : target === leg.x.scene;
  let goal = back ? 0 : 1;
  if (!back && !(leg.y.side && sim.sideRecorded(leg.y.side))) goal = Math.min(goal, PLAY_OUT);
  // on a phone the copy crosses the picture, and while any of it is over the picture the picture holds in
  // the wash: the scene it heads for gathers only once the copy has left (the close fades in under its copy)
  const heading = back ? leg.x.scene : leg.y.scene;
  if (mobileLayout() && heading !== SHARE && copyOverPicture(heading)) goal = back ? Math.max(goal, PLAY_OUT) : Math.min(goal, PLAY_IN);
  if (bridging) {
    // The wash can wait for a print or phone text. The button follows its own clock.
    const elapsed = now - (bridging.last ?? now);
    bridging.last = now;
    bridging.progress = toward(bridging.progress, back ? 0 : 1, elapsed / PUBLISH_MS);
    bridging.bridge.draw(T_TOTAL * bridging.progress);
    leg.p = toward(leg.p, back ? Math.max(goal, bridging.progress) : Math.min(goal, bridging.progress), dt / LEG_FAST);
  } else {
    // where the page puts the picture: as far from goal as the page still is from the scene it heads for
    const at = mobileLayout() ? progressAt() : restProgress(), heads = back ? leg.x.scene : leg.y.scene;
    if (!leg.track || leg.track.heads !== heads) leg.track = { p: leg.p, at, heads };
    const left = clamp01(Math.abs(heads - at) / Math.max(1e-3, Math.abs(heads - leg.track.at)));
    const paced = goal + (leg.track.p - goal) * left, need = Math.max(0, Math.abs(goal - leg.p) - Math.abs(goal - paced));
    // slower within a few percent of either end, where the wash's look comes up over the plain print
    const ease = .3 + .7 * smooth(0, .1, Math.min(leg.p, 1 - leg.p));
    leg.p = toward(leg.p, goal, Math.min(dt / LEG_FAST, Math.max(dt / LEG_SLOW, need)) * ease);
  }
  const { p } = leg, { ux, uy, k } = legAt(p);
  sim.playSides(leg.x.side, ux, leg.y.side, uy, k, p);
  // the live stage under the canvas: the end the leg is nearer, or the scene a print is being taken of
  const stand = chasing ?? (p >= .5 || leg.x.scene == null ? leg.y.scene : leg.x.scene);
  if (stand !== leg.on && stand !== SHARE) { sceneClasses(stand); leg.on = stand; }
  // the film comes up as scene 5 gathers and goes as it dissolves, over the close's last 55% as before
  const film = (leg.x.scene === SHARE ? crossAt(1 - p) : (leg.x.share ?? 0) * (1 - k)) + (leg.y.scene === SHARE ? crossAt(p) : 0);
  setCross(xf + (film - xf) * Math.min(1, dt / .15));
  // the window grounds of the scene shown fade as its sheet wets, on a phone too, where the live stage
  // under the falling cover would otherwise show the last scene's window frame
  const dry = k <= 0 ? 1 - ux : k >= 1 ? 1 - uy : 0, gx = GROUND[leg.x.scene ?? leg.y.scene], gy = GROUND[leg.y.scene];
  ground((gx[0] + (gy[0] - gx[0]) * k) * dry, (gx[1] + (gy[1] - gx[1]) * k) * dry);
  if (mobileLayout()) {
    stage.style.setProperty('--wash-cover', Math.min(smooth(0, .1, p), 1 - smooth(.9, 1, p)).toFixed(3));
    const z = leg.x.zoom + (zoomOf(leg.y.scene) - leg.x.zoom) * k;
    cell.style.transform = `scale(${SCALE}) translate(${(1 - z) * GEOM.cellW / 2}px, ${(1 - z) * GEOM.cellH / 2}px) scale(${z})`;
  }
  if (p >= 1 && !back) arrive(leg.y.scene);
  else if (p <= 0 && back) arrive(leg.x.scene);
}
(function watchScroll(now = performance.now()) {
  if (document.documentElement.dataset.static) return;
  updateOpening();
  drivePicture(now);
  requestAnimationFrame(watchScroll);
})();

// ── Scene 1: a poem being written ─────────────────────────────────────────
// Each scene change is a generation; a loop runs while its own generation is
// current, so a return to the same scene starts a fresh loop and the old one
// falls out at its next wait.
let gen = 0;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// ── Scene 2: the Publish cue ───────────────────────────────────────────────
// While the demo still invites a first publish (the shell's own
// moss-landing-scene2 class: a preview, a fine pointer, not yet published),
// one hairline ring at a time leaves its Publish button and spreads to the
// page's far corner, fading as it slows; the next leaves CUE_REST after it has
// gone. The rings are the page's, not the demo's, so they reach past the
// preview window. They are drawn on one canvas that stays in the layer tree
// for the whole ring: a ring as an element was a compositor layer of its own,
// re-rasterized at a new size every frame, and that churn made the preview's
// shadow and the Publish pill flicker beside it. A ring leaves only while
// scene 2 stands still; one already out runs its course.
const CUE_MS = 3000, CUE_REST = 600, CUE_PEAK = .32, CUE_FROM = 14;
const cueCanvas = document.getElementById('publish-cue'), cueDraw = cueCanvas.getContext('2d');
const cueInviting = () => !reduce && !mobileLayout() && shown === 1 && !running() && !!shFrame.contentDocument?.body?.classList.contains('moss-landing-scene2');
let cueRings = [];   // when and where each ring left, for the harness
async function cueRing() {
  const button = shFrame.contentDocument?.querySelector('.moss-publish-button'), frame = shFrame.getBoundingClientRect();
  if (!button || !frame.width) return;
  const b = button.getBoundingClientRect(), k = frame.width / shFrame.offsetWidth;   // the frame is drawn at the stage's scale
  const x = frame.left + (b.left + b.width / 2) * k, y = frame.top + (b.top + b.height / 2) * k;
  const w = innerWidth, h = innerHeight, dpr = devicePixelRatio || 1, reach = Math.hypot(Math.max(x, w - x), Math.max(y, h - y));
  // resizing a canvas reallocates it, so only when the viewport has changed
  if (cueCanvas.width !== Math.round(w * dpr) || cueCanvas.height !== Math.round(h * dpr)) { cueCanvas.width = Math.round(w * dpr); cueCanvas.height = Math.round(h * dpr); }
  cueDraw.setTransform(dpr, 0, 0, dpr, 0, 0);
  cueDraw.strokeStyle = getComputedStyle(cueCanvas).color; cueDraw.lineWidth = 1;
  cueRings.push({ t: performance.now(), x, y }); cueRings = cueRings.slice(-8);
  cueCanvas.hidden = false;
  const t0 = performance.now();
  await new Promise((done) => requestAnimationFrame(function step(now) {
    const p = clamp01((now - t0) / CUE_MS);   // a frame's time can lie before t0
    cueDraw.clearRect(0, 0, w, h);
    // a resized window has moved the button and stretched the canvas: the next ring is measured afresh
    if (p >= 1 || innerWidth !== w || innerHeight !== h || (devicePixelRatio || 1) !== dpr) return done();
    cueDraw.globalAlpha = CUE_PEAK * (1 - p);
    cueDraw.beginPath(); cueDraw.arc(x, y, CUE_FROM + (reach - CUE_FROM) * (1 - (1 - p) ** 2), 0, Math.PI * 2); cueDraw.stroke();
    requestAnimationFrame(step);
  }));
  cueCanvas.hidden = true;
}
(async function publishCue() {
  for (;;) {
    if (cueInviting()) await cueRing();
    await wait(CUE_REST);
  }
})();
async function writeLoop(afterWash) {
  if (reduce) { ed.setDoc(FINAL); return; }
  const g = gen;
  if (afterWash) await new Promise((r) => setTimeout(r, 1800));   // the poem the wash returned stays to be read
  while (gen === g) {
    editorPlayback(true);
    ed.setDoc(SEED);
    if (!mobileLayout() && (document.activeElement === document.body || document.activeElement === edFrame)) {
      demoInUse = false;   // the page's focus, so the keys are the page's again
      // WebKit scrolls the parent document to reveal a focused control inside an
      // offscreen iframe; the frame itself is focused first without scrolling, so
      // the caret never moves the page (nor puts back a scroll the reader made).
      edFrame.focus({ preventScroll: true }); ed.focus();
    }
    await new Promise((r) => setTimeout(r, 700));
    if (gen !== g) break;
    const done = await ed.type(TYPED, { seed: 11, median: window.__LANG === 'zh' ? 95 : 18, slipAt: 47, pauses: 0.3 });
    const placed = done && await ed.type('\n\n', { seed: 11, median: 60, pauses: 0.5 }) && await ed.embed(PICTURE.query, { seed: 11, median: 110 });
    editorPlayback(false);
    if (!placed) break;
    await new Promise((r) => setTimeout(r, 2600));   // the poet reads it back
  }
}

// ── Scene 2: the site keeps up ────────────────────────────────────────────
// The hairline breathes: each breath is one rebuild, slow inhale to full,
// then the dissolve. Each breath lands one more change on the publish ring,
// which grows into it: an edit, a new page, more edits, a stylesheet change
// that restyles every page (the outer orbit), a deletion. Then the author
// publishes, the ring clears, and the afternoon starts over.
const EVENTS = [
  { edited: 1 },
  { edited: 1, added: 1 },
  { edited: 2, added: 1 },
  { edited: 2, added: 2 },
  { edited: 3, added: 2, restyled: 14 },
  { edited: 4, added: 2, deleted: 1, restyled: 14 },
  { edited: 5, added: 3, deleted: 1, restyled: 14 },
];
async function liveLoop() {
  const g = gen;
  while (gen === g) {
    sh.setPending({});
    await wait(900);
    for (const ev of EVENTS) {
      if (gen !== g) break;
      const breathed = await sh.breathe(2200, 700);
      if (!breathed || gen !== g) break;
      await sh.growTo(ev, 700);
    }
    if (gen !== g) break;
    await wait(1200);
    sh.publishFlash(); await wait(2200);
  }
}

// Scene 3 keeps genuine app chrome above the artifacts and website paper
// around a fixed article. Only the three artifacts change position.
const NB_SRC = 'home/scene3/notebook/breed/mandelbrot-live.html';
const S3_ARTICLE = landingDE ? '/home/scene3/de/' : '/home/scene3/article/';
const S3_VIDEO = '/home/scene3/movie/pool/clips/general-railroad-ties.mp4';
const CARDS = {
  sk: { docked: false, el: $('sib-sk'), label: 'the algorithmic artwork — drag anywhere' },
  nb: { docked: false, el: $('sib-nb'), label: 'the notebook, an IPython zoom — drag to move' },
  video: { el: $('s3-video'), label: 'the video itself — drag to move', docked: true },
};
// Warm the local documents only as Scene 3 approaches.
function warmScene3Media() {
  // watchScroll's own first tick runs synchronously, before the Promise.all
  // below has assigned `vd` — reachable when a reload restores scrollY past
  // scene 1, same as the TDZ case this shares a comment with. Bail without
  // marking it warmed: the very next tick, a real animation frame away, runs
  // after that Promise has settled and retries for real.
  if (s3MediaWarmed || !vd) return;
  s3MediaWarmed = true;
  $('sk').src = $('sk').dataset.src;
  $('nb').src = NB_SRC;
  vd.setPreview(S3_ARTICLE);
  $('s3-video-el').poster = $('s3-video-el').dataset.poster;
  $('s3-video-el').src = S3_VIDEO;
}
// The detached video and the copy inside the assembled preview share playback
// state: only Scene 3 runs them, and reduced motion starts both paused.
function videoActive(on) {
  let nestedVideo = null;
  try { nestedVideo = vdFrame.contentDocument.getElementById('moss-preview-iframe').contentDocument.querySelector('video'); } catch (e) {}
  for (const media of [nestedVideo, $('s3-video-el')]) {
    if (!media) continue;
    if (on && !document.hidden && !reduce) media.play().catch(() => {}); else media.pause();
  }
}
document.addEventListener('visibilitychange', () => {
  syncLoop();
  videoActive(shown === SHIPS);
  sketchVisible(!document.hidden && shown === SHIPS);
});

// Measure docking inside the real preview; the window remains a single layer.
function layoutScene3Layers() {
  try {
    const shellDoc = vdFrame.contentDocument;
    const nested = shellDoc.getElementById('moss-preview-iframe');
    if (!nested || !nested.contentDocument) return false;
    const sourceVideo = nested.contentDocument && nested.contentDocument.querySelector('video');
    if (!sourceVideo) return false;
    const nr = nested.getBoundingClientRect(), vr = sourceVideo.getBoundingClientRect();
    s3Paper = { x: box.offsetLeft + nr.left, y: box.offsetTop + nr.top, w: nr.width, h: nr.height };
    s3Slot = { x: s3Paper.x + vr.left, y: s3Paper.y + vr.top, w: vr.width, h: vr.height };
    CARDS.video.height = CARDS.video.width * vr.height / vr.width;
    for (const id of S3_ORDER) {
      const c = CARDS[id];
      if (c.pose && c.docked && s3Drag?.id !== id) { stopCard(id); c.pose = dockPose(id); paintCard(id); }
    }
    // The shell and article remain one intact preview. Only its original
    // media is hidden: the movable artifacts paint above the whole window.
    const article = nested.contentDocument;
    let hide = article.getElementById('s3-hide-video');
    if (!hide) {
      hide = article.createElement('style'); hide.id = 's3-hide-video';
      hide.textContent = '.moss-ambient-video{visibility:hidden!important}';
      article.head.appendChild(hide);
    }
    nested.style.visibility = '';
    stage.classList.add('s3-ready');
    return true;
  } catch (e) { return false; }
}
function showAssembledPreview() {
  stage.classList.remove('s3-ready');
  try { const d = vdFrame.contentDocument; d.documentElement.classList.remove('s3-aperture'); d.getElementById('moss-preview-iframe').style.visibility = ''; } catch (e) {}
}
function armScene3Layers() {
  let tries = 0;
  const attempt = () => {
    if (shown !== SHIPS || layoutScene3Layers() || tries++ > 120) return;
    requestAnimationFrame(attempt);
  };
  attempt();
}
// The sketch's own canvas already pauses when its IntersectionObserver says
// its canvas is out of view (home/scene3/sketch/native.html?id=processing-03) — which never fires
// on its own here, since the canvas fills its iframe's whole viewport
// whatever the parent page is doing. This is the signal that observer is
// missing: whether scene 3 itself, the one place the sketch is ever drawn,
// is actually the scene on screen.
// Whether the page wants scene 3's sketch and notebook running. A capture
// wakes them for its own two frames without changing this, then puts back
// whatever it is by then: a retake while the reader stands in scene 3 used to
// leave both asleep from the first retake on.
let sketchOn = false;
function sketchVisible(on) { sketchOn = on; tellArtifacts(on); }
function tellArtifacts(on) {
  for (const id of ['sk', 'nb']) {
    const w = $(id).contentWindow;
    try { w && w.postMessage({ type: 'moss-visible', visible: on && !document.hidden }, location.origin); } catch (e) {}
  }
}

// ── Scene 3: one pose per artifact, in the scaled cell's coordinates ────
// Scaling the complete artifact preserves the harvested UI's proportions.
Object.assign(CARDS.nb, { width: 520, height: 520 * 560 / 670 });
Object.assign(CARDS.sk, { width: 440, height: 440 });
Object.assign(CARDS.video, { width: 520, height: 390 });
let s3Drag = null, s3HardStop = true, s3Touched = false;
let s3Paper = { x: 120, y: 78, w: 540, h: 512 };
let s3Slot = { x: 180, y: 290, w: 380, h: 285 };
let s3Stack = ['video'], s3Initialized = false;
const s3Jitter = [Math.random() - .5, Math.random() - .5, Math.random() - .5, Math.random() - .5];
const cardId = el => S3_ORDER.find(id => CARDS[id].el === el);
const localPoint = e => { const r = cell.getBoundingClientRect(); return { x: (e.clientX - r.left) / SCALE, y: (e.clientY - r.top) / SCALE }; };
const inPreview = p => p.x >= s3Paper.x + 16 && p.x <= s3Paper.x + s3Paper.w - 16 && p.y >= s3Paper.y + 64 && p.y <= s3Paper.y + s3Paper.h - 12;
function dockPose(id) {
  const c = CARDS[id], scale = s3Slot.w / c.width;
  return { x: s3Slot.x, y: s3Slot.y, s: scale };
}
function cardDepths() {
  for (const id of S3_ORDER) {
    const c = CARDS[id], focused = s3Drag?.id === id || c.el.matches(':focus-visible');
    // Outside creations sit behind the preview window. A held or focused card
    // rises above it, while docked cards use the same stack order as the paper.
    c.el.style.zIndex = String(focused ? 20 : c.docked ? 12 + Math.max(0, s3Stack.indexOf(id)) : 1 + S3_ORDER.indexOf(id));
    c.el.dataset.placement = c.docked ? 'preview' : 'outside';
  }
}
function paintCard(id) {
  const c = CARDS[id], p = c.pose;
  c.el.style.left = c.el.style.top = '0px';
  c.el.style.width = c.width + 'px'; c.el.style.height = c.height + 'px';
  c.el.style.transform = `translate(${p.x.toFixed(2)}px,${p.y.toFixed(2)}px) scale(${p.s.toFixed(5)})`;
  if (c.docked && !s3Drag) {
    const left = Math.max(0, (s3Paper.x - p.x) / p.s), top = Math.max(0, (s3Paper.y - p.y) / p.s);
    const right = Math.max(0, (p.x + c.width * p.s - s3Paper.x - s3Paper.w) / p.s);
    const bottom = Math.max(0, (p.y + c.height * p.s - s3Paper.y - s3Paper.h) / p.s);
    c.el.style.clipPath = `inset(${top}px ${right}px ${bottom}px ${left}px round 3px)`;
  } else c.el.style.clipPath = '';
}
function stopCard(id) { cancelAnimationFrame(CARDS[id].raf); CARDS[id].raf = 0; }
function settleCard(id, target) {
  const c = CARDS[id]; stopCard(id);
  if (reduce) { c.pose = { ...target }; paintCard(id); return; }
  const v = { x: 0, y: 0, s: 0 }; let last = performance.now();
  const frame = now => {
    c.raf = 0; if (s3HardStop || s3Drag?.id === id) return;
    const dt = Math.min(.05, (now - last) / 1000); last = now;
    for (const key of ['x', 'y', 's']) { let d; [d, v[key]] = springStep(c.pose[key] - target[key], v[key], dt, CARD_K); c.pose[key] = target[key] + d; }
    const done = Math.abs(c.pose.x - target.x) < .2 && Math.abs(c.pose.y - target.y) < .2 && Math.abs(c.pose.s - target.s) < .0005;
    if (done) c.pose = { ...target };
    paintCard(id); if (!done) c.raf = requestAnimationFrame(frame);
  };
  c.raf = requestAnimationFrame(frame);
}
function updateDrag(now) {
  const d = s3Drag; if (!d || s3HardStop) return;
  const c = CARDS[d.id], dt = Math.min(.05, Math.max(0, (now - d.last) / 1000)); d.last = now;
  const targetScale = d.inside ? dockPose(d.id).s : 1;
  let delta; [delta, d.vs] = springStep(c.pose.s - targetScale, d.vs, dt, 260);
  c.pose.s = reduce ? targetScale : targetScale + delta;
  c.pose.x = d.point.x - d.grab.x * c.pose.s; c.pose.y = d.point.y - d.grab.y * c.pose.s;
  paintCard(d.id); c.raf = requestAnimationFrame(updateDrag);
}
stage.addEventListener('pointerdown', e => {
  if (shown !== SHIPS || phase === 'morph' || s3Drag || e.button !== 0) return;
  const el = e.target.closest('[data-asset]'), id = el && cardId(el); if (!id) return;
  const c = CARDS[id], point = localPoint(e); stopCard(id); s3Touched = true;
  s3Drag = { id, el, point, inside: inPreview(point), grab: { x: (point.x - c.pose.x) / c.pose.s, y: (point.y - c.pose.y) / c.pose.s }, origin: { ...c.pose }, wasDocked: c.docked, last: performance.now(), vs: 0, pointerId: e.pointerId };
  el.classList.add('s3-drag'); el.focus({ preventScroll: true }); cardDepths();
  el.setPointerCapture(e.pointerId); e.preventDefault(); c.raf = requestAnimationFrame(updateDrag);
});
stage.addEventListener('pointermove', e => {
  if (!s3Drag) return;
  s3Drag.point = localPoint(e); s3Drag.inside = inPreview(s3Drag.point);
});
function endDrag(cancelled = false) {
  if (!s3Drag) return;
  const d = s3Drag, c = CARDS[d.id]; stopCard(d.id); s3Drag = null;
  d.el.classList.remove('s3-drag'); d.el.blur();
  if (d.el.hasPointerCapture(d.pointerId)) d.el.releasePointerCapture(d.pointerId);
  c.docked = cancelled ? d.wasDocked : d.inside;
  s3Stack = s3Stack.filter(id => id !== d.id); if (c.docked) s3Stack.push(d.id);
  let target;
  if (cancelled) target = d.origin;
  else if (c.docked) target = dockPose(d.id);
  else { target = { x: d.point.x - d.grab.x, y: d.point.y - d.grab.y, s: 1 }; c.outside = { ...target }; }
  cardDepths(); settleCard(d.id, target);
  if (target.x < printRect.x || target.y < printRect.y || target.x + c.width * target.s > printRect.x + printRect.w || target.y + c.height * target.s > printRect.y + printRect.h) {
    printExpanded = true; setPrintRect(currentPrintRect()); warmSoon(0);
  }
}
stage.addEventListener('pointerup', e => { if (s3Drag) { s3Drag.point = localPoint(e); s3Drag.inside = inPreview(s3Drag.point); endDrag(); } });
stage.addEventListener('pointercancel', () => endDrag(true));
stage.addEventListener('lostpointercapture', () => endDrag(true));
stage.addEventListener('keydown', e => {
  if (shown !== SHIPS) return;
  if (e.key === 'Escape' && s3Drag) { e.preventDefault(); endDrag(true); return; }
  if (!['Enter', ' '].includes(e.key) || s3Drag) return;
  const id = cardId(e.target.closest('[data-asset]')); if (!id) return;
  e.preventDefault(); s3Touched = true;
  const c = CARDS[id]; c.docked = !c.docked;
  s3Stack = s3Stack.filter(key => key !== id); if (c.docked) s3Stack.push(id);
  cardDepths(); settleCard(id, c.docked ? dockPose(id) : c.outside);
});
stage.addEventListener('focusin', () => { if (shown === SHIPS) cardDepths(); });
stage.addEventListener('focusout', () => { if (shown === SHIPS) requestAnimationFrame(cardDepths); });
function placeScene3Artifacts() {
  const r = cell.getBoundingClientRect(), left = Math.max(-260, (16 - r.left) / SCALE);
  const homes = { nb: { x: left + 8 + s3Jitter[0] * 20, y: -4 + s3Jitter[1] * 16, s: 1 }, sk: { x: left + 42 + s3Jitter[2] * 28, y: 305 + s3Jitter[3] * 20, s: 1 }, video: { x: left + 20, y: 185, s: 1 } };
  for (const id of S3_ORDER) { const c = CARDS[id]; c.outside = homes[id]; c.pose = c.docked ? dockPose(id) : { ...c.outside }; paintCard(id); }
}
addEventListener('resize', () => {
  if (shown !== SHIPS) return;
  layoutScene3Layers(); if (!s3Touched && !s3Drag) placeScene3Artifacts();
});
for (const id of ['nb', 'sk']) $(id).addEventListener('load', () => sketchVisible(shown === SHIPS));
function enterScene3() {
  s3HardStop = false; warmScene3Media();
  for (const id of S3_ORDER) {
    const c = CARDS[id]; c.el.tabIndex = 0;
    c.el.setAttribute('role', 'button'); c.el.setAttribute('aria-label', c.label + '; Enter moves it into or out of the article');
    c.el.setAttribute('aria-keyshortcuts', 'Enter Space');
  }
  if (!s3Initialized) { placeScene3Artifacts(); s3Initialized = true; }
  cardDepths(); armScene3Layers(); sketchVisible(true); videoActive(true);
}
function leaveScene3() {
  if (s3Drag) endDrag(true); s3HardStop = true;
  for (const id of S3_ORDER) {
    const el = CARDS[id].el; stopCard(id);
    el.tabIndex = -1; el.removeAttribute('role'); el.removeAttribute('aria-label'); el.removeAttribute('aria-keyshortcuts');
  }
  showAssembledPreview(); videoActive(false); sketchVisible(false);
}
window.__s3 = () => ({ dragging: !!s3Drag, draggingId: s3Drag?.id, paper: { ...s3Paper }, slot: { ...s3Slot }, stack: [...s3Stack], cards: Object.fromEntries(S3_ORDER.map(id => { const c = CARDS[id]; return [id, { ...c.pose, width: c.width, height: c.height, docked: c.docked, z: +c.el.style.zIndex, animating: !!c.raf }]; })) });

function scenes(next) {
  if (!ed || !sh || !vd) return;
  if (next === phase) return;
  const from = phase; phase = next; gen++;
  if (from === 'write') { ed.stop(); ed.setDoc(FINAL); ed.blur(); }   // the poem is finished; the brush arrives
  if (next !== 'write') editorPlayback(false);
  if (next !== 'live') { sh.hold(); sh.setPending({}); }
  if (from === 'ships' && next !== 'ships') leaveScene3();
  setFan(next === 'deploy');
  if (next === 'write') writeLoop(from === 'morph');
  else if (next === 'live') liveLoop();
  else if (next === 'ships') enterScene3();
}

// For the harness.
window.__still = (scene) => {
  shown = target = scene; still(scene);   // the tick fills whatever print this leaves missing
  // A real arrival always runs onScroll (which triggers warmScene3Media)
  // before still() ever does — this bypasses that, so it stands in.
  if (scene >= SHIPS - 1 && scene <= SHIPS + 1) warmScene3Media();
};
window.__probe = (x, y) => sim.probe(x, y);
window.__target = (t) => { target = t; };   // the harness can turn a wash around
window.__onHand = sheets;
window.__restY = restY;   // the rests' own geometry, so a rest check reads it rather than keeping a second copy
window.__plateBounds = plateBounds;   // the region a scattered/dragged plate must stay inside, the same formula the drag clamp and the initial scatter both read
window.__state = () => ({ shown, target, leg: leg && { x: leg.x.scene, y: leg.y.scene, p: +leg.p.toFixed(3), recorded: !!(leg.y.side && sim.sideRecorded(leg.y.side)) }, running: running(), phase, dissolves: dissolvesRun, fanned: stage.classList.contains('fanned'), xf: +xf.toFixed(3), loop: !loopMounted ? 'unmounted' : loopVid.error ? 'error' : loopVid.paused ? 'paused' : 'playing', captureMs, progress: +(mobileLayout() ? progressAt() : restProgress()).toFixed(3), primed: primed(), sim: !!sim, ready: !!(ed && sh) && primed() });
// window.__s3 is defined with the rest of scene 3's own script, above.
// How the print pipeline is doing: captures started, how many are drawing now,
// the most that ever drew at once, and how old the print on hand is.
window.__prints = () => ({ captures, inFlight, peakInFlight, shownSeq, shownAge: shownAt ? Math.round(performance.now() - shownAt) : null, captureMs, maxPrintImgBytes });

// The limit is for a demo that never comes: on a slow phone line one can take half a minute.
const when = (frame, key) => new Promise((resolve, reject) => {
  const deadline = setTimeout(() => { clearInterval(poll); reject(new Error(`Demo ${frame.id} did not initialize`)); }, 60000);
  const poll = setInterval(() => {
    const api = frame.contentWindow?.[key];
    if (api) { clearInterval(poll); clearTimeout(deadline); resolve(api); }
  }, 50);
});
async function ready() {
  // Images and creative artifacts share one complete printable domain before
  // any scene is captured, including untouched initial arrangements.
  placeScene3Artifacts(); s3Initialized = true;
  printExpanded = true; setPrintRect(currentPrintRect());
  // a print that never arrives must not hold the page shut: with none, the
  // scenes cut, which is the path reduced motion already takes
  if (washing() && needed(shown).length) { try { setSheet(shown, await capture(shown)); await takeOthers(mobileLayout() ? neighbours(shown) : washable.filter((scene) => scene !== shown)); } catch (e) { printable = false; console.warn('no prints:', e.message); } }
  booted = true;
  onScroll(0); still(shown);
  document.documentElement.dataset.ready = '1';
}
// Every frame must be there before the first prints are taken: a print of a
// scene whose document has not loaded is a blank sheet.
Promise.all([when(edFrame, '__editor'), when(shFrame, '__shell'), when(vdFrame, '__shell')])
  .then(([e, s, v]) => {
    ed = e; sh = s; vd = v;
    for (const frame of [edFrame, shFrame, vdFrame]) {
      frame.contentWindow.addEventListener('pointerdown', () => { demoInUse = true; }, true);
      frame.contentWindow.addEventListener('keydown', (event) => sceneKey(event, true), true);
    }
    // The control scene 4 is left holding is a live one, in both the scenes
    // that show it — set once, so a print taken in scene 3 and the control the
    // wash cures onto in scene 4 are the same control in the same state. Files
    // to upload and no classified change set: the pill is ink and awake, and
    // the composition ring stays clear, so the only colour in the scene is ink.
    vd.setPending({ flatUpload: 1 });
    measurePub();
    return ready();
  }).catch(error => {
    console.warn('Showing the readable landing page:', error.message);
    document.documentElement.dataset.static = '1';
    page.inert = false; five.inert = false;
  });
