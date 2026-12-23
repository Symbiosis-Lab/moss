// Harness: CURRENT subgrid model (BEFORE) vs PROPOSED fixed-indent model
// (AFTER), rendering one overflowing scene. See README.md.
//
// The point: measure whether breadcrumb-seg[d] and tree-row[d] land at the
// SAME x (the "spine" invariant), and whether the breadcrumb hairline spans
// the full panel width. Run in BOTH Chromium and WebKit (Tauri = WKWebView)
// via Playwright to discriminate a content-track flaw (fails everywhere) from
// a WebKit subgrid bug (fails only in WebKit).

// ── mirrored from the former app/editor/file-tree.ts, now split into
// ── app/editor/tree/ ───────────────
const SEG = (d) => 2 * d + 1;
const MAX_GRID_COLUMNS = 20;
const CHEV_SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6"/></svg>';

function computeGridTemplate(depth) {
  return Array.from({ length: MAX_GRID_COLUMNS }, (_, i) => {
    if (i % 2 === 0) {
      const d = i / 2;
      if (d < depth) {
        const floor = d === depth - 1 ? 'var(--bc-floor-current)' : 'var(--bc-floor-ancestor)';
        return `minmax(${floor}, max-content)`;
      }
    }
    return 'minmax(0, max-content)';
  }).join(' ');
}
function mkSeg(name, isFolder, ...classes) {
  const el = document.createElement('div');
  el.className = ['seg', ...(isFolder ? [] : ['leaf']), ...classes.filter(Boolean)].join(' ');
  const icon = document.createElement('span');
  icon.className = isFolder ? 'chev' : 'dot';
  if (isFolder) icon.innerHTML = CHEV_SVG;
  el.appendChild(icon);
  const text = document.createElement('span');
  text.className = 'seg-name';
  text.textContent = name;
  el.appendChild(text);
  return el;
}
function place(el, col, row, spanToEnd = true) {
  el.style.gridColumn = spanToEnd ? `${col} / -1` : String(col);
  el.style.gridRow = String(row);
  return el;
}

// ── Scene: pine-garden, Seeds expanded ───────
// Breadcrumb (active path). Index = depth. Last = current (bc-current).
const BREADCRUMB = [
  { name: 'pine-garden', folder: true },   // depth 0  (project root, '')
  { name: 'beds',       folder: true },   // depth 1  (current) — the current folder
];
// Tree rows actually visible, with their depth. Root children = depth 1
// (siblings of breadcrumb[1]); Seeds' children = depth 2.
const ROWS = [
  { name: 'Seed Swap', depth: 1, folder: false },
  { name: 'Gardeners', depth: 1, folder: false },
  { name: 'Almanacs', depth: 1, folder: false },
  { name: 'Compost', depth: 1, folder: false },
  { name: 'Seeds', depth: 1, folder: true, open: true },
  { name: 'Seeds', depth: 2, folder: false },
  { name: 'Forty Garden Plots — Shade & Soil Moisture', depth: 2, folder: false },
  { name: 'garden-shade-map-app', depth: 2, folder: true },
  { name: 'assets', depth: 1, folder: true },
  { name: 'Weather', depth: 1, folder: true },
  { name: 'garden-shade', depth: 1, folder: false },
  { name: 'style.css', depth: 1, folder: false },
];
// Pad with extra depth-1 siblings so .nav-body OVERFLOWS and shows a vertical
// scrollbar — the "drag down + expand" state. Subgrid + an overflow:auto scroll
// container is the WebKit-fragile case (csswg #6350, gridbugs #12/#55).
for (let i = 0; i < 24; i++) ROWS.push({ name: `extra-item-${i}`, depth: 1, folder: false });
const DEPTH = BREADCRUMB.length;

// ── BEFORE: current subgrid render ──────────────────────────────────────
function renderBefore(grid) {
  const strip = document.createElement('div');
  strip.className = 'nav-bc-strip';
  const body = document.createElement('div');
  body.className = 'nav-body';
  grid.append(strip, body);
  grid.style.gridTemplateColumns = computeGridTemplate(DEPTH);

  BREADCRUMB.forEach((c, i) => {
    const last = i === BREADCRUMB.length - 1;
    const el = mkSeg(c.name, c.folder, c.folder ? 'open' : '', 'bc', last ? 'bc-current' : '');
    strip.appendChild(place(el, SEG(i), 1, false));
  });
  let row = 2;
  for (const r of ROWS) {
    const el = mkSeg(r.name, r.folder, r.folder && r.open ? 'open' : '');
    body.appendChild(place(el, SEG(r.depth), row++, true));
  }
}

// ── AFTER: fixed-indent, decoupled breadcrumb ───────────────────────────
function mkIcon(isFolder) {
  const icon = document.createElement('span');
  icon.className = isFolder ? 'chev' : 'dot';
  if (isFolder) icon.innerHTML = CHEV_SVG;
  return icon;
}
function renderAfter(ft2) {
  const strip = document.createElement('div');
  strip.className = 'ft2-strip';
  const body = document.createElement('div');
  body.className = 'ft2-body';
  ft2.append(strip, body);

  BREADCRUMB.forEach((c, i) => {
    const last = i === BREADCRUMB.length - 1;
    const seg = document.createElement('div');
    seg.className = 'ft2-seg' + (last ? ' last' : '') + (c.folder ? ' open' : '');
    seg.appendChild(mkIcon(c.folder));
    const name = document.createElement('span');
    name.className = 'ft2-name'; name.textContent = c.name;
    seg.appendChild(name);
    strip.appendChild(seg);
  });
  for (const r of ROWS) {
    const rowEl = document.createElement('div');
    rowEl.className = 'ft2-row' + (r.folder && r.open ? ' open' : '');
    rowEl.style.setProperty('--depth', String(r.depth));
    rowEl.appendChild(mkIcon(r.folder));
    const name = document.createElement('span');
    name.className = 'ft2-name'; name.textContent = r.name;
    rowEl.appendChild(name);
    body.appendChild(rowEl);
  }
}

// ── Measurement ─────────────────────────────────────────────────────────
function chevX(el, editorLeft) {
  const a = el.querySelector('.chev, .dot');
  if (!a) return null;
  const r = a.getBoundingClientRect();
  return Math.round(((r.left + r.right) / 2 - editorLeft) * 10) / 10;
}
function measurePanel(editorId, kind) {
  const ed = document.getElementById(editorId);
  const edRect = ed.getBoundingClientRect();
  const surface = ed.querySelector('.nav-surface');
  const sRect = surface.getBoundingClientRect();
  const strip = ed.querySelector('.nav-bc-strip, .ft2-strip');
  const stripRect = strip.getBoundingClientRect();

  // breadcrumb seg chev x at each depth
  const segSel = kind === 'before' ? '.seg.bc' : '.ft2-seg';
  const segs = [...ed.querySelectorAll(segSel)];
  const bcX = segs.map((s, d) => ({ depth: d, x: chevX(s, edRect.left) }));

  // first tree row chev x at each depth
  const rowSel = kind === 'before' ? '.nav-body .seg' : '.ft2-body .ft2-row';
  const rows = [...ed.querySelectorAll(rowSel)];
  const treeXByDepth = {};
  for (const r of rows) {
    let depth;
    if (kind === 'before') depth = (parseInt(r.style.gridColumn, 10) - 1) / 2;
    else depth = parseInt(getComputedStyle(r).getPropertyValue('--depth'), 10);
    if (treeXByDepth[depth] === undefined) treeXByDepth[depth] = chevX(r, edRect.left);
  }

  const aligned = bcX.map(({ depth, x }) => {
    const t = treeXByDepth[depth];
    return { depth, bcChevX: x, treeChevX: t ?? null, deltaPx: t == null ? null : Math.round((x - t) * 10) / 10 };
  });

  // hairline (breadcrumb-bottom border) full-width check
  const hairlineRight = Math.round((stripRect.right - sRect.left) * 10) / 10;
  const panelInnerRight = Math.round((sRect.right - sRect.left) * 10) / 10;
  return {
    aligned,
    hairline: { stripRightPx: hairlineRight, panelRightPx: panelInnerRight, reachesEdge: Math.abs(hairlineRight - panelInnerRight) <= 1 },
  };
}

function run() {
  document.documentElement.style.setProperty('--moss-titlebar-height', '48px');
  renderBefore(document.getElementById('grid-before'));
  renderAfter(document.getElementById('grid-after'));
  requestAnimationFrame(() => requestAnimationFrame(() => {
    const before = measurePanel('ed-before', 'before');
    const after = measurePanel('ed-after', 'after');
    window.__measure = { before, after };
    const fmt = (m) => {
      const a = m.aligned.map(r => `d${r.depth}: bc=${r.bcChevX} tree=${r.treeChevX} Δ=${r.deltaPx}`).join('\n');
      return `${a}\nhairline right=${m.hairline.stripRightPx} panel=${m.hairline.panelRightPx} full=${m.hairline.reachesEdge}`;
    };
    document.getElementById('sub-before').textContent = fmt(before);
    document.getElementById('sub-after').textContent = fmt(after);
  }));
}
run();
