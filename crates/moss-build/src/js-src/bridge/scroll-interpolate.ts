// Pure geometry for editor→preview line-based scroll sync.
//
// Extracted so the real bridge code path is unit-tested directly (the bridge
// itself is an injected IIFE that can't be imported in jsdom). See
// __tests__/iframe-bridge-scroll-sync.test.ts.

import { linesOf } from './source-target';

/**
 * Absolute document scrollTop to place a source line that falls BETWEEN two
 * annotated elements — `best` (the nearest annotated line ≤ target) and `next`
 * (the nearest annotated line > target).
 *
 * The span MUST be the visual distance between the two anchors
 * (`nextTop - bestTop`), NOT `best`'s own height. An UNannotated tall block —
 * e.g. an `![[folder-to-site.html]]` HTML embed rendered as a full-width 16:9
 * iframe with no `data-source-line` — can sit in the gap between the two
 * anchors. Using `best.offsetHeight` (a ~40px paragraph) as the span then
 * grossly under-measures the real ~450px distance, so the target lands just
 * below `best`, never crossing the iframe. That undershoot parks the preview
 * near the top of the region; combined with the preview→editor echo it drives a
 * top↔bottom scroll oscillation. Spanning `nextTop - bestTop` walks across the
 * iframe correctly.
 *
 * All inputs are in the same coordinate space: `scrollY` = current
 * `window.scrollY`; `bestTop`/`nextTop` = `getBoundingClientRect().top`
 * (viewport-relative) of the two anchors.
 *
 * @param scrollY  current window.scrollY
 * @param bestTop  viewport-relative top of the `best` anchor
 * @param nextTop  viewport-relative top of the `next` anchor
 * @param fraction (targetLine - bestLine) / (nextLine - bestLine), in [0, 1]
 */
export function interpolatedScrollTop(
  scrollY: number,
  bestTop: number,
  nextTop: number,
  fraction: number,
): number {
  // Guard a degenerate/inverted anchor pair (next visually at or above best):
  // fall back to landing at `best` rather than scrolling upward past it.
  const span = Math.max(0, nextTop - bestTop);
  return scrollY + bestTop + span * fraction;
}

/**
 * Is a caret-driven sync target already on screen, close enough that moving the
 * page would be a twitch rather than a service?
 *
 * The caret half of editor→preview sync fires on every keystroke. Centring the
 * target each time would make the preview jitter continuously while the author
 * typed — worse than a preview that never followed at all. So the editor asks
 * with `onlyIfOffscreen`, and this decides: the editor cannot, because it has
 * no idea what the preview is showing.
 *
 * The band is deliberately generous. Anything in the middle 70% counts as
 * already showing; only a target at the very edge, or off screen, is worth a
 * scroll. A narrow band would re-centre constantly as the caret drifted down a
 * paragraph — the same twitch, arriving more slowly.
 *
 * Scroll-driven syncs never consult this. There, continuous tracking IS the
 * feature.
 *
 * @param top             viewport-relative `getBoundingClientRect().top` of the target
 * @param viewportHeight  `window.innerHeight`
 */
export function isAlreadyShowing(top: number, viewportHeight: number): boolean {
  const margin = viewportHeight * QUIET_BAND;
  return top >= margin && top <= viewportHeight - margin;
}

/** Fraction of the viewport at each edge that does NOT count as "showing". */
export const QUIET_BAND = 0.15;

/**
 * Viewport fraction of the sync "focus line" (0 = top, 0.5 = centre). The
 * editor anchors the same source line at the same fraction of its own
 * viewport, so the two values must stay equal.
 */
export const FOCUS_FRACTION = 0.5;

/** Sub-pixel scroll positions and elastic overscroll mean scrollY may not be
 *  exactly 0 at the top; 4px is below any visible chrome and above rounding
 *  error in WKWebView. The editor uses the same threshold for its own top. */
const TOP_THRESHOLD = 4;
/** Symmetric slack for the bottom edge. */
const BOTTOM_THRESHOLD = 4;

/**
 * The annotated blocks either side of a line of `file` (null: the page):
 * `best`, the first with the nearest line at or before it, and `next`, the
 * first after it. Lines are `linesOf(doc, file)`'s, so on the page a block
 * embedded from another file stands at its embed's line, never at its own.
 */
export function anchorsAround(doc: Document, targetLine: number, file: string | null = null): { best: Element | null; bestLine: number; next: Element | null; nextLine: number } {
  let best: Element | null = null;
  let bestLine = 0;
  let next: Element | null = null;
  let nextLine = Infinity;
  for (const { el, line } of linesOf(doc, file)) {
    if (line <= targetLine && line > bestLine) {
      bestLine = line;
      best = el;
    }
    if (line > targetLine && line < nextLine) {
      nextLine = line;
      next = el;
    }
  }
  return { best, bestLine, next, nextLine };
}

/** Where the preview is: the source line at its focus line, plus the two edge
 *  signals the editor honours before the line. */
export interface ScrollPosition {
  line: number;
  atTop: boolean;
  atBottom: boolean;
}

/**
 * Read where the preview is, the same way whether the user just scrolled it or
 * the editor is asking because it opened.
 *
 * `line` is the page's line (see `anchorsAround`) of the annotated element ON
 * the focus line — the last one whose top is at or above it — so the editor
 * aligns that line at its own focus line. Above
 * every annotation (near the page top) the topmost visible one stands in; with
 * none at all it is 0, or 1 at the very top, where `atTop` is what the editor
 * actually acts on.
 *
 * `atTop` and `atBottom` stand for the header and footer, which carry no line.
 * A generated tail can scroll past every authored block. Report no line and no
 * edge there, so reading an archive never pulls the editor to a file edge.
 */
export function readScrollPosition(win: Window): ScrollPosition {
  const doc = win.document;
  const focusY = win.innerHeight * FOCUS_FRACTION;
  let focusElTop = -Infinity;
  let topElTop = Infinity;
  let focusLine = 0;
  let topLine = 0;
  for (const { el, line } of linesOf(doc, null)) {
    const top = el.getBoundingClientRect().top;
    if (top <= focusY && top > focusElTop) {
      focusElTop = top;
      focusLine = line;
    }
    if (top >= -10 && top < topElTop) {
      topElTop = top;
      topLine = line;
    }
  }
  if (authoredBottom(doc) <= 0) return { line: 0, atTop: false, atBottom: false };
  const atTop = win.scrollY < TOP_THRESHOLD;
  const maxScroll = doc.documentElement.scrollHeight - win.innerHeight;
  const atBottom = win.scrollY >= maxScroll - BOTTOM_THRESHOLD;
  let line = focusLine || topLine;
  if (atTop && line === 0) line = 1;
  return { line, atTop, atBottom };
}

/** Viewport-relative bottom of the page's last rendered authored block, or Infinity when it has none. */
function authoredBottom(doc: Document): number {
  const bottoms = linesOf(doc, null)
    .map(({ el }) => el.getBoundingClientRect())
    .filter(({ height }) => height > 0)
    .map(({ bottom }) => bottom);
  return bottoms.length ? Math.max(...bottoms) : Infinity;
}

/** What the editor asks of the preview beside the line: the two edges, and for
 *  a caret move, to stay put when the line already shows. */
export interface ScrollRequest {
  atTop: boolean;
  atBottom: boolean;
  onlyIfOffscreen: boolean;
}

/**
 * Scroll `win` so source line `targetLine` sits at its focus line, as the editor
 * asks. The app's preview runs this through its bridge and the docs' window
 * runs it on its own preview pane, so the two follow the editor the same way.
 *
 * `atTop` wins over `atBottom`, so a page too short to scroll goes to its top.
 * `atBottom` follows the end of the file. The requested line can fall short
 * since the editor's top visible line comes before its last. A caret move or a
 * restore after a reload (`onlyIfOffscreen`) leaves the page where it is when it
 * already rests at the edge asked for or shows the line, or the page would
 * twitch on every keystroke (QUIET_BAND).
 *
 * `line` is the anchor matched (0 at the top, -1 at the end); `scrolled` says
 * the page moved, which is when the bridge mutes the echo of its own scroll.
 */
export function scrollToSourceLine(win: Window, targetLine: number, request: ScrollRequest): { line: number; scrolled: boolean } {
  let maxTop = Math.max(0, win.document.documentElement.scrollHeight - win.innerHeight);
  if (request.atBottom && !request.atTop) {
    // A generated listing can extend far past the last authored block. When the
    // page's end would leave that block above the quiet band, stop with it at
    // the focus line instead.
    const bottom = win.scrollY + authoredBottom(win.document);
    if (bottom - maxTop < win.innerHeight * QUIET_BAND) {
      maxTop = Math.max(0, bottom - win.innerHeight * FOCUS_FRACTION);
    }
  }
  const { best, bestLine, next, nextLine } = anchorsAround(win.document, targetLine);
  if (request.onlyIfOffscreen) {
    // Already where the edge asked for, or showing the line: nothing to do.
    const atEdge = request.atTop ? win.scrollY <= 0 : request.atBottom && Math.abs(win.scrollY - maxTop) <= 1;
    if (atEdge || (best && isAlreadyShowing(best.getBoundingClientRect().top, win.innerHeight))) return { line: bestLine, scrolled: false };
  }
  if (request.atTop) {
    win.scrollTo({ top: 0, behavior: 'smooth' });
    return { line: 0, scrolled: true };
  }
  if (request.atBottom) {
    win.scrollTo({ top: maxTop, behavior: 'smooth' });
    return { line: -1, scrolled: true };
  }
  if (!best) return { line: bestLine, scrolled: false };
  // Never scrollIntoView({block:'center'}): it centres inside the scrollport
  // minus the root's scroll-padding, not at FOCUS_FRACTION of the viewport.
  let top = best.getBoundingClientRect().top + win.scrollY;
  if (next && targetLine > bestLine && nextLine > bestLine) {
    // The span runs to the next anchor's top, not best's own height, so an
    // unannotated tall block between them (an embed) is crossed rather than
    // undershot, which would bounce the page between top and bottom.
    const fraction = (targetLine - bestLine) / (nextLine - bestLine);
    top = interpolatedScrollTop(win.scrollY, best.getBoundingClientRect().top, next.getBoundingClientRect().top, fraction);
  }
  win.scrollTo({ top: Math.max(0, top - win.innerHeight * FOCUS_FRACTION), behavior: 'smooth' });
  return { line: bestLine, scrolled: true };
}

/**
 * Whether a scroll in this page is the reader's: a wheel, a touch, a key or a
 * press (a scrollbar drag is one) came with it. The restore after a load, a
 * layout shift and a smooth scroll the editor asked for all scroll with none of
 * these, so a scroll report that says nothing else cannot claim the place.
 */
const INPUT_TYPES = ["wheel", "touchstart", "touchmove", "keydown"] as const;
/** How long after the last input a scroll still counts as its result, in ms: momentum and a key's smooth scroll. */
export const INPUT_REACH_MS = 600;

export interface ReaderInput {
  /** A scroll now is the reader's. */
  isHand(): boolean;
  /** The reader has acted since `time` (`Date.now()` ms), or a press is held. */
  since(time: number): boolean;
  touch(): void;
}

export function trackReaderInput(win: Window): ReaderInput {
  let last = 0;
  let pressed = false;
  const touch = () => { last = Date.now(); };
  const opts = { capture: true, passive: true } as const;
  for (const type of INPUT_TYPES) win.addEventListener(type, touch, opts);
  // A press is held while the buttons say so; the release can be swallowed (a native menu, a scrollbar
  // drag), and the next event says the truth. A mouse only crossing the page is no input.
  const buttons = (event: Event) => {
    const was = pressed;
    pressed = ((event as PointerEvent).buttons ?? 0) !== 0;
    if (pressed || was || event.type !== "pointermove") touch();
  };
  for (const type of ["pointerdown", "pointermove", "pointerup", "pointercancel"]) win.addEventListener(type, buttons, opts);
  win.addEventListener("contextmenu", () => { pressed = false; touch(); }, opts);
  return {
    isHand: () => pressed || Date.now() < last + INPUT_REACH_MS,
    since: (time) => pressed || last > time,
    touch,
  };
}
