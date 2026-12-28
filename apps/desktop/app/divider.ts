import { onDividerPointer } from './platform/action-panel';
import { closeBrowserPanel, isBrowserChromeActive } from './action-panel-titlebar';
/**
 * Webview Divider Module
 *
 * Handles the draggable divider between action panel and preview webviews.
 * The divider allows users to resize the action panel width dynamically.
 *
 * Architecture (origin-driven continuous tile): while a
 * panel is open the preview webview is ALWAYS natively tiled — `set_divider_
 * position` (Rust) moves BOTH the editor panel AND the preview's origin to the
 * boundary every tick (the preview move is origin-only, so no IOSurface realloc
 * / blank). There is no Full-during-gesture mode, so the boundary never migrates
 * between the native origin and a CSS inset (that migration would cross a
 * non-atomic AppKit↔WebContent boundary and flash). The
 * shell pins `--action-panel-width: 0` while tiled and carries the boundary in
 * `--preview-width-inset` (a body inset; body has `contain: layout` so the
 * floating control pills / modals stay in the visible band). Other consumers
 * (divider hit-zone, bump-SVG anchor, nav-pill / modal centering) still derive
 * from these vars. Every `set_divider_position` send is funneled through a
 * latest-wins coalescer (`latest-wins-sender.ts`): at most one invoke in flight,
 * the newest position supersedes any queued one — no out-of-order geometry.
 *
 * Surface tension effect: When the user drags past the boundary, the
 * divider stays put but an SVG Gaussian bump appears at the cursor,
 * like pulling on a water membrane. A reaction bump appears at the
 * collapsing edge. On snap release, both bumps merge and the panel
 * collapses.
 */

import { invoke } from './platform/invoke';
import { count as diagCount, diagRateLimited } from '@symbiosis-lab/moss-ui/ui/lib/diag';
import { warn, error as logError } from '@symbiosis-lab/moss-ui/ui/log';

import {
  hideEdgeRestore,
  initEdgeRestore,
  revealEdgeRestore,
  showEdgeRestore,
} from './edge-restore';
import { createLatestWinsSender } from "@symbiosis-lab/moss-ui/ui/latest-wins-sender";
import { zTier } from '@symbiosis-lab/moss-ui/ui/shared/z-tier';
import { mountOverlay } from '@symbiosis-lab/moss-ui/ui/shared/overlay-layer';

// The collapsed-pane edge affordance at the preview's LEFT edge, live while no
// panel is open. It lives in its own module (mirroring the editor's right edge)
// but is re-exported here — and driven from showDivider/hideDivider — because
// its whole contract is to sit in exact ANTI-PHASE with the divider, which is
// only checkable at a glance if both halves of the pairing are in one file.
export {
  setOnEdgeRestore,
  showEdgeRestore,
  hideEdgeRestore,
  revealEdgeRestore,
  isEdgeRestoreArmed,
  isEdgeRestoreRevealed,
} from './edge-restore';

// ── Constants ────────────────────────────────────────────────────────

const DEFAULT_BROWSER_WIDTH = 500;
const STORAGE_KEY = 'moss-divider-position';

/** Minimum useful width for either panel (matches phone viewport, iPhone 15 Pro).
 *  Below this width a panel is narrower than any real device, so the divider
 *  snaps to close it. Both sides use the same threshold — symmetric behavior.
 *  Matches MIN_PANEL_WIDTH in ../../crates/moss-desktop/src/system/utils.rs. */
export const MOBILE_WIDTH = 390;

/** Gap between action panel and preview webviews (logical px).
 *  Zero: the two NSViews touch flush so the 1px CSS hairline at
 *  `.moss-webview-divider::before` is the only visible seam (a non-zero gap
 *  shows the transparent parent NSWindow through on macOS).
 *  Must match WEBVIEW_GAP in ../../crates/moss-desktop/src/system/utils.rs. */
export const WEBVIEW_GAP = 0;

/** The narrowest window that holds the editor and the preview side by side.
 *  Below it they take turns: the editor fills the window and its layout button
 *  goes back to the preview. Matches TWO_PANE_MIN_WIDTH in geometry.rs. */
export const TWO_PANE_MIN_WIDTH = 2 * MOBILE_WIDTH + WEBVIEW_GAP;

const THROTTLE_MS = 16;

// ── Surface tension constants ────────────────────────────────────────

/** Width of the Gaussian bump (standard deviation in px). Smaller = tighter curve. */
const BUMP_SIGMA = 50;

/** Maximum bump amplitude (px) — caps how far the membrane stretches. */
const BUMP_MAX_AMP = 120;

/** Amplitude of the consequence bump at the collapsing edge (px). */
const CONSEQUENCE_AMP = 30;

/** Duration of the merge animation on snap release (ms). */
const MERGE_DURATION = 300;

/** Duration of the decay animation on non-snap release (ms). */
const DECAY_DURATION = 200;

/** A press-release whose net cursor travel is within this many px is treated as
 *  a CLICK, not a drag: the split did not change, so committing would run a
 *  gratuitous untile(Full)->retile cycle whose cross-process skew flashes the
 *  preview ("click → preview drifts left then back"). At/under this we skip the
 *  commit entirely and leave the geometry untouched. */
const CLICK_THRESHOLD_PX = 3;

/** Safety-net deadline for the programmatic open/close morph (ms). The morph is
 *  rAF-driven and WebKit PAUSES rAF while the window is occluded; if the sweep
 *  hasn't finished by this deadline we force the final state (panel at target /
 *  torn down) so the editor is never stranded invisible or un-closed. Set well
 *  past MERGE_DURATION so a normal focused morph always completes first. */
const PROGRAMMATIC_ANIM_FALLBACK_MS = MERGE_DURATION + 600;

// ── Module state ────────────────────────────────────────────────────

let dividerElement: HTMLElement | null = null;

type DragPoint = Pick<MouseEvent, 'screenX' | 'clientY'>;
/** The webview a press lands in. */
type Surface = 'shell' | 'panel';
type Gesture = { from: Surface } & ({
  phase: 'pending'; startScreenX: number; latest: DragPoint | null; released: boolean;
} | {
  phase: 'dragging'; startScreenX: number; startPosition: number;
  containerWidth: number; rawPosition: number; engaged: boolean;
});
// One controller for both native webviews, including the asynchronous authority read.
let gesture: Gesture | null = null;

// ROLE 2 — The panel's last open width, from the Rust authority and resize
// commits; zeroed on hideDivider / left-snap close. Starts at 0: a non-zero seed would make isDividerOpen() (via panelGrown) report
// "already open" on the very first open of a session and skip the grow morph.
let lastOpenWidth = 0;

// ROLE 3 — Lifecycle boolean: true once the panel has grown past MOBILE_WIDTH
// (the panel is shown AND at full open width); false when collapsed/closed.
// isDividerOpen() returns this. Set true in updateDividerPosition when width >=
// MOBILE_WIDTH; set false in hideDivider and on left-snap close. Must start
// false — seeding it true would skip the grow morph on the first open (same
// invariant as the former cachedPosition=0 initialization, see note in
// initializeDivider). Never seeded from localStorage.
let panelGrown = false;

let lastUpdateTime = 0;

let onSnapClose: (() => void) | null = null;
let onSnapFull: (() => void) | null = null;

// ── Surface tension state ────────────────────────────────────────────

let bumpSvg: SVGSVGElement | null = null;
let bumpPath: SVGPathElement | null = null;
let bumpFill: SVGPathElement | null = null;
let conseqSvg: SVGSVGElement | null = null;
let conseqPath: SVGPathElement | null = null;
let conseqFill: SVGPathElement | null = null;

let mouseY = 0;
let bumpAmplitude = 0;
let accentColor = 'rgba(99,102,241,0.6)'; // resolved at drag start from CSS var
let bumpDirection = 0;       // +1 = right, -1 = left
let lastClampedPosition = DEFAULT_BROWSER_WIDTH;
let animationFrame: number | null = null;
let pendingSnapCallback: (() => void) | null = null;

/** Generation counter guarding animateMerge's drain-deferred completion.
 *  The merge's final frame schedules `onComplete` on the coalescer's drain
 *  promise (so the final geometry is acked BEFORE the mode-changing command
 *  fires); any authority that seizes the shared morph state in that window —
 *  hideDivider, animateEditorOpen's finalize, or
 *  a newer merge — bumps this counter, and the now-stale deferred completion
 *  returns without firing (the invalidator owns the end state). */
let mergeCompletionGen = 0;

/** The single coalesced channel for `set_divider_position`: at most one
 *  invoke in flight; while one is pending, newer sends overwrite a single
 *  slot and only the latest is sent when the in-flight invoke settles. The
 *  first send from idle is synchronous (callers pin that contract).
 *
 *  Payload carries the COMMIT class: transient frames (drag moves, morph
 *  sweeps) move the native bounds only; commits (drag release, open-morph
 *  finalize) also persist the value as the user's chosen split in Rust's
 *  DividerState. A superseded commit is harmless — every gesture/morph ends
 *  with its own commit, and transients can never corrupt the saved split. */
const dividerSender = createLatestWinsSender<{ position: number; commit: boolean }>(
  async ({ position, commit }) => {
    const t0 = performance.now();
    try {
      await invoke('set_divider_position', { position, commit });
    } catch (err) {
      logError(`❌ [Divider] Failed to update webview sizes: ${err instanceof Error ? err.message : String(err)}`);
    }
    // [diag] energy/lag: the drag is bound by this round-trip (latest-wins →
    // one invoke in flight). A slow round-trip means the native webview resize
    // in write_boundary (panel + full-site preview relayout) is the bottleneck.
    const dt = performance.now() - t0;
    diagCount('divider.setpos');
    diagCount('divider.setpos_ms_sum', Math.round(dt));
    diagRateLimited('energy', 'divider.rtt', `set_divider_position round-trip=${dt.toFixed(1)}ms commit=${commit}`, 400);
  },
  // Structured payload: dedup by value (the default Object.is would compare
  // object identity and re-send every equal-valued pending frame).
  { isEqual: (a, b) => a.position === b.position && a.commit === b.commit },
);

// The single in-flight programmatic-morph fallback timer (animateEditorOpen). Module-scoped so that whoever next takes over the shared
// divider state — another programmatic morph OR a drag — can cancel it, instead
// of an orphaned timer firing ~900ms later and stomping the new operation's
// geometry. Cleared via clearMorphFallback() at every entry point that seizes
// the shared animation state.
let morphFallbackTimer: ReturnType<typeof setTimeout> | null = null;
function clearMorphFallback(): void {
  if (morphFallbackTimer !== null) {
    clearTimeout(morphFallbackTimer);
    morphFallbackTimer = null;
  }
}

// ── Public API ───────────────────────────────────────────────────────

export function setOnSnapClose(cb: () => void): void { onSnapClose = cb; }

export function setOnSnapFull(cb: () => void): void { onSnapFull = cb; }

/** Left snap: a page in the panel closes (a sign-in page is dismissed); otherwise the editor close runs. */
function snapCloseLeft(): void {
  if (isBrowserChromeActive()) {
    closeBrowserPanel();
    return;
  }
  onSnapClose?.();
}

export function initializeDivider(): void {
  window.addEventListener('resize', syncPageFills);
  dividerElement = document.getElementById('moss-webview-divider');
  if (!dividerElement) {
    warn('⚠️ [Divider] Divider element not found');
    return;
  }

  // Acquire SVG elements for surface tension rendering
  bumpSvg = document.getElementById('moss-divider-bump-svg') as SVGSVGElement | null;
  bumpPath = document.getElementById('moss-divider-bump-path') as SVGPathElement | null;
  bumpFill = document.getElementById('moss-divider-bump-fill') as SVGPathElement | null;
  conseqSvg = document.getElementById('moss-divider-consequence-svg') as SVGSVGElement | null;
  conseqPath = document.getElementById('moss-consequence-bump-path') as SVGPathElement | null;
  conseqFill = document.getElementById('moss-consequence-bump-fill') as SVGPathElement | null;

  // Not restored from localStorage here: only a live width from the Rust
  // authority (updateDividerPosition) may mark the panel open, or the first open
  // skips its grow morph. Consumers of the saved width read STORAGE_KEY directly.

  dividerElement.addEventListener('mousedown', (e) => { handleMouseDown(e, 'shell'); });
  dividerElement.addEventListener('keydown', handleKeyDown);
  // Focus events say the state outright: during blur the element may still match :focus.
  dividerElement.addEventListener('focus', () => { resyncActionPanelEdge(undefined, isFocusVisible()); });
  dividerElement.addEventListener('blur', () => { resyncActionPanelEdge(undefined, false); });
  document.addEventListener('mousemove', handleMouseMove);
  document.addEventListener('mouseup', handleMouseUp);
  window.addEventListener('blur', () => cancelFrom('shell'));
  void onDividerPointer((payload) => {
    switch (payload.phase) {
      case 'down': void handleMouseDown({ ...payload, button: 0, preventDefault() {} }, 'panel'); break;
      case 'move': handleMouseMove(payload); break;
      case 'up': handleMouseMove(payload); handleMouseUp(); break;
      case 'cancel': cancelFrom('panel'); break;
      case 'enter': resyncActionPanelEdge(true); break;
      case 'leave': resyncActionPanelEdge(); break; // arrives after the shell's own enter
    }
  }).catch((error) => logError(`[Divider] Input relay unavailable: ${error}`));

  initEdgeRestore();

  // The panel's edge mirrors hover and drag: CSS :hover cannot cross webviews.
  dividerElement.addEventListener('mouseenter', () => { resyncActionPanelEdge(true); });
  dividerElement.addEventListener('mouseleave', () => { resyncActionPanelEdge(false); });
}

/** Push the divider's whole state to the panel's edge: drag 0.6, keyboard focus
 *  1 (the strip is invisible, so the seam is its focus indicator), hover 0.4,
 *  else the resting hairline. The one entry point for every event that changes
 *  any of them; also called once the panel has loaded, since an earlier push
 *  arrives before the panel registered `window.__moss_edge`. */
export function resyncActionPanelEdge(hovering?: boolean, focused?: boolean): void {
  if (!dividerElement) return;
  const focus = focused ?? isFocusVisible();
  const hover = hovering ?? dividerElement.matches(':hover');
  syncActionPanelEdge(gesture && !(gesture.phase === 'pending' && gesture.released) ? 0.6 : focus ? 1 : hover ? 0.4 : 0);
}

function isFocusVisible(): boolean {
  if (!dividerElement) return false;
  try { return dividerElement.matches(':focus-visible'); } catch { return dividerElement.matches(':focus'); }
}

/** Drive the action panel's right-edge line — the seam between the two
 *  webviews, and the ONLY divider seam while a panel is open: the
 *  shell's own ::before/::after are suppressed via body.preview-tiled the whole
 *  time a panel is open, so this edge carries the hairline AND the hover/drag
 *  glow. alpha>0 = the accent glow (hover 0.4, drag 0.6); alpha 0 = the BASE
 *  state: tiled → the resting hairline (--moss-border-medium); not tiled (a
 *  web page, or no panel) → hidden.
 *
 *  Why the seam lives HERE and not on the shell: at rest the preview
 *  webview is shifted off its CSS origin (move-only geometry), so the shell's
 *  ::before hairline (positioned at --action-panel-width) rides the preview
 *  webview and would jump for the ~1-frame cross-process release skew. The
 *  action panel's frame [0,0,x,h] does NOT move across the tile, so its edge is
 *  a stable home for the resting seam. */
function syncActionPanelEdge(alpha: number): void {
  const root = getComputedStyle(document.documentElement);
  let visible: boolean;
  let color: string;
  if (alpha > 0) {
    // Resolve accent color lazily (the user may toggle themes between drags)
    const accent = root.getPropertyValue('--moss-color-accent').trim() || 'rgb(99,102,241)';
    color = hexToRgba(accent, alpha);
    visible = true;
  } else if (tiledMode) {
    // Resting hairline — mirror the shell's suppressed ::before color.
    color = root.getPropertyValue('--moss-border-medium').trim() || 'rgba(128,128,128,0.3)';
    visible = true;
  } else {
    color = '';
    visible = false;
  }
  // Best-effort: this is a cosmetic edge sync called from showDivider and the
  // drag handlers, so it must NEVER throw out (the panel webview may not exist
  // yet, or invoke may be a stub). Routing through Promise.resolve().then()
  // turns a synchronous throw OR a rejected promise into a swallowed rejection.
  void Promise.resolve()
    .then(() => invoke('set_action_panel_edge', { visible, color }))
    .catch(() => {
      // Action panel may not be open yet — silent no-op
    });
}

/** TILED mode (wry#175, Rust system/preview_tiling.rs): at rest the preview
 *  WEBVIEW is natively tiled beside the panel — its origin replaces the CSS
 *  inset, so the inset must be 0 no matter which px a writer passes (a
 *  mid-rest DividerPositionChanged clamp must not re-inset a tiled shell;
 *  the two states would double-shift the content). Driven exclusively by
 *  the PreviewTiling event via applyPreviewTiling below. */
let tiledMode = false;

/** A page covers the preview: its inset is the whole window. Rust is the
 *  authority; a resize can reach the shell before or after Rust's new inset,
 *  so both re-read it. */
let pageInset = 0;
let pageFills = false;

export function isPageFullWidth(): boolean { return pageFills; }

function syncPageFills(): void {
  const fills = pageInset > 0 && pageInset >= window.innerWidth - 1;
  if (fills === pageFills) return;
  pageFills = fills;
  document.body.classList.toggle('moss-panel-fills', pageFills);
  if (pageFills) lastOpenWidth = window.innerWidth;
}

/** Write the inset vars every shell geometry consumer derives from (iframe and
 *  overlay inset, hairline, bump anchor, modal and toast centering), and the
 *  splitter's value. Dispatches 'moss-divider-changed' because the shell's
 *  window does not resize on a divider drag, so var-dependent renderers (the
 *  fake scrollbar) must be told. */
function setPanelWidthVar(px: number): void {
  if (px > 0 && dividerElement) {
    const pct = (n: number) => String(Math.round((n / window.innerWidth) * 100));
    dividerElement.setAttribute('aria-valuenow', pct(px));
    dividerElement.setAttribute('aria-valuemin', pct(MOBILE_WIDTH));
    dividerElement.setAttribute('aria-valuemax', pct(window.innerWidth - WEBVIEW_GAP - MOBILE_WIDTH));
  }
  document.documentElement.style.setProperty(
    '--action-panel-width',
    `${tiledMode ? 0 : px}px`,
  );
  // `px` is the boundary from every writer, so the tiled inset is just px;
  // untiled, the native origin carries the shift and the body inset is 0.
  document.documentElement.style.setProperty(
    '--preview-width-inset',
    `${tiledMode ? Math.max(0, px) : 0}px`,
  );
  window.dispatchEvent(new CustomEvent('moss-divider-changed'));
}

/** Sink for MossEvent::PreviewTiling (wired in app.ts). Flips the mode and
 *  writes the inset Rust asked for in the same beat — `inset` is the live
 *  panel width when a divider gesture untiles (the webview just expanded
 *  under the panel; the inset takes over pixel-for-pixel), 0 otherwise.
 *  Does NOT touch lastOpenWidth or panelGrown: the divider's drag math stays
 *  owned by the drag handlers / DividerPositionChanged. */
export function applyPreviewTiling(tiled: boolean, inset: number): void {
  tiledMode = tiled;
  // `body.preview-tiled` gates the suppression of the shell's own divider
  // hairline at rest (style.css), so it cannot jump during the cross-process
  // release skew. Mirror of the same class set in the Rust Tiled-branch eval
  // (preview_tiling.rs) — kept here too so the untile path (gesture start, via
  // PreviewTiling{tiled:false}) clears it.
  document.body.classList.toggle('preview-tiled', tiled);
  // One source of truth: pass the calculator's real `inset` in BOTH modes. The Rust
  // Tiled arm now emits inset:x (not 0), so tiled writes --preview-width-inset=x
  // (matching the native origin / the Rust synchronous eval) instead of leaning
  // on the retired lastOpenWidth fallback; untiled (InsetLeft) writes
  // --action-panel-width=x.
  setPanelWidthVar(inset);
  pageInset = tiled ? 0 : inset;
  syncPageFills();
  // Re-assert the seam owner: tiled at rest, the panel edge carries the hairline.
  resyncActionPanelEdge();
}

export function showDivider(): void {
  if (!dividerElement) return;
  dividerElement.style.display = 'block';
  // A panel owns the seam now — the collapsed-pane edge yields. Those pixels
  // belong to the draggable divider from here, a different gesture and a
  // different cursor.
  hideEdgeRestore();
  // The preview is tiled for the WHOLE life of an open panel (its
  // native origin tracks the boundary; there is no Full mode while open). So
  // the shell is in tiled CSS the moment the panel shows — --action-panel-width
  // stays 0 and the visible band is driven by --preview-width-inset. This no
  // longer depends on a PreviewTiling{tiled:true} event arriving (the old
  // gesture settle that emitted it is gone). The shell ::before seam is
  // suppressed at rest; the stable action-panel edge carries the hairline.
  tiledMode = true;
  document.body.classList.add('preview-tiled');
  setPanelWidthVar(0);
  // Assert the resting hairline on the action-panel edge immediately (a no-op
  // if the panel webview hasn't registered __moss_edge yet — resyncActionPanel
  // Edge re-asserts it once the panel loads). Without this the seam is missing
  // on first open until the user hovers the divider.
  syncActionPanelEdge(0);
  // The divider is shown iff the act-zone (editor/plugin) is occupied. Mirror
  // that onto <body> so CSS can inset view-zone overlays past the seam.
  document.body.classList.add('moss-action-panel-open');
}

export function hideDivider(): void {
  if (!dividerElement) return;
  dividerElement.style.display = 'none';
  // Collapsed-pane edge:
  // closing the pane arms the left edge rather than leaving a dead end. Nothing
  // is painted, but the strip reopens the editor at its last width.
  //
  // hideDivider() is the single funnel every collapse route reaches — divider
  // drag, the titlebar ✎, ⌘E, the layout button — so the just-in-time reveal
  // fires here, once, for all of them.
  showEdgeRestore();
  revealEdgeRestore();
  // Panel closed → no tiling either (belt-and-braces with the Rust close
  // path's PreviewTiling{tiled:false} emit — whichever lands first).
  tiledMode = false;
  pageInset = 0;
  pageFills = false;
  setPanelWidthVar(0);
  // The Hidden close path emits no PreviewTiling event, so clear the
  // shell-seam-suppression class here too (else it lingers into the next open).
  document.body.classList.remove('preview-tiled');
  document.body.classList.remove('moss-action-panel-open');

  // Reset the open-width mirror and lifecycle flag to "collapsed" on close. The
  // panel is recreated COLLAPSED (~1px) on the next open, but Rust never tells
  // JS that, so a stale panelGrown=true would make isDividerOpen() report
  // "already open" on the fresh open and SKIP the grow-morph (editor stranded
  // ~1px until the 1.5s tokio backstop). Clearing both here makes the next
  // fresh open run animateEditorOpen, while a navigate-only re-emit with NO
  // intervening close keeps the real width (correctly skips it).
  lastOpenWidth = 0;
  panelGrown = false;

  // Reset all drag and animation state
  cancelGesture(false);
  if (animationFrame) {
    cancelAnimationFrame(animationFrame);
    animationFrame = null;
    // Fire pending snap callback so the panel still collapses
    if (pendingSnapCallback) {
      const cb = pendingSnapCallback;
      pendingSnapCallback = null;
      cb();
    }
  }
  // Invalidate a merge completion deferred in the post-final-frame window
  // (animationFrame/pendingSnapCallback already cleared there, so the block
  // above can neither cancel nor re-fire it — the gen guard suppresses it).
  // The mid-animation re-fire above keeps covering the pre-completion window.
  mergeCompletionGen++;
  // hideDivider also seizes the shared animation state (e.g. fired by
  // ActionPanelClosed). Cancel any pending programmatic-morph fallback so it
  // can't write stale geometry onto the now-gone panel ~PROGRAMMATIC_ANIM_
  // FALLBACK_MS later. (The close path's fallback is already cleared via the
  // pendingSnapCallback above; the open path registers none, so this covers it.)
  clearMorphFallback();
  // Teardown owns geometry now (close_action_panel / restore_preview_full_width):
  // drop any queued sweep position so it can't trail in after the close.
  dividerSender.cancelPending();
  // Full bump teardown, BOTH sides. hideDivider is the terminal cleanup on
  // every ActionPanelClosed; clearing only the shell SVGs here left the
  // panel-side membrane stroke stranded inside the persistent warm editor
  // webview whenever a morph died mid-flight (the green-line bug class).
  cleanupBumps();
}

export function getDividerPosition(): number { return lastOpenWidth; }

/**
 * Is the divider currently SHOWN at a real split width?
 *
 * `ActionPanelOpened` can re-fire while the editor panel is already open at
 * split width — e.g. `open_editor` navigated an existing editor webview in
 * place (no teardown) and the Rust side re-emitted the event so the shell
 * re-asserts the split. In that case we must NOT re-run `animateEditorOpen`
 * (which sweeps 0 → target and would visibly collapse-then-grow the live
 * panel); we only re-assert the position. The divider being displayed AND
 * already near the target width is the "already open" signal — a fresh open
 * leaves it hidden / collapsed at ≈1px first.
 */
export function isDividerOpen(): boolean {
  if (!dividerElement) return false;
  if (dividerElement.style.display === 'none') return false;
  // A collapsed/just-created panel sits at ≈0–1px; treat anything below the
  // minimum useful panel width as "not yet open" so the grow morph still runs.
  // panelGrown is set true only when updateDividerPosition reports a live width
  // >= MOBILE_WIDTH from the Rust authority, and cleared to false on hideDivider
  // and left-snap close — preserving that invariant exactly.
  return panelGrown;
}

export function updateDividerPosition(position: number): void {
  if (!dividerElement) return;
  // Accept position directly from the authority (Rust event or action-panel-opened).
  // No clamping needed — Rust already validates the value.
  lastOpenWidth = position;
  // Mark the panel as grown (open at full width) once the Rust authority reports
  // a live width >= MOBILE_WIDTH. This is the "already open" signal that
  // makes the next ActionPanelOpened re-emit skip the grow morph.
  panelGrown = position >= MOBILE_WIDTH;
  lastClampedPosition = position;
  setPanelWidthVar(position);
}

export function resetDividerPosition(): void {
  lastOpenWidth = DEFAULT_BROWSER_WIDTH;
  panelGrown = true; // DEFAULT_BROWSER_WIDTH >= MOBILE_WIDTH
  lastClampedPosition = DEFAULT_BROWSER_WIDTH;
  localStorage.removeItem(STORAGE_KEY);
}

// ── Drag handlers ────────────────────────────────────────────────────

function canDrag(): boolean {
  return !!dividerElement && dividerElement.style.display !== 'none';
}

function setDraggingPaint(active: boolean): void {
  document.body.classList.toggle('divider-dragging', active);
  dividerElement?.classList.toggle('dragging', active);
  if (!active) dividerElement?.classList.remove('bump-active');
  for (const id of ['moss-preview-iframe', 'moss-preview-overlay']) {
    const element = document.getElementById(id);
    if (element) element.style.pointerEvents = active ? 'none' : '';
  }
  resyncActionPanelEdge();
}

function cancelGesture(settle = true): void {
  if (!gesture) return;
  const ended = gesture;
  gesture = null; // invalidates an in-flight get_divider_info response
  dividerSender.cancelPending();
  if (settle && ended.phase === 'dragging' && ended.engaged) {
    commitSplit(ended.rawPosition, ended.containerWidth);
  }
  setDraggingPaint(false);
  cleanupBumps();
}

/** A press in one webview blurs the other, so a surface's blur or cancel ends
 *  only the gesture that surface started. */
function cancelFrom(surface: Surface): void {
  if (gesture?.from === surface) cancelGesture();
}

async function handleMouseDown(event: DragPoint & Pick<MouseEvent, 'button' | 'preventDefault'>, from: Surface): Promise<void> {
  if (!canDrag() || event.button !== 0 || (gesture && !(gesture.phase === 'pending' && gesture.released))) return;
  event.preventDefault();
  if (animationFrame) { cancelAnimationFrame(animationFrame); animationFrame = null; }
  clearMorphFallback();
  const pending: Gesture = { from, phase: 'pending', startScreenX: event.screenX, latest: null, released: false };
  gesture = pending;
  accentColor = getComputedStyle(document.documentElement)
    .getPropertyValue('--moss-color-accent').trim() || 'rgb(99,102,241)';
  setDraggingPaint(true);

  let position = lastOpenWidth;
  let totalWidth = window.innerWidth;
  try {
    [position, totalWidth] = await invoke<[number, number]>('get_divider_info');
  } catch { /* Use the last known geometry if the authority is unavailable. */ }
  if (gesture !== pending) return;
  if (!canDrag()) { cancelGesture(false); return; }
  // A covering page's rect stops short of the window; the drag starts at its edge.
  if (pageFills) position = totalWidth;
  gesture = {
    from, phase: 'dragging', startScreenX: pending.startScreenX, startPosition: position,
    containerWidth: totalWidth, rawPosition: position, engaged: false,
  };
  if (pending.latest) handleMouseMove(pending.latest);
  if (pending.released) handleMouseUp();
}

function handleMouseMove(event: DragPoint): void {
  if (!gesture || !dividerElement) return;
  if (!canDrag()) { cancelGesture(false); return; }
  if (gesture.phase === 'pending') {
    if (!gesture.released) gesture.latest = event;
    return;
  }

  mouseY = event.clientY;

  const delta = event.screenX - gesture.startScreenX;

  // Clicks and sub-threshold jitter never write native geometry.
  if (!gesture.engaged) {
    if (Math.abs(delta) <= CLICK_THRESHOLD_PX) return;
    gesture.engaged = true;
  }

  const rawPosition = gesture.startPosition + delta;

  const maxEditorWidth = gesture.containerWidth - WEBVIEW_GAP - MOBILE_WIDTH;
  const clampedPosition = Math.max(MOBILE_WIDTH, Math.min(maxEditorWidth, rawPosition));

  // ROLE 1: record the UNCLAMPED raw cursor offset for this gesture tick.
  // handleMouseUp reads it to derive the final clamped commit position.
  // panelGrown is deliberately NOT touched mid-drag: isDividerOpen() must stay
  // stable through a gesture (it only changes at the drag-end commit/snap), so a
  // transient overshoot below MOBILE_WIDTH can't flip the panel to "not open".
  gesture.rawPosition = rawPosition;

  // ── Surface tension: compute overshoot bump ──
  let overshoot = 0;
  let dir = 0;

  if (rawPosition > maxEditorWidth) {
    overshoot = rawPosition - maxEditorWidth;
    dir = 1;
  } else if (rawPosition < MOBILE_WIDTH) {
    overshoot = MOBILE_WIDTH - rawPosition;
    dir = -1;
  }

  bumpAmplitude = Math.min(BUMP_MAX_AMP, overshoot);
  bumpDirection = dir;
  lastClampedPosition = clampedPosition;

  // Toggle CSS class for accent line visibility (DOM-only, no IPC)
  if (overshoot > 0) {
    if (!dividerElement?.classList.contains('bump-active')) {
      dividerElement?.classList.add('bump-active');
      // Hide the action panel edge — the Gaussian bump IS the accent now,
      // matching the preview's `.bump-active::after { display: none }` rule.
      syncActionPanelEdge(0);
    }
  } else {
    if (dividerElement?.classList.contains('bump-active')) {
      dividerElement?.classList.remove('bump-active');
      // Restore the drag-intensity edge line as the bump recedes.
      syncActionPanelEdge(0.6);
    }
  }

  // Position channel: every mousemove funnels into the latest-wins coalescer
  // (at most one invoke in flight; the newest position supersedes any queued
  // one). No time throttle here — the old 16ms gate dropped the trailing
  // position of a burst; the coalescer self-paces to the IPC round-trip.
  void updateWebviewSizes(clampedPosition);

  // Bump rendering stays throttled to ~60fps — it is a separate IPC channel
  // (update_action_panel_bump eval) where rate-limiting is still the point.
  const now = Date.now();
  if (now - lastUpdateTime >= THROTTLE_MS) {
    lastUpdateTime = now;

    // Render the surface tension bump.
    // The bump IS the accent line being pulled — hide the CSS accent line
    // and show the SVG deformation instead.
    if (overshoot > 0) {
      const svgHeight = window.innerHeight;
      const intensity = Math.min(1, bumpAmplitude / BUMP_MAX_AMP);

      if (dir === 1) {
        // Right-drag: preview's left edge curves, editor's accent line disappears.
        // Consequence bump at preview's right edge signals snap.
        showBumpSvgs(svgHeight);
        renderDividerBump(bumpAmplitude, dir, mouseY, BUMP_SIGMA, svgHeight, intensity);
        renderConsequenceBump(CONSEQUENCE_AMP * intensity, dir, mouseY, BUMP_SIGMA, svgHeight, intensity);
        void clearActionPanelBump(false);
      } else {
        // Left-drag: editor's right edge curves, preview's accent line disappears.
        // Consequence bump at editor's left edge signals snap.
        hideBumpSvgs();
        const pathD = buildBumpPathD(200, svgHeight, mouseY, bumpAmplitude, BUMP_SIGMA, -1);
        const fillD = buildBumpFillD(200, svgHeight, mouseY, bumpAmplitude, BUMP_SIGMA, -1);
        const strokeOpacity = 0.3 + intensity * 0.5;
        const strokeWidth = 1 + intensity * 0.8;
        // Main bump at right edge + consequence bump at left edge
        const cAmp = CONSEQUENCE_AMP * intensity;
        const cPathD = cAmp > 0.5 ? buildBumpPathD(0, svgHeight, mouseY, cAmp, BUMP_SIGMA, 1) : '';
        const cFillD = cAmp > 0.5 ? buildBumpFillD(0, svgHeight, mouseY, cAmp, BUMP_SIGMA, 1) : '';
        const cIntensity = Math.min(1, cAmp / CONSEQUENCE_AMP);
        updateActionPanelBump(
          pathD, fillD,
          hexToRgba(accentColor, strokeOpacity),
          strokeWidth,
          hexToRgba(accentColor, intensity * 0.12),
          true,
          cPathD, cFillD,
          hexToRgba(accentColor, cIntensity * 0.5),
          1 + cIntensity * 0.6,
          hexToRgba(accentColor, cIntensity * 0.08),
          cAmp > 0.5
        );
      }
    } else {
      hideBumpSvgs();
      void clearActionPanelBump(false);
    }
  }
}

function handleMouseUp(): void {
  if (!gesture) return;
  if (!canDrag()) { cancelGesture(false); return; }
  if (gesture.phase === 'pending') {
    gesture.released = true;
    setDraggingPaint(false);
    return;
  }
  const ended = gesture;
  gesture = null;
  setDraggingPaint(false);

  // A click leaves the native split untouched. An engaged drag still commits
  // if it returns to its starting point, so Rust retains the chosen split.
  if (!ended.engaged) {
    // Snap the open-width mirror to the Rust authority queried on mousedown and persist it to localStorage,
    // but WITHOUT set_divider_position. DividerState in Rust already holds this
    // value (get_divider_info returned it), so nothing native needs to move.
    cleanupBumps();
    if (pageFills) return;
    lastOpenWidth = ended.startPosition;
    localStorage.setItem(STORAGE_KEY, ended.startPosition.toString());
    return;
  }

  const containerWidth = ended.containerWidth;

  // Can we animate? bumpSvg existence is the proxy for "production DOM with
  // requestAnimationFrame". In tests, SVG elements are absent so we skip
  // animation and snap synchronously.
  const canAnimate = bumpAmplitude > 0 && bumpSvg;

  // Snap trigger = curve trigger: any overshoot (bump visible) means snap on release.
  // The surface tension bump IS the snap indicator — no separate threshold needed.

  if (bumpDirection === -1 && bumpAmplitude > 0) {
    // Left snap: curve was showing → close editor
    if (canAnimate) {
      animateMerge(-1, { startAmp: bumpAmplitude, centerY: mouseY, startPos: lastClampedPosition, containerWidth: ended.containerWidth }, () => {
        lastOpenWidth = 0;
        panelGrown = false;
        // Don't call updateWebviewSizes(0) — the merge animation's final
        // frame already positioned the webviews. Calling it here would
        // write a transient 0 to DividerState, corrupting the split position.
        snapCloseLeft();
      });
    } else {
      cleanupBumps();
      lastOpenWidth = 0;
      panelGrown = false;
      snapCloseLeft();
    }
    return;
  }

  if (bumpDirection === 1 && bumpAmplitude > 0) {
    // Right snap: curve was showing → the panel fills the window. What comes
    // back is the split before the drag; one that started covered has none.
    if (ended.startPosition < containerWidth) {
      localStorage.setItem(STORAGE_KEY, clampSplit(ended.startPosition, containerWidth).toString());
    }

    if (canAnimate) {
      animateMerge(1, { startAmp: bumpAmplitude, centerY: mouseY, startPos: lastClampedPosition, containerWidth: ended.containerWidth }, () => {
        lastOpenWidth = containerWidth;
        panelGrown = true; // containerWidth >= MOBILE_WIDTH
        // Don't call updateWebviewSizes(containerWidth) — the merge animation's
        // final frame already positioned the webviews. Calling it here would
        // overwrite DividerState with containerWidth, corrupting the split
        // position that set_panel_full_width(false) needs for restore.
        if (onSnapFull) onSnapFull();
      });
    } else {
      cleanupBumps();
      lastOpenWidth = containerWidth;
      panelGrown = true; // containerWidth >= MOBILE_WIDTH
      if (onSnapFull) onSnapFull();
    }
    return;
  }

  // Normal drag: decay bump and finalize position
  if (canAnimate) {
    animateBumpDecay();
  } else {
    cleanupBumps();
  }

  commitSplit(ended.rawPosition, containerWidth);
}

/** Keep both panes at least MOBILE_WIDTH. */
function clampSplit(raw: number, total: number): number {
  return Math.max(MOBILE_WIDTH, Math.min(total - WEBVIEW_GAP - MOBILE_WIDTH, raw));
}

/** The end of a resize gesture (drag release or a key): clamp, record the open
 *  width, commit it as the chosen split and persist it for exit-full-width. */
function commitSplit(raw: number, total: number): void {
  const position = clampSplit(raw, total);
  lastOpenWidth = position;
  lastClampedPosition = position;
  panelGrown = true;
  void updateWebviewSizes(position, true);
  localStorage.setItem(STORAGE_KEY, position.toString());
}

const KEY_STEP = 16;
const KEY_STEP_LARGE = 64;

/** The WAI-ARIA window splitter's keys. The shell spans the window in both
 *  placements, so innerWidth is the total. A morph in flight owns the geometry. */
function handleKeyDown(event: KeyboardEvent): void {
  if (gesture || animationFrame !== null || morphFallbackTimer !== null) return;
  const total = window.innerWidth;
  const step = event.shiftKey ? KEY_STEP_LARGE : KEY_STEP;
  let next: number;
  switch (event.key) {
    case 'ArrowLeft': next = lastOpenWidth - step; break;
    case 'ArrowRight': next = lastOpenWidth + step; break;
    case 'Home': next = MOBILE_WIDTH; break;
    case 'End': next = total; break;
    case 'Enter': event.preventDefault(); snapCloseLeft(); return;
    default: return;
  }
  event.preventDefault();
  if (clampSplit(next, total) !== lastOpenWidth) commitSplit(next, total);
}

// ── Tauri backend ────────────────────────────────────────────────────

/** Request the native split geometry. Coalesced latest-wins (see
 *  `dividerSender`): the returned promise resolves once this position — or a
 *  newer one that superseded it — has been delivered. Never rejects.
 *
 *  `commit` defaults to false: the common caller is a transient frame (drag
 *  mousemove, morph sweep). Gesture/morph END points pass true to persist the
 *  value as the user's chosen split (DividerState.position in Rust). */
function updateWebviewSizes(position: number, commit = false): Promise<void> {
  setPanelWidthVar(position);
  return dividerSender.request({ position, commit });
}

/**
 * Send pre-computed SVG bump data to the action panel webview.
 * The action panel has a thin init script that creates an SVG at right:0
 * and exposes window.__moss_bump(). The Rust command calls eval() on the
 * action panel to invoke it. All Gaussian math stays here (DRY).
 */
let lastActionPanelBumpVisible = false;
async function updateActionPanelBump(
  pathD: string, fillD: string, stroke: string,
  strokeWidth: number, fillColor: string, visible: boolean,
  cPathD = '', cFillD = '', cStroke = '',
  cStrokeWidth = 0, cFillColor = '', cVisible = false,
): Promise<void> {
  // Skip no-op calls
  if (!visible && !cVisible && !lastActionPanelBumpVisible) return;
  lastActionPanelBumpVisible = visible || cVisible;
  try {
    const conseq = cVisible
      ? JSON.stringify({ pathD: cPathD, fillD: cFillD, stroke: cStroke, strokeWidth: cStrokeWidth, fillColor: cFillColor, visible: true })
      : undefined;
    await invoke('update_action_panel_bump', {
      pathD, fillD, stroke, strokeWidth, fillColor, visible,
      conseq,
    });
  } catch {
    // Action panel may not exist (editor not open) — silently ignore
  }
}

/**
 * Clear the panel-side bump SVGs. `force` bypasses the visible-mirror no-op
 * guard: terminal teardown paths (cleanupBumps — morph completion and
 * hideDivider) must ALWAYS send, because the mirror can be stale-false when a
 * prior clear's eval lost an ordering race against a late frame eval (the
 * stranded-stroke bug class) — and the eval is idempotent on an already-clean
 * panel. The high-frequency per-mousemove clear passes `force=false` and keeps
 * the guard as IPC hygiene.
 */
async function clearActionPanelBump(force: boolean): Promise<void> {
  if (!force && !lastActionPanelBumpVisible) return;
  lastActionPanelBumpVisible = false;
  try {
    await invoke('update_action_panel_bump', {
      pathD: '', fillD: '', stroke: '', strokeWidth: 0, fillColor: '',
      visible: false, conseq: undefined,
    });
  } catch {
    // Action panel may not exist (editor not open) — silently ignore
  }
}

/** Convert a CSS color (hex, rgb, rgba) to rgba with the given alpha. */
function hexToRgba(color: string, alpha: number): string {
  // rgb() or rgba() — replace alpha
  const rgbaMatch = color.match(/^rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*[\d.]+)?\)$/);
  if (rgbaMatch) {
    return `rgba(${rgbaMatch[1]},${rgbaMatch[2]},${rgbaMatch[3]},${alpha.toFixed(2)})`;
  }
  // Hex (3 or 6 digit)
  let hex = color.replace('#', '');
  if (hex.length === 3) {
    hex = hex[0] + hex[0] + hex[1] + hex[1] + hex[2] + hex[2];
  }
  if (hex.length === 6) {
    const r = parseInt(hex.slice(0, 2), 16);
    const g = parseInt(hex.slice(2, 4), 16);
    const b = parseInt(hex.slice(4, 6), 16);
    return `rgba(${r},${g},${b},${alpha.toFixed(2)})`;
  }
  return color;
}

// ── Surface tension: Gaussian bump rendering ─────────────────────────
//
// The divider stays at the clamped position. When the user drags past
// the boundary, a Gaussian bump appears on the SVG at the cursor's Y,
// modeling an elastic membrane being pulled at a point.
//
// Math: offset(y) = amplitude * exp(-((y - mouseY)^2) / (2 * sigma^2))

function gaussian(y: number, centerY: number, amplitude: number, sigma: number): number {
  const dy = y - centerY;
  return amplitude * Math.exp(-(dy * dy) / (2 * sigma * sigma));
}

function buildBumpPathD(x0: number, height: number, centerY: number, amplitude: number, sigma: number, direction: number): string {
  const step = 4;
  const points: [number, number][] = [];
  for (let y = 0; y <= height; y += step) {
    points.push([x0 + gaussian(y, centerY, amplitude, sigma) * direction, y]);
  }
  points.push([x0 + gaussian(height, centerY, amplitude, sigma) * direction, height]);
  if (points.length < 2) return '';
  let d = `M ${points[0][0].toFixed(1)} ${points[0][1].toFixed(1)}`;
  for (let i = 1; i < points.length; i++) d += ` L ${points[i][0].toFixed(1)} ${points[i][1].toFixed(1)}`;
  return d;
}

function buildBumpFillD(x0: number, height: number, centerY: number, amplitude: number, sigma: number, direction: number): string {
  const step = 4;
  const points: [number, number][] = [];
  for (let y = 0; y <= height; y += step) {
    points.push([x0 + gaussian(y, centerY, amplitude, sigma) * direction, y]);
  }
  points.push([x0 + gaussian(height, centerY, amplitude, sigma) * direction, height]);
  if (points.length < 2) return '';
  let d = `M ${x0.toFixed(1)} 0`;
  for (const [px, py] of points) d += ` L ${px.toFixed(1)} ${py.toFixed(1)}`;
  d += ` L ${x0.toFixed(1)} ${height.toFixed(1)} Z`;
  return d;
}

function showBumpSvgs(height: number): void {
  if (bumpSvg) {
    bumpSvg.style.display = 'block';
    bumpSvg.setAttribute('viewBox', `0 0 300 ${height}`);
  }
  if (conseqSvg) {
    conseqSvg.style.display = 'block';
    conseqSvg.setAttribute('viewBox', `0 0 100 ${height}`);
  }
}

function hideBumpSvgs(): void {
  if (bumpSvg) bumpSvg.style.display = 'none';
  if (conseqSvg) conseqSvg.style.display = 'none';
  if (bumpPath) bumpPath.setAttribute('d', '');
  if (bumpFill) bumpFill.setAttribute('d', '');
  if (conseqPath) conseqPath.setAttribute('d', '');
  if (conseqFill) conseqFill.setAttribute('d', '');
}

/** Clean up all bump visuals (both preview SVG and action panel). Forced:
 *  terminal cleanup must not be skipped by a stale visible-mirror. */
function cleanupBumps(): void {
  hideBumpSvgs();
  void clearActionPanelBump(true);
}

function renderDividerBump(amp: number, _dir: number, centerY: number, sigma: number, height: number, intensity: number): void {
  if (!bumpPath || !bumpFill) return;
  const lineX = 0;
  bumpPath.setAttribute('d', buildBumpPathD(lineX, height, centerY, amp, sigma, 1));
  bumpFill.setAttribute('d', buildBumpFillD(lineX, height, centerY, amp, sigma, 1));
  bumpPath.setAttribute('stroke', hexToRgba(accentColor, 0.3 + intensity * 0.5));
  bumpPath.setAttribute('stroke-width', (1 + intensity * 0.8).toFixed(1));
  bumpFill.setAttribute('fill', hexToRgba(accentColor, intensity * 0.12));
}

function renderConsequenceBump(amp: number, _dir: number, centerY: number, sigma: number, height: number, intensity: number): void {
  if (!conseqPath || !conseqFill || amp < 0.5) {
    if (conseqPath) conseqPath.setAttribute('d', '');
    if (conseqFill) conseqFill.setAttribute('d', '');
    return;
  }
  const lineX = 100;
  conseqPath.setAttribute('d', buildBumpPathD(lineX, height, centerY, amp, sigma, -1));
  conseqFill.setAttribute('d', buildBumpFillD(lineX, height, centerY, amp, sigma, -1));
  conseqPath.setAttribute('stroke', hexToRgba(accentColor, intensity * 0.5));
  conseqPath.setAttribute('stroke-width', (1 + intensity * 0.6).toFixed(1));
  conseqFill.setAttribute('fill', hexToRgba(accentColor, intensity * 0.08));
}

// ── Merge animation ──────────────────────────────────────────────────
// Two phases: stretch (bumps grow and spread) then collapse (divider
// sweeps to edge, bumps flatten and merge into a straight line).

/** Geometry the merge sweep needs, passed explicitly by each caller so the
 *  programmatic close doesn't have to masquerade as a drag by pre-loading the
 *  drag-session state (mouseY / lastClampedPosition / captured width /
 *  bumpAmplitude). The live drag passes its captured values; the programmatic
 *  close passes computed ones. (accentColor stays a module global — it's a
 *  resolved theme value, not drag geometry, and every entry point sets it.) */
interface MergeParams {
  /** Bump amplitude to start from (drag: current overshoot; programmatic: 0). */
  startAmp: number;
  /** Vertical center of the bump (drag: cursor Y; programmatic: viewport mid). */
  centerY: number;
  /** Divider position the sweep starts at (the current editor width). */
  startPos: number;
  /** Total logical window width (sweep endpoint reference). */
  containerWidth: number;
}

function animateMerge(dir: number, params: MergeParams, onComplete: () => void): void {
  pendingSnapCallback = onComplete;
  const startTime = performance.now();
  const { startAmp, centerY, startPos, containerWidth } = params;
  const startSigma = BUMP_SIGMA;
  const svgHeight = window.innerHeight;
  const endPos = dir === 1 ? containerWidth : 0;
  const gap = dir === 1 ? containerWidth - startPos : startPos;

  // Single-side rendering: right-drag uses preview SVG, left-drag uses action panel.
  function renderFrame(amp: number, sigma: number, conseqAmp: number): void {
    const intensity = Math.min(1, amp / BUMP_MAX_AMP);
    if (dir === 1) {
      showBumpSvgs(svgHeight);
      renderDividerBump(amp, dir, centerY, sigma, svgHeight, intensity);
      renderConsequenceBump(conseqAmp, dir, centerY, sigma, svgHeight, Math.min(1, conseqAmp / CONSEQUENCE_AMP));
    } else {
      const pathD = buildBumpPathD(200, svgHeight, centerY, amp, sigma, -1);
      const fillD = buildBumpFillD(200, svgHeight, centerY, amp, sigma, -1);
      const cAmp = conseqAmp;
      const cPathD = cAmp > 0.5 ? buildBumpPathD(0, svgHeight, centerY, cAmp, sigma, 1) : '';
      const cFillD = cAmp > 0.5 ? buildBumpFillD(0, svgHeight, centerY, cAmp, sigma, 1) : '';
      const cIntensity = Math.min(1, cAmp / CONSEQUENCE_AMP);
      updateActionPanelBump(
        pathD, fillD,
        hexToRgba(accentColor, 0.3 + intensity * 0.5),
        2 + intensity * 1.5,
        hexToRgba(accentColor, intensity * 0.12),
        true,
        cPathD, cFillD,
        hexToRgba(accentColor, cIntensity * 0.5),
        1.5 + cIntensity,
        hexToRgba(accentColor, cIntensity * 0.08),
        cAmp > 0.5
      );
    }
  }

  // The latest sweep send's drain promise — the completion branch chains
  // onComplete on it so the final geometry is delivered before the mode change.
  let lastSweepSend: Promise<void> = Promise.resolve();

  function tick(): void {
    const elapsed = performance.now() - startTime;
    const t = Math.min(1, elapsed / MERGE_DURATION);
    const eased = t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;

    if (t < 0.5) {
      const stretch = eased * 2;
      const ampGrow = startAmp + stretch * (gap * 0.4);
      const sigmaGrow = startSigma + stretch * svgHeight * 0.5;
      const conseqGrow = CONSEQUENCE_AMP + stretch * (gap * 0.3);
      renderFrame(ampGrow, sigmaGrow, conseqGrow);
    } else {
      const merge = (eased - 0.5) * 2;
      const sweepPos = startPos + merge * (endPos - startPos);
      const sigmaMerge = startSigma + svgHeight * (0.5 + merge * 2);
      const ampMerge = (startAmp + gap * 0.4) * (1 - merge * 0.8);
      const conseqMerge = (CONSEQUENCE_AMP + gap * 0.3) * (1 - merge);
      // One source of truth: the sweep's boundary IS real geometry — sweepPos is the
      // clamped position each frame, so the left-snap endPos=0 final frame writes
      // inset 0 directly (no stale lastOpenWidth fallback to defeat).
      lastSweepSend = updateWebviewSizes(Math.max(0, Math.min(containerWidth, sweepPos)), false);
      renderFrame(ampMerge, sigmaMerge, conseqMerge);
    }

    if (t < 1) {
      animationFrame = requestAnimationFrame(tick);
    } else {
      cleanupBumps();
      bumpAmplitude = 0;
      bumpDirection = 0;
      animationFrame = null;
      pendingSnapCallback = null;
      // Defer onComplete to the final sweep position's drain point: with the
      // coalesced channel the final geometry could otherwise still be queued
      // while onComplete issues the mode-changing command (onSnapFull →
      // set_panel_full_width, onSnapClose → close_action_panel) — the stale
      // position would then land AFTER the mode change and yank the parked /
      // restored preview. Chaining on the drain guarantees the order.
      // Gen guard: a racing teardown (hideDivider / finish / finalize / a new
      // merge) in this post-final-frame window bumps mergeCompletionGen; the
      // deferred completion is then STALE — the snap closure's mode change and
      // lastOpenWidth/panelGrown write must not fire (the invalidator owns the end state).
      const gen = mergeCompletionGen;
      void lastSweepSend.then(() => {
        if (gen !== mergeCompletionGen) return; // teardown/finalize seized state — stale completion
        onComplete();
      });
    }
  }

  // A new merge supersedes any prior merge's still-pending deferred completion.
  mergeCompletionGen++;
  if (animationFrame) cancelAnimationFrame(animationFrame);
  animationFrame = requestAnimationFrame(tick);
}

// ── Decay animation (non-snap release) ───────────────────────────────

function animateBumpDecay(): void {
  const startAmp = bumpAmplitude;
  const startTime = performance.now();
  const dir = bumpDirection;
  const centerY = mouseY;
  const svgHeight = window.innerHeight;

  function tick(): void {
    const elapsed = performance.now() - startTime;
    const t = Math.min(1, elapsed / DECAY_DURATION);
    const eased = 1 - (1 - t) * (1 - t);
    const amp = startAmp * (1 - eased);
    const intensity = Math.min(1, amp / BUMP_MAX_AMP);

    if (dir === 1) {
      showBumpSvgs(svgHeight);
      renderDividerBump(amp, dir, centerY, BUMP_SIGMA, svgHeight, intensity);
      renderConsequenceBump(CONSEQUENCE_AMP * intensity, dir, centerY, BUMP_SIGMA, svgHeight, intensity);
    } else {
      const pathD = buildBumpPathD(200, svgHeight, centerY, amp, BUMP_SIGMA, -1);
      const fillD = buildBumpFillD(200, svgHeight, centerY, amp, BUMP_SIGMA, -1);
      const cAmp = CONSEQUENCE_AMP * intensity;
      const cPathD = cAmp > 0.5 ? buildBumpPathD(0, svgHeight, centerY, cAmp, BUMP_SIGMA, 1) : '';
      const cFillD = cAmp > 0.5 ? buildBumpFillD(0, svgHeight, centerY, cAmp, BUMP_SIGMA, 1) : '';
      const cIntensity = Math.min(1, cAmp / CONSEQUENCE_AMP);
      updateActionPanelBump(pathD, fillD,
        hexToRgba(accentColor, 0.3 + intensity * 0.5),
        1 + intensity * 0.8,
        hexToRgba(accentColor, intensity * 0.12), true,
        cPathD, cFillD,
        hexToRgba(accentColor, cIntensity * 0.5),
        1 + cIntensity * 0.6,
        hexToRgba(accentColor, cIntensity * 0.08),
        cAmp > 0.5);
    }

    if (t < 1) {
      animationFrame = requestAnimationFrame(tick);
    } else {
      cleanupBumps();
      bumpAmplitude = 0;
      bumpDirection = 0;
      animationFrame = null;
    }
  }

  if (animationFrame) cancelAnimationFrame(animationFrame);
  animationFrame = requestAnimationFrame(tick);
}

// ── Programmatic open animation ─────────────────────────────────────
//
// The drag-snap already morphs the panel via animateMerge() (sweep the
// webview geometry frame-by-frame, curve stretches then flattens into the
// seam). animateEditorOpen replays that SAME motion when the editor is opened
// by code instead of by a drag; the close is Rust's sweep (panel_animator).
// Native webviews can't be CSS-transitioned — the morph is the rAF loop
// driving set_divider_position().
//
// It degrades gracefully: without the production SVG/DOM (unit tests, or a
// shell with no divider) it skips straight to the end state.

/** True when we have the production DOM needed to render the morph. */
function canAnimateProgrammatic(): boolean {
  return !!bumpSvg && !!dividerElement;
}

/**
 * Animate the editor OPENING: sweep the divider from the left edge out to
 * `targetWidth` (the editor grows into place), the curve swelling over the
 * first half and settling back into the seam over the second. The panel webview is created collapsed by the backend so there's
 * no full-width flash before this runs. Sets the final position directly when
 * animation isn't possible.
 */
export function animateEditorOpen(targetWidth: number): void {
  // With MOSS_RUST_MORPH=1 the Rust tokio-interval morph owns the open
  // sweep — it drives set_divider_position per tick from the app process,
  // immune to rAF occlusion. We must NOT run the rAF loop in parallel or the
  // two clocks will fight each other. Early-return here; the Rust morph writes
  // the final commit itself on its last tick.
  if ((window as unknown as Record<string, unknown>).__MOSS_RUST_MORPH__) {
    return;
  }
  if (!canAnimateProgrammatic()) {
    updateDividerPosition(targetWidth);
    // Degraded jump = the open's end state: COMMIT the target as the split.
    void updateWebviewSizes(targetWidth, true);
    return;
  }

  if (animationFrame) { cancelAnimationFrame(animationFrame); animationFrame = null; }

  const startTime = performance.now();
  const svgHeight = window.innerHeight;
  const centerY = svgHeight / 2;
  accentColor = getComputedStyle(document.documentElement)
    .getPropertyValue('--moss-color-accent').trim() || 'rgb(99,102,241)';
  bumpDirection = 1;

  // Safety net: if rAF is paused (occluded window) the
  // panel would be stuck collapsed at ~1px. `finalize` forces it to the full
  // target width so the editor is never left invisible. It runs exactly once —
  // fired by whichever lands first, the sweep's last frame or the deadline — and
  // is also the single place that writes the final target geometry.
  clearMorphFallback();
  let finalized = false;
  const finalize = (): void => {
    if (finalized) return;
    finalized = true;
    clearMorphFallback();
    if (animationFrame) { cancelAnimationFrame(animationFrame); animationFrame = null; }
    cleanupBumps();
    bumpAmplitude = 0;
    bumpDirection = 0;
    // An open finalizing invalidates any stale merge completion (gen guard);
    // no cancelPending here — finalize itself writes the authoritative target.
    mergeCompletionGen++;
    // Finalize = the morph's end: COMMIT the target as the chosen split.
    void updateWebviewSizes(targetWidth, true);
    updateDividerPosition(targetWidth);
  };
  morphFallbackTimer = setTimeout(finalize, PROGRAMMATIC_ANIM_FALLBACK_MS);

  function renderOpenFrame(amp: number, sigma: number, conseqAmp: number): void {
    const intensity = Math.min(1, amp / BUMP_MAX_AMP);
    showBumpSvgs(svgHeight);
    // Render on the preview side (its left edge IS the divider) so the curve
    // doesn't depend on the freshly-created panel's bump script being ready.
    renderDividerBump(amp, 1, centerY, sigma, svgHeight, intensity);
    renderConsequenceBump(
      conseqAmp, 1, centerY, sigma, svgHeight,
      Math.min(1, conseqAmp / CONSEQUENCE_AMP),
    );
  }

  function tick(): void {
    const elapsed = performance.now() - startTime;
    const t = Math.min(1, elapsed / MERGE_DURATION);
    if (t >= 1) {
      finalize();
      return;
    }
    const eased = t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;

    // Divider sweeps 0 → targetWidth across the whole animation (matches the
    // drag's easeInOutQuad), decelerating into place.
    const sweepPos = eased * targetWidth;
    updateWebviewSizes(Math.max(0, Math.min(targetWidth, sweepPos)));

    // Curve swells 0→1 over the first half, settles 1→0 over the second.
    const swell = t < 0.5 ? eased * 2 : 1 - (eased - 0.5) * 2;
    const amp = swell * (targetWidth * 0.4);
    const sigma = BUMP_SIGMA + svgHeight * (0.5 + swell * 2);
    const conseqAmp = swell * (targetWidth * 0.3);
    renderOpenFrame(amp, sigma, conseqAmp);

    animationFrame = requestAnimationFrame(tick);
  }

  animationFrame = requestAnimationFrame(tick);
}

// ── runPanelSwap — dip-to-background occupant cross-fade ─────────────────────
//
// Covers the action-panel band with a shell-side overlay that fades to
// `--moss-color-bg` while the native occupant swaps behind it,
// then fades out. Native webviews can't CSS-blend; this hides the mount jank.
//
// Reentrancy: always SEQUENTIAL, never abort-mid-swap. A second call
// while a swap is in flight queues behind it (latest-wins: if a third call
// arrives while the second is queued, the second is replaced). The in-flight
// swap always runs to completion — no half-mounted panels, no stuck opaque
// overlay.

/**
 * The single in-flight swap promise. Chained via `swapQueue`.
 *
 * Module-level scope is intentional: there is exactly one action-panel slot per
 * window, so one global queue is correct. An orphaned swap from a destroyed
 * DeployHandler closes over the old `this` (where `shipInProgress` is false), so
 * its `beginSyndicatorLeg` no-ops — safe across handler re-creation.
 */
let swapQueue: Promise<void> = Promise.resolve();

export interface PanelSwapOpts {
  /** Fade-in (0→1) duration ms. Default 160. */
  fadeInMs?: number;
  /** Fade-out (1→0) duration ms. Default 220. */
  fadeOutMs?: number;
}

/**
 * Dip-to-background occupant cross-fade for the action-panel slot.
 *
 * 1. Inserts a shell-side `<div>` over the action-panel band.
 * 2. Fades its opacity 0→1 over `fadeInMs` (ease-in).
 * 3. Calls `swap()` and awaits it to completion behind the opaque overlay.
 * 4. Fades the overlay 1→0 over `fadeOutMs` (ease-out) and removes it.
 *
 * The overlay is `pointer-events:none` and `cursor:default` (never `not-
 * allowed`), so the titlebar controls, ring and lamps stay reachable through it
 * during the transition — see `zTier('--z-modal', ...)` below for where it
 * sits in the stacking scale.
 *
 * Back-to-back calls run sequentially. A guard prevents the overlay
 * from ever getting stuck opaque even if `swap()` throws.
 */
export async function runPanelSwap(
  swap: () => void | Promise<void>,
  opts?: PanelSwapOpts,
): Promise<void> {
  const fadeInMs = opts?.fadeInMs ?? 160;
  const fadeOutMs = opts?.fadeOutMs ?? 220;

  // Strict sequential queue: chain onto the tail so swaps always run one at a
  // time, never concurrently. Each call awaits all prior swaps to complete; the
  // in-flight swap is NEVER cancelled. try/finally in _runSwap guarantees the
  // overlay is always removed, so the queue can never wedge.
  const thisSwap = swapQueue.then(() => _runSwap(swap, fadeInMs, fadeOutMs));
  swapQueue = thisSwap.catch(() => { /* swallow to keep queue alive */ });
  return thisSwap;
}

async function _runSwap(
  swap: () => void | Promise<void>,
  fadeInMs: number,
  fadeOutMs: number,
): Promise<void> {
  // Create the overlay
  const overlay = document.createElement('div');
  overlay.className = 'moss-panel-swap-overlay';
  overlay.style.cssText = [
    'position: fixed',
    'top: 0',
    'left: 0',
    // Cover the action-panel band: from 0 to the preview inset boundary.
    // --preview-width-inset is 0 when untiled; fall back to --action-panel-width
    // (non-tiled mode). Both vars are always px values set on :root.
    'width: var(--preview-width-inset, var(--action-panel-width, 0px))',
    'bottom: 0',
    'background: var(--moss-color-bg)',
    'pointer-events: none',
    'cursor: default',
    `z-index: ${zTier('--z-modal', 50)}`,
    'opacity: 0',
    // Asymmetric transitions: in-class sets the in-curve, out-class the out-curve.
    // We swap the class to get separate easing per direction.
    'will-change: opacity',
  ].join('; ');

  mountOverlay(overlay);

  // Fade IN (0→1)
  await _fade(overlay, 0, 1, fadeInMs, 'ease-in');

  // Call swap() behind the opaque overlay — guard so overlay is always cleaned
  // up even if swap() throws.
  try {
    await swap();
  } finally {
    // Fade OUT (1→0)
    await _fade(overlay, 1, 0, fadeOutMs, 'ease-out');
    if (overlay.parentNode) overlay.parentNode.removeChild(overlay);
  }
}

/** Animate opacity from `from` to `to` over `ms` using `easing`. Returns a
 *  promise that resolves once the transition ends (or the timeout fires, so
 *  the overlay is never left opaque when rAF/transitions are suppressed). */
function _fade(
  el: HTMLElement,
  from: number,
  to: number,
  ms: number,
  easing: string,
): Promise<void> {
  return new Promise<void>((resolve) => {
    // If transitions aren't running (0 ms, or test env with reduced motion),
    // just set the value synchronously.
    if (ms <= 0) {
      el.style.opacity = String(to);
      resolve();
      return;
    }
    const onEnd = (): void => {
      clearTimeout(fallback);
      el.removeEventListener('transitionend', onEnd);
      resolve();
    };
    el.addEventListener('transitionend', onEnd);
    // Safety: if the transition never fires (hidden window, no layout) ensure
    // we still resolve so the overlay is never stuck opaque.
    const fallback = setTimeout(() => {
      el.removeEventListener('transitionend', onEnd);
      el.style.opacity = String(to);
      resolve();
    }, ms + 200);

    // Force a reflow so the starting opacity is painted before we set the
    // transition (otherwise both values collapse into one frame and the
    // transition skips).
    el.style.opacity = String(from);
    el.style.transition = `opacity ${ms}ms ${easing}`;
    // eslint-disable-next-line @typescript-eslint/no-unused-expressions
    el.offsetHeight; // reflow
    el.style.opacity = String(to);
  });
}
