/**
 * nav-split.ts: when a breadcrumb trail runs out of room, the trail keeps the
 * toggles beside it on row 1 and the links take row 2 alone.
 *
 * The toggles (search, language, theme) are tools for the whole page, so they
 * keep the corner the one-row masthead gives them; only the navigation moves.
 * The markup puts them first, and focus follows the markup on every page:
 * skip link, toggles, name or trail, menu button, links. moss's own masthead
 * with a plain site name needs nothing from here above the hamburger range,
 * unless a word of the name is wider than the row (`data-nav-break`): site.css
 * floats the toggles and the name wraps beside them from the first paint. A page with a stylesheet of its own carries `data-nav-themed` from
 * the build and keeps the flex row instead, measured and split like a trail.
 *
 * A theme that flattens `.nav-right` (`display: contents`) or holds
 * `.nav-content` to one row (`flex-wrap: nowrap`) lays the masthead out
 * itself. Such a masthead gets `data-nav-owned`, which takes it out of the
 * float, and is measured like a trail's: flattened, it gets only
 * `data-nav-flat`, which lets a plain name wrap as the theme's white-space
 * says; held to one row, the links that do not fit scroll inline in it
 * (`data-nav-scroll`) where a trail would split.
 *
 * A trail is laid in a flex row (trail | links | toggles), and flex wrapping
 * cannot lift the toggles back up once the links wrap. So this module
 * measures. When the one-row layout no longer fits, it sets `data-nav-split`
 * on `.nav-content`, and site.css places the trail, toggles and links on a
 * grid. On a phone (site.css sets `--moss-nav-phone`), before splitting it
 * tries a tighter single row: `data-nav-compact` draws the gaps in, and the
 * masthead splits only if that still overflows. Wider, a near-fit splits at
 * once. A plain name whose longest word does not fit beside the toggles gets
 * `data-nav-split="stack"`, the toggles on a row between the name and links.
 *
 * In the hamburger range (≤20rem) the links are an overlay and the name stays
 * beside the menu button and toggles while it reasonably can. A plain name
 * wraps there (site.css); past two lines, `data-nav-stack` gives it its
 * one-line width back and the controls go below. A breadcrumb trail is split
 * beside them while its most-folded form fits, and otherwise keeps the
 * shipped wrap, with the controls below.
 *
 * Every measured input is the same in every mode, so a decision cannot
 * oscillate: the link and toggle widths are fixed boxes, the column gap is
 * re-read after each mode is applied, a breadcrumb trail is measured on a
 * copy (its live crumbs fold to fit whatever room the split leaves), and the
 * name's lines are counted with the stack cleared. Sizes are read on the
 * masthead's inline axis; on a vertical page its physical width is its block
 * size, which the split itself changes. A theme that keeps `.nav-right` a box
 * gets the plain wrap from the split's grid. With JS off nothing here runs: a
 * trail shares row 1 with the links it fits beside and the toggles end the
 * last row. site.css holds a trail's two rows at the toggles' height, so the
 * split this makes after the first paint moves only the links and toggles.
 */

import { isVertical } from "../writing-mode";
import { teardownStack } from "./teardown";
import { readOwned, setMode, type Mode } from "./nav-owned";

/** Widths (px) of everything a one-row masthead has to seat. */
export interface RowWidths {
  /** The row on offer: `.nav-content`'s content box. */
  container: number;
  /** The site name, or the whole breadcrumb trail, at its natural width. */
  name: number;
  /** The link set laid on one line: link widths + link gaps. */
  links: number;
  /** The toggle cluster (its buttons are fixed boxes; no flex growth). */
  icons: number;
  /** `.nav-content`'s column gap, before the links. */
  gap: number;
  /** The gap before the toggles: their parent's, which is `.nav-right` on a themed masthead. */
  iconsGap: number;
}

/**
 * Would `name | links | toggles` fit on one row? Pure so the decision is
 * testable without layout. The widths are fractional, as flex lays them out,
 * and flex wraps at any overflow: a slack of a whole pixel accepted rows that
 * then wrapped. 0.01px absorbs only float error in the sum.
 */
export function oneRowFits(w: RowWidths): boolean {
  return w.name + w.links + w.icons + w.gap + w.iconsGap <= w.container + 0.01;
}

/** `el`'s border box along the masthead's inline axis, unrounded. */
function inlineSize(el: HTMLElement, vertical: boolean): number {
  const r = el.getBoundingClientRect();
  return vertical ? r.height : r.width;
}

/** `el`'s content box along the masthead's inline axis, unrounded. */
function contentSize(el: HTMLElement, vertical: boolean): number {
  const s = getComputedStyle(el);
  const edges = vertical
    ? [s.paddingTop, s.paddingBottom, s.borderTopWidth, s.borderBottomWidth]
    : [s.paddingLeft, s.paddingRight, s.borderLeftWidth, s.borderRightWidth];
  return edges.reduce((room, edge) => room - (parseFloat(edge) || 0), inlineSize(el, vertical));
}

/** Everything the previous `initNavSplit()` bound, undone on the next call. */
const stack = teardownStack();
const { on } = stack;

/**
 * A breadcrumb trail's extent, read from a max-content copy beside it, out of
 * flow and invisible, and removed at once. `"natural"`: every crumb, nothing
 * folded or ellipsised. `"folded"`: the least the fold can leave, which is the
 * site name, the `…` when there are middles to fold, and the last crumb at its
 * CSS minimum.
 */
export function trailSize(
  navLeft: HTMLElement,
  size: (el: HTMLElement) => number,
  form: "natural" | "folded",
): number {
  const copy = navLeft.cloneNode(true) as HTMLElement;
  const crumbs = [...copy.querySelectorAll<HTMLElement>("[data-trail-crumb]")];
  const middles = form === "folded" ? crumbs.slice(1, -1) : [];
  if (middles.length === 0) {
    copy.querySelectorAll(".moss-breadcrumb-more, [data-trail-more-separator]").forEach((el) => el.remove());
  }
  middles.forEach((crumb) => {
    crumb.nextElementSibling?.remove();
    crumb.remove();
  });
  copy.querySelectorAll("[hidden]").forEach((el) => el.removeAttribute("hidden"));
  const liveCrumbs = navLeft.querySelectorAll<HTMLElement>("[data-trail-crumb]");
  const last = crumbs[crumbs.length - 1];
  if (form === "folded" && last && liveCrumbs.length > 0) {
    const floor = getComputedStyle(liveCrumbs[liveCrumbs.length - 1]).minInlineSize;
    last.style.cssText = `flex:none;overflow:hidden;inline-size:${parseFloat(floor) || 0}px`;
  }
  copy.setAttribute("aria-hidden", "true");
  copy.style.cssText = "position:absolute;visibility:hidden;inline-size:max-content;overflow:visible;flex:none";
  navLeft.after(copy);
  const extent = size(copy);
  copy.remove();
  return extent;
}

/** How many lines the name's text runs to: rects whose block extents overlap share a line. */
export function lineCount(extents: Array<[number, number]>): number {
  let lines = 0;
  let end = -Infinity;
  for (const [start, stop] of [...extents].sort((a, b) => a[0] - b[0])) {
    if (start >= end - 1) {
      lines += 1;
      end = stop;
    } else {
      end = Math.max(end, stop);
    }
  }
  return lines;
}

function nameLines(name: HTMLElement, vertical: boolean): number {
  const range = document.createRange();
  range.selectNodeContents(name);
  const extents = [...range.getClientRects()]
    .filter((r) => (vertical ? r.width : r.height) > 0)
    .map((r): [number, number] => (vertical ? [r.left, r.right] : [r.top, r.bottom]));
  return lineCount(extents);
}

/** `el`'s column gap; `normal` is none in a flex row or grid. */
function columnGap(el: Element): number {
  return parseFloat(getComputedStyle(el).columnGap) || 0;
}

export function initNavSplit(): void {
  stack.release();

  const navContent = document.querySelector<HTMLElement>(".nav-content");
  if (!navContent) return;

  const navLeft = navContent.querySelector<HTMLElement>(".nav-left");
  const siteName = navLeft?.querySelector<HTMLElement>(".site-name");
  const links = navContent.querySelector<HTMLElement>(".nav-links");
  const icons = navContent.querySelector<HTMLElement>(".nav-icons");
  const hamburger = navContent.querySelector<HTMLElement>(".mobile-menu-button");

  // A masthead with no link set has nothing to move; who lays it out still
  // stands, as the inline read before the first paint decided it. It is read
  // once: a theme that flattens only below some width is not followed here.
  if (!navLeft || !siteName || !links || !icons || links.children.length === 0) {
    readOwned(navContent);
    return;
  }
  const trail = navLeft.querySelector(".breadcrumb-segment") !== null;

  function layout(): void {
    // The row (header-row.ts) lays the header out itself; a split measured
    // in it would outlive it. The header's return to rest re-runs this.
    if (navContent!.closest("header[data-row]")) return;
    const vertical = isVertical(navContent!);
    const size = (el: HTMLElement) => inlineSize(el, vertical);
    // Read at each call: tightening the phone gaps narrows them.
    const room = () => contentSize(navContent!, vertical);
    const gap = () => columnGap(navContent!);
    const fits = (name: number, linkRow: number) =>
      oneRowFits({
        container: room(),
        name,
        links: linkRow,
        icons: size(icons!),
        gap: gap(),
        iconsGap: columnGap(icons!.parentElement!),
      });
    const { owned, flattened } = readOwned(navContent!);
    const mode = (m: Mode, value?: string) => setMode(navContent!, m, owned, value);
    // Where the menu button shows (≤20rem, or wider where a theme shows it)
    // the links are its overlay panel, not a row: the button stands in for them.
    if (hamburger && getComputedStyle(hamburger).display !== "none") {
      if (trail) {
        if (fits(trailSize(navLeft!, size, "folded"), size(hamburger))) mode("split");
      } else if (nameLines(siteName!, vertical) > 2) {
        mode("stack");
      }
      return;
    }
    // Flattened, the links and toggles are already siblings of the name or
    // trail, and the split would only undo that.
    if (flattened) {
      mode("flat");
      return;
    }
    // Otherwise a plain name floats beside the toggles in CSS alone (site.css),
    // and links that do not fit beside its last line drop below it. Its words
    // stay whole there, so one wider than the row is told to break.
    if (!trail && !owned && !navContent!.hasAttribute("data-nav-themed")) {
      const widest = room() + 1;
      if ([...siteName!.getClientRects()].some((r) => (vertical ? r.height : r.width) > widest)) mode("break");
      return;
    }
    const fitsOneRow = (): boolean => {
      const linkGap = columnGap(links!);
      const linkWidths = [...links!.children].map((child) => size(child as HTMLElement));
      return fits(
        trail ? trailSize(navLeft!, size, "natural") : size(siteName!),
        linkWidths.reduce((sum, w) => sum + w, 0) + linkGap * (linkWidths.length - 1),
      );
    };
    // Full spacing, then (on a phone) tight gaps, then two rows.
    if (fitsOneRow()) return;
    if (getComputedStyle(navContent!).getPropertyValue("--moss-nav-phone").trim() === "1") {
      mode("compact");
      if (fitsOneRow()) return;
    }
    // A one-row theme has no room for a second: its links scroll in the row.
    mode(owned ? "scroll" : "split");
    if (trail || owned) return;
    // The name's column never goes under its longest word, so a word too long
    // for the room pushes the toggles past the row's end: they take their own
    // row. The column fills the room exactly otherwise; a pixel covers rounding.
    if (size(navLeft!) + gap() + size(icons!) > room() + 1) mode("split", "stack");
  }

  // The masthead resizes with the window and with the font arriving; the
  // observer catches container changes, `fonts.ready` catches the swap from
  // fallback metrics that the container never feels.
  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(layout);
    ro.observe(navContent);
    stack.add(() => ro.disconnect());
  }
  on(window, "resize", layout, { passive: true });
  on(document, "moss-header-rest", layout);
  document.fonts?.ready.then(layout).catch(() => {});

  layout();
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", initNavSplit);
} else {
  initNavSplit();
}

// A preview rebuild morphs the page in place rather than reloading it, so the
// nav can be replaced by nodes none of the listeners above have seen.
document.addEventListener("moss-morph-patched", initNavSplit);
