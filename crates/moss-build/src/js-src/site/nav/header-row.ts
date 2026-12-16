/**
 * header-row.ts — the header that returns on scroll up (`[site].floating_nav`).
 *
 * The build writes one `<header>`. Below the top this script turns its
 * `.main-nav` into a fixed row of 48 px while the header keeps its measured
 * height in the flow, so the page never moves, and focus, listeners and an
 * open panel survive the change: it is the same element. It writes
 * `data-row="shown"` or `"hidden"` on the header (none at the top) and
 * `data-fold` for what left the row so it fits one line. `"sticky"` needs only
 * the stylesheet and the measured height this script writes for anchors.
 * Under `[site].header = "none"` the header has no height: at the top its
 * controls stand on the title's first line, and they decide where the top ends.
 */

import { barPanels } from "./trail/bar-panels";
import { naturalWidth, outerWidth } from "./trail/breadcrumb-fold";
import { mountContents } from "./contents";
import type { Morph } from "./header-morph";
import { firstLine, pageTitle } from "./page-title";
import { siteSheetApplies } from "./sheet";
import { teardownStack } from "./teardown";

/** Scroll movement of this many pixels or fewer does nothing. */
const TOLERANCE = 5;
/** Fired on the document, synchronously, when the header goes back to rest;
 *  nav-split.ts and masthead-fold.ts listen. A literal there too: importing
 *  this module would run it before them. */
const HEADER_REST = "moss-header-rest";
/** Fired when the header has become the row and made its room: the trail
 *  refolds in it, with its last word. */
const HEADER_ROW = "moss-header-row";

const stack = teardownStack();

type MorphChunk = typeof import("./header-morph");
/** The morph is its own chunk, at the URL the build writes on the theme
 *  script only for a site that can show the row; until it arrives the row
 *  snaps between its states. */
let morphChunk: MorphChunk | null = null;
let morphLoading: Promise<void> | null = null;
function loadMorph(): void {
  const src = document.querySelector<HTMLScriptElement>("script[data-header-morph]")?.dataset.headerMorph;
  if (morphLoading || !src) return;
  morphLoading = (import(/* @vite-ignore */ new URL(src, location.href).href) as Promise<MorphChunk>).then(
    (chunk) => void (morphChunk = chunk),
    () => void (morphLoading = null),
  );
}

export function initHeaderRow(): void {
  stack.release();
  const mode = document.body.dataset.headerScroll;
  const header = document.querySelector<HTMLElement>("body > header");
  const nav = header?.querySelector<HTMLElement>(":scope > .main-nav");
  const content = nav?.querySelector<HTMLElement>(".nav-content");
  if (!header || !nav || !content) return;
  mountContents(stack, header, barPanels(stack, content, content));
  const root = document.documentElement;
  if (mode === "sticky") {
    const measure = (): void => root.style.setProperty("--moss-header-height", `${header.offsetHeight}px`);
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(header);
    stack.add(() => {
      ro.disconnect();
      root.style.removeProperty("--moss-header-height");
    });
    return;
  }
  if (mode !== "hide" || getComputedStyle(document.body).writingMode !== "horizontal-tb") return;
  loadMorph();
  const left = content.querySelector<HTMLElement>(".nav-left");
  const fill = header.querySelector<HTMLElement>(".moss-nav-island-progress-fill");
  const icons = header.dataset.header === "none" ? content.querySelector<HTMLElement>(".nav-icons") : null;
  /** What must not jump when the row gives way to the header at rest. */
  const anchor = icons ?? content.querySelector<HTMLElement>(".site-name, .site-logo") ?? content;

  /** `held`: a theme holds the header where it is, so it never becomes the row. */
  type State = "rest" | "shown" | "hidden" | "held";
  let state: State = "rest";
  // The anchor's centre in the row and, at rest, in the page: the row gives
  // way where the two meet. And where the top ends: the header's foot, or
  // the headerless controls'.
  let rowCentre = 0;
  let wordsCentre = 0;
  let iconsFoot = 0;
  // Where the header's foot and the title's last line's foot are in the page.
  let headerFoot = 0;
  let titleFoot = 0;
  let rowHeight = 48;
  const restFoot = (): number => (icons ? iconsFoot - window.scrollY : header!.getBoundingClientRect().bottom);

  /** The headerless controls at the top: the title keeps their width free on
   *  its first line, and they stand centred on that line, written from their
   *  containing block. A page without a title keeps them at the top. */
  function placeAtTitle(box: HTMLElement): void {
    document.body.style.setProperty("--moss-nav-controls", `${box.getBoundingClientRect().width}px`);
    const title = pageTitle();
    const line = title && firstLine(title);
    const parent = box.offsetParent as HTMLElement | null;
    if (!line || !parent) {
      header!.style.removeProperty("--moss-nav-title-line");
      return;
    }
    const top = parent.getBoundingClientRect().top + parent.clientTop;
    header!.style.setProperty("--moss-nav-title-line", `${line.top + line.height / 2 - top}px`);
  }

  /** At rest: the header's fractional height, which it keeps in the flow,
   *  and where its words start and end, which become the row's padding. */
  function measure(): void {
    if (icons) placeAtTitle(icons);
    const box = header!.getBoundingClientRect();
    const words = content!.getBoundingClientRect();
    header!.style.setProperty("--moss-row-flow", `${box.height}px`);
    header!.style.setProperty("--moss-row-start", `${words.left}px`);
    header!.style.setProperty("--moss-row-end", `${root.clientWidth - words.right}px`);
    const top = anchor.getBoundingClientRect();
    wordsCentre = top.top + window.scrollY + top.height / 2;
    iconsFoot = top.bottom + window.scrollY;
    headerFoot = box.bottom + window.scrollY;
    const title = pageTitle();
    const line = title && firstLine(title, true);
    titleFoot = line ? line.bottom + window.scrollY : 0;
    const ground = getComputedStyle(header!).backgroundColor;
    const opaque = !/rgba|transparent/.test(ground) || /,\s*1\)$/.test(ground);
    header!.style.setProperty("--moss-row-ground", opaque ? ground : "var(--moss-color-bg)");
  }

  /** An in-flow element reaches past the content box. Not `scrollWidth`: a
   *  control's invisible 44 px hit area hangs past the end and would count.
   *  An absolute or fixed box (an open panel or sheet) is skipped whole. */
  const overflows = (el: HTMLElement): boolean => {
    const box = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    const start = box.left + el.clientLeft + parseFloat(style.paddingLeft);
    const end = box.left + el.clientLeft + el.clientWidth - parseFloat(style.paddingRight);
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_ELEMENT, (node) =>
      /absolute|fixed/.test(getComputedStyle(node as Element).position)
        ? NodeFilter.FILTER_REJECT
        : NodeFilter.FILTER_ACCEPT,
    );
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const r = (node as Element).getBoundingClientRect();
      if (r.width > 0 && (r.right > end + 1 || r.left < start - 1)) return true;
    }
    return false;
  };
  /** The path's words shrink rather than overflow, so the room the path
   *  needs is read from their natural widths. */
  const pathNeed = (): number =>
    [...left!.children].reduce((sum, el) => {
      if (!(el instanceof HTMLElement) || !el.getClientRects().length) return sum;
      return sum + (el.hasAttribute("data-trail-crumb") ? naturalWidth(el) : outerWidth(el));
    }, 0);

  /** Languages and theme leave first, then the menu words into the menu
   *  button; the path folds itself (masthead-fold.ts) in the room left. */
  function fold(): void {
    const steps: string[] = [];
    const write = (): void => {
      header!.dataset.fold = steps.join(" ");
      header!.toggleAttribute("data-menu-sheet", steps.includes("menu"));
    };
    header!.removeAttribute("data-fold");
    header!.removeAttribute("data-menu-sheet");
    const links = content!.querySelector(".nav-links");
    const words = !!links?.querySelector("a");
    const sheet = words && siteSheetApplies(links!);
    const tight = (): boolean => sheet || overflows(content!) || (!!left && pathNeed() > left.clientWidth + 1);
    if (tight()) {
      steps.push("tools");
      write();
    }
    if (words && tight()) {
      steps.push("menu");
      write();
    }
  }

  /** The row's height when it is fixed to the window at that height; null
   *  when a theme holds it (a transform around the header, `!important` on
   *  its position). */
  function fixedRowHeight(): number | null {
    nav!.style.setProperty("transition", "none");
    nav!.style.setProperty("transform", "none");
    const box = nav!.getBoundingClientRect();
    const fixed = getComputedStyle(nav!).position === "fixed";
    nav!.style.removeProperty("transform");
    // Enter without the slide: the row comes in at its state, then slides.
    void nav!.offsetHeight;
    requestAnimationFrame(() => nav!.style.removeProperty("transition"));
    const height = parseFloat(getComputedStyle(nav!).blockSize);
    return fixed && Math.abs(box.top) <= 1 && Math.abs(box.height - height) <= 1 ? height : null;
  }

  function set(next: State): void {
    if (next === state || state === "held") return;
    if (next === "rest") {
      header!.removeAttribute("data-row");
      header!.removeAttribute("data-fold");
      header!.removeAttribute("data-menu-sheet");
      state = next;
      // The scripts that lay the header out at rest (nav-split, the trail's
      // fold) re-measure now, before anything reads the header's height.
      document.dispatchEvent(new Event(HEADER_REST));
      return;
    }
    if (state === "rest") {
      measure();
      header!.dataset.row = next;
      const height = fixedRowHeight();
      if (height === null) {
        state = "held";
        header!.removeAttribute("data-row");
        return;
      }
      rowHeight = height;
      fold();
      const at = anchor.getBoundingClientRect();
      rowCentre = at.height ? at.top + at.height / 2 - nav!.getBoundingClientRect().top : height / 2;
      document.dispatchEvent(new Event(HEADER_ROW));
      // A control that left the row cannot keep focus.
      const focused = document.activeElement as HTMLElement | null;
      if (focused && header!.contains(focused) && !focused.getClientRects().length) focused.blur();
    }
    header!.dataset.row = next;
    state = next;
  }

  /** The row stays while something in it is open or focused by keyboard. */
  // Focus a key hands back after a press (Escape out of search) is still the
  // mouse's: only Tab makes it the keyboard's again.
  let pressed = false;
  const mustStay = (): boolean =>
    header!.querySelector('[aria-expanded="true"]') !== null || (!pressed && header!.querySelector(":focus-visible") !== null);

  const scrollY = (): number => Math.max(0, Math.min(window.scrollY, root.scrollHeight - root.clientHeight));
  let lastY = scrollY();

  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
  /** The row turns back into the header over the scroll from `zone` to the
   *  top; a header without its own height, one laid over a cover, or one with
   *  a panel open gives way at the flip instead. */
  const morphs = (): boolean =>
    morphChunk !== null && !reduced.matches && !icons && header!.dataset.header !== "over" && !header!.querySelector('[aria-expanded="true"]');
  // From where the title's last line comes out from under the row, or where
  // the header's last part meets the row's line, whichever is lower.
  const zone = (): number => Math.max(wordsCentre - rowCentre, titleFoot - rowHeight, headerFoot - rowHeight / 2);
  let morph: Morph | null = null;
  const endMorph = (): void => {
    morph?.end();
    morph = null;
  };
  /** Under reduced motion the row fades over the header at rest. */
  let fading: HTMLElement | null = null;
  function fadeRow(): void {
    if (!morphChunk) return;
    fading?.remove();
    const standIn = (fading = morphChunk.rowStandIn(header!));
    standIn.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 150 }).finished.then(() => standIn.remove(), () => standIn.remove());
  }

  function onScroll(): void {
    const y = scrollY();
    if (fill) fill.style.inlineSize = `${(y / Math.max(1, root.scrollHeight - root.clientHeight)) * 100}%`;
    // A move of the whole zone in one event is a jump (an anchor, Home, a
    // script): it lands in the end state with no motion.
    const jump = Math.abs(y - lastY) >= zone();
    if (morph) {
      if (!jump && y > 0 && y <= zone()) {
        morph.seek(y);
        lastY = y;
        return;
      }
      endMorph();
      if (!jump && y > 0) {
        set("shown");
        lastY = y;
        return;
      }
    }
    const flip = morphs() ? zone() : wordsCentre - rowCentre;
    if (state === "shown" && !jump && y <= flip && lastY > flip && morphs()) {
      morph = morphChunk!.beginMorph(header!, zone(), rowHeight, () => set("rest"));
      morph.seek(y);
    } else if (state !== "rest" && y <= flip) {
      if (state === "shown" && reduced.matches) fadeRow();
      set("rest");
    } else if (state === "rest") {
      if (restFoot() <= 0) set("hidden");
    } else if (y < lastY - TOLERANCE) {
      set("shown");
    } else if (y > lastY + TOLERANCE) {
      if (!mustStay()) set("hidden");
    } else {
      return;
    }
    lastY = y;
  }

  function relayout(): void {
    endMorph();
    if (state === "rest" || state === "held") return measure();
    const was = state;
    set("rest");
    set(was);
  }

  measure();
  onScroll();
  stack.on(window, "scroll", onScroll, { passive: true });
  stack.on(header, "pointerdown", () => (pressed = true));
  stack.on(document, "keydown", (e) => {
    if ((e as KeyboardEvent).key === "Tab") pressed = false;
  });
  stack.on(window, "resize", relayout, { passive: true });
  stack.on(header, "focusin", () => {
    if (state === "hidden") set("shown");
  });
  // The promise outlives this wiring: a later morph must not wake it.
  let live = true;
  document.fonts?.ready.then(() => live && relayout());
  stack.add(() => {
    live = false;
    endMorph();
    fading?.remove();
    for (const name of ["data-row", "data-fold", "data-menu-sheet"]) header.removeAttribute(name);
    for (const name of ["--moss-row-flow", "--moss-row-start", "--moss-row-end", "--moss-row-ground", "--moss-nav-title-line"]) {
      header.style.removeProperty(name);
    }
    document.body.style.removeProperty("--moss-nav-controls");
    fill?.style.removeProperty("inline-size");
  });
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", initHeaderRow);
} else {
  initHeaderRow();
}
document.addEventListener("moss-morph-patched", initHeaderRow);
