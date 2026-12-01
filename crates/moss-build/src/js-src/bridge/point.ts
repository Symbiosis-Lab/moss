/**
 * The frame's half of pointing at the page.
 *
 * While pointing is on, the pointer picks instead of clicking: hover reports
 * the source owner under it (its target and box) to the shell, which draws the
 * outline and the label above the frame; a click reports the pick and does
 * nothing else; arrow keys walk the owners. A pick pins: the label stays on the
 * picked owner, where its second part can be clicked, while hover goes on
 * outlining other owners; Escape, leaving pointing or another pick ends it. Nothing is drawn in the page: its
 * only marks are a cursor stylesheet and, while pointing, two classes on `<html>`.
 *
 * Pointing is on while Alt is held over the frame, or while the shell's toggle
 * is on, and never while the shell says pointing is unavailable. Alt is read
 * from pointer events, which carry the modifiers whichever document has the
 * keyboard, so a held Alt engages only once the pointer moves over the page:
 * Alt pressed for a chord elsewhere (word moves, typed accents) with the
 * pointer at rest shows nothing. Arrows reach the walk only while the
 * keyboard is in the frame, where Alt with an arrow means nothing else.
 *
 * An owner is an annotated element whose target its nearest annotated ancestor
 * does not carry as well; what it reports is `resolveSourceTargets`'s first.
 */

import { ANNOTATED, resolveSourceTargets, sameTarget, styleOrigin, targetOnNode, type SourceTarget } from "./source-target";

export type Located = Exclude<SourceTarget, { kind: "none" }>;

export interface PointMode {
  /** The shell's toggle. */
  sticky: boolean;
  /** The shell allows pointing at all, by the toggle or a held Alt. */
  available: boolean;
  /** Alt is down, as the last pointer event over the frame saw it. */
  held: boolean;
}

export type PointInput =
  | { kind: "shell"; sticky: boolean; available: boolean }
  /** A pointer event: the one input that can engage a held Alt. */
  | { kind: "pointer"; alt: boolean }
  /** A key event: it can only release Alt, since a pointer at rest is no pointing. */
  | { kind: "key"; alt: boolean }
  /** The frame lost the keyboard or the pointer, so it will not see Alt come up. */
  | { kind: "leave" };

export const pointing = (m: PointMode): boolean => m.available && (m.sticky || m.held);

export function nextMode(m: PointMode, input: PointInput): PointMode {
  switch (input.kind) {
    // The toggle's off message also ends a held Alt: its keyup may have gone to another webview.
    case "shell": return { sticky: input.sticky, available: input.available, held: m.held && !(m.sticky && !input.sticky) };
    case "pointer": return { ...m, held: input.alt };
    case "key": return { ...m, held: m.held && input.alt };
    case "leave": return { ...m, held: false };
  }
}

export type Step = "parent" | "child" | "prev" | "next";

/** A tree whose roots are `children(null)`. */
export interface Tree<N> {
  parent(n: N): N | null;
  children(n: N | null): N[];
}

/** Where a step from `from` lands; at an edge it stays. */
export function walk<N>(tree: Tree<N>, from: N, step: Step): N {
  if (step === "parent") return tree.parent(from) ?? from;
  if (step === "child") return tree.children(from)[0] ?? from;
  const siblings = tree.children(tree.parent(from));
  return siblings[siblings.indexOf(from) + (step === "next" ? 1 : -1)] ?? from;
}

const STEPS: Record<string, Step> = { ArrowUp: "parent", ArrowDown: "child", ArrowLeft: "prev", ArrowRight: "next" };

/** The source places that decide `el`, nearest first; none for chrome or an element no source owns. */
const ownersOf = (el: Element | null): Located[] =>
  resolveSourceTargets(el).filter((t): t is Located => t.kind !== "none");

const annotatedAbove = (n: Element): Element | null => n.parentElement?.closest(ANNOTATED) ?? null;

/** `n` carries a target its nearest annotated ancestor does not carry as well. */
function ownsItself(n: Element): boolean {
  if (n.hasAttribute("data-source-none")) return false;
  const own = targetOnNode(n);
  if (!own) return false;
  const up = annotatedAbove(n);
  const upTarget = up && targetOnNode(up);
  return !upTarget || !sameTarget(own, upTarget);
}

/** The element that carries `el`'s nearest target, or null when nothing owns it. Chrome stops the walk, so the colophon inside a footer is not the footer's. */
export function ownerNode(el: Element | null): Element | null {
  for (let n = el?.closest(ANNOTATED) ?? null; n; n = annotatedAbove(n)) {
    if (n.hasAttribute("data-source-none")) return null;
    if (ownsItself(n)) return n;
  }
  return null;
}

/** The owners in `root`'s document as a tree: each owner's parent is the owner of its parent element. */
export function ownerTree(root: Element): Tree<Element> {
  const parent = (n: Element) => ownerNode(n.parentElement);
  return {
    parent,
    children: (n) => Array.from((n ?? root).querySelectorAll(ANNOTATED)).filter((e) => ownsItself(e) && parent(e) === n),
  };
}

export interface Box { left: number; top: number; width: number; height: number }
export const boxOf = (el: Element): Box => {
  const r = el.getBoundingClientRect();
  return { left: r.left, top: r.top, width: r.width, height: r.height };
};

/** What the hover label needs of an owner: what it is, and where it is drawn. */
const describeOwner = (el: Element) => ({ target: ownersOf(el)[0], rect: boxOf(el) });

const CURSOR_CSS =
  "html.moss-pointing,html.moss-pointing *{cursor:crosshair!important;user-select:none!important;-webkit-user-select:none!important}" +
  "html.moss-pointing.moss-point-inert,html.moss-pointing.moss-point-inert *{cursor:not-allowed!important}";

export function installPoint(win: Window): void {
  const doc = win.document;
  const post = (msg: object) => win.parent.postMessage(msg, "*");
  let mode: PointMode = { sticky: false, held: false, available: true };
  let current: Element | null = null;
  /** The picked owner, with where its style comes from, which only the pinned label's second part uses. */
  let pinned: { el: Element; target: Located | undefined; style: ReturnType<typeof styleOrigin> } | null = null;
  let scrollFrame = 0;

  const style = doc.createElement("style");
  style.textContent = CURSOR_CSS;
  (doc.head ?? doc.documentElement).append(style);

  const marks = (inert: boolean) => {
    const html = doc.documentElement.classList;
    html.toggle("moss-pointing", pointing(mode));
    html.toggle("moss-point-inert", inert && pointing(mode));
  };
  /** The hovered owner, unless it is the pinned one, which `pin` carries. */
  const postHover = () => post({
    type: "moss-point-hover",
    at: current && current !== pinned?.el ? describeOwner(current) : null,
    pin: pinned && { target: pinned.target, rect: boxOf(pinned.el), style: pinned.style },
  });
  const pick = (el: Element) => {
    const target = ownersOf(el)[0];
    current = el;
    pinned = { el, target, style: styleOrigin(el) };
    postHover();
    post({ type: "moss-point-pick", target });
  };

  function apply(input: PointInput): void {
    const was = pointing(mode);
    mode = nextMode(mode, input);
    const now = pointing(mode);
    if (was === now) return;
    marks(false);
    if (!now) current = pinned = null;
    // Entering flashes every owner in view once, so the person sees what can be picked.
    const flash = now ? Array.from(doc.body?.querySelectorAll(ANNOTATED) ?? []).filter(ownsItself).map(boxOf).filter(inView) : [];
    post({ type: "moss-point", on: now, flash });
  }
  const inView = (b: Box) => b.width > 0 && b.height > 0 && b.top < win.innerHeight && b.top + b.height > 0;

  function hover(el: Element | null): void {
    const node = ownerNode(el);
    marks(el !== null && node === null);
    if (node === current) return;
    current = node;
    postHover();
  }

  win.addEventListener("pointermove", (e) => {
    apply({ kind: "pointer", alt: e.altKey });
    if (pointing(mode)) hover(e.target instanceof Element ? e.target : null);
  }, { capture: true, passive: true });

  doc.documentElement.addEventListener("pointerleave", () => {
    apply({ kind: "leave" });
    // Pointing that just ended told the shell, which keeps the label a moment for the pointer to reach it.
    if (current) { current = null; if (pointing(mode)) postHover(); }
  });

  // Window capture runs before the document-capture link interceptor, the viewer guard and site scripts.
  const swallow = (e: MouseEvent) => {
    apply({ kind: "pointer", alt: e.altKey });
    if (!pointing(mode)) return false;
    e.preventDefault();
    e.stopImmediatePropagation();
    return true;
  };
  win.addEventListener("click", (e) => {
    if (!swallow(e)) return;
    current = ownerNode(e.target instanceof Element ? e.target : null);
    if (current) pick(current);
    else postHover();
  }, true);
  win.addEventListener("dblclick", swallow, true);
  win.addEventListener("auxclick", swallow, true);

  win.addEventListener("keydown", (e) => {
    apply({ kind: "key", alt: e.altKey });
    if (e.key === "Escape" && pinned) {
      pinned = null;
      postHover();
      return;
    }
    const step = STEPS[e.key];
    if (!step || !pointing(mode) || !current || !doc.body) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    const next = walk(ownerTree(doc.body), current, step);
    next.scrollIntoView({ block: "nearest" });
    pick(next);
  }, true);
  win.addEventListener("keyup", (e) => apply({ kind: "key", alt: e.altKey }), true);
  win.addEventListener("blur", () => apply({ kind: "leave" }));

  const repost = () => {
    if (!(current || pinned) || scrollFrame) return;
    scrollFrame = win.requestAnimationFrame(() => { scrollFrame = 0; postHover(); });
  };
  win.addEventListener("scroll", repost, { passive: true });
  win.addEventListener("resize", repost, { passive: true });

  win.addEventListener("message", (e: MessageEvent) => {
    // A shell that does not say whether pointing is available leaves it available.
    if (e.source === win.parent && e.data?.type === "moss-point-sticky") apply({ kind: "shell", sticky: e.data.on === true, available: e.data.available !== false });
  });
  // A new document starts with the shell's toggle off; ask for it and for whether pointing is available.
  post({ type: "moss-point-request" });
}
