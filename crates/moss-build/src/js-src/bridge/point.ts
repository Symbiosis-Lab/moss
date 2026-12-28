/**
 * The frame's half of pointing at the page.
 *
 * While pointing is available (the shell says so while the editor is open)
 * Alt-hover reports the source owner under the pointer (its target and box) to the
 * shell, which draws the outline and the label above the frame, and a plain
 * click on content the page gives no click of its own reports a pick: the
 * editor's caret goes to that line, and nothing is written. Links, controls and
 * anything else interactive keep their click; Alt-click picks any of them, and
 * is the only click that is swallowed whole. A click that ends a drag with text
 * selected is no pick. Only an Alt pick pins the label on the owner, where
 * its second part can be clicked, while Alt-hover goes on outlining other owners;
 * Escape, the editor closing or another pick ends it. Alt with the arrow keys
 * walks the owners from the pick or the hover.
 *
 * The shell also gives the editor's caret line; the frame flashes the background
 * of the element that line produced.
 *
 * Alt is read from pointer events, which carry the modifiers whichever
 * document has the keyboard, so a held Alt engages only once the pointer moves
 * over the page. An owner is an annotated element whose target its nearest
 * annotated ancestor does not carry as well; what it reports is
 * `resolveSourceTargets`'s first.
 */

import { anchorsAround } from "./scroll-interpolate";
import { ANNOTATED, fileOf, resolveSourceTargets, sameTarget, styleOrigin, targetOnNode, type SourceTarget } from "./source-target";

export type Located = Exclude<SourceTarget, { kind: "none" }>;

export interface PointMode {
  /** The shell allows pointing: the editor is open and preview features are on. */
  available: boolean;
  /** Alt is down, as the last pointer event over the frame saw it. */
  held: boolean;
}

export type PointInput =
  | { kind: "shell"; available: boolean }
  /** A pointer event: the one input that can engage a held Alt. */
  | { kind: "pointer"; alt: boolean }
  /** A key event: it can only release Alt, since a pointer at rest is no pointing. */
  | { kind: "key"; alt: boolean }
  /** The frame lost the keyboard or the pointer, so it will not see Alt come up. */
  | { kind: "leave" };

export const pointing = (m: PointMode): boolean => m.available;
/** Alt is held while pointing: every element can be picked, and the cursor says so. */
export const widened = (m: PointMode): boolean => m.available && m.held;

export function nextMode(m: PointMode, input: PointInput): PointMode {
  switch (input.kind) {
    case "shell": return { ...m, available: input.available };
    case "pointer": return { ...m, held: input.alt };
    case "key": return { ...m, held: m.held && input.alt };
    case "leave": return { ...m, held: false };
  }
}

const INTERACTIVE = [
  "a[href]", "button", "input:not([type=hidden])", "select", "textarea", "label", "summary",
  "video[controls]", "audio", "iframe", "embed", "object", "[contenteditable]:not([contenteditable=false])",
  ...["button", "link", "menuitem", "menuitemcheckbox", "menuitemradio", "tab", "checkbox", "radio", "switch", "option", "slider", "spinbutton", "textbox", "searchbox", "combobox", "treeitem"].map((r) => `[role=${r}]`),
].join(",");

/**
 * HTML's interactive content, as the page's own click goes to it: a plain click
 * on it is not a pick. So is anything the page shows as clickable (a pointer
 * cursor) without native semantics, such as a country on the map. A focusable
 * scroller or folded callout is not: its text is plain content. A picture the
 * viewer script took (`data-viewer`) is the exception: the preview already
 * withholds that click from the viewer.
 */
export const isInteractive = (el: Element | null): boolean => {
  const hit = el?.closest(INTERACTIVE);
  if (hit) return !hit.hasAttribute("data-viewer");
  return el != null && el.ownerDocument.defaultView?.getComputedStyle(el).cursor === "pointer";
};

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

/** The last line an owner or element covers: a range's end, a block's end, else its own line. */
const endLine = (n: Element): number => {
  const t = targetOnNode(n);
  return t?.kind === "body-range" ? t.endLine : t?.kind === "body-line" ? t.endLine ?? t.line : 0;
};

/** The owner that produced source line `line` of `file` (null: the page's own file), or null when no element did. */
export function ownerOfLine(doc: Document, line: number, file: string | null): Element | null {
  const { best, bestLine } = anchorsAround(doc, line, file);
  // An embed carries its host line in the page and its own lines inside it.
  if (best && fileOf(best) !== file) return bestLine === line ? ownerNode(best) : null;
  for (let n = best; n && fileOf(n) === file; n = annotatedAbove(n)) {
    if (endLine(n) >= line) return ownerNode(n);
  }
  return null;
}

// During a rebuild a repeated paragraph can match at the wrong address.
function uniqueRenderedText(doc: Document, line: number): string | undefined {
  const owner = ownerOfLine(doc, line, null);
  const normalized = (el: Element) => el.textContent?.trim().replace(/\s+/g, " ");
  if (!owner) return;
  const text = normalized(owner);
  if (!text) return;
  for (const other of doc.querySelectorAll(ANNOTATED)) {
    if (owner.contains(other) || other.contains(owner) || fileOf(other) !== null) continue;
    if (normalized(other) === text) return;
  }
  return text;
}

export function installPoint(win: Window): void {
  const doc = win.document;
  const post = (msg: object) => win.parent.postMessage(msg, "*");
  let editorOpen = false;
  let mode: PointMode = { available: false, held: false };
  let current: Element | null = null;
  // Option-arrow walking can start at a plain pick.
  let plainPick: Element | null = null;
  let pinned: { el: Element; target: Located | undefined; style: ReturnType<typeof styleOrigin> } | null = null;
  let flashed: Element | null = null;
  let timer: number | undefined;
  const clearFlash = () => {
    win.clearTimeout(timer);
    flashed?.classList.remove("moss-fm-flash");
    flashed = null;
  };
  let scrollFrame = 0;

  const style = doc.createElement("style");
  style.textContent = CURSOR_CSS;
  (doc.head ?? doc.documentElement).append(style);

  const marks = (inert: boolean) => {
    const html = doc.documentElement.classList;
    html.toggle("moss-pointing", widened(mode));
    html.toggle("moss-point-inert", inert && widened(mode));
  };
  /** The hovered owner, unless it is the pinned one, which `pin` carries. */
  const postHover = () => post({
    type: "moss-point-hover",
    at: current && current !== pinned?.el ? describeOwner(current) : null,
    pin: pinned && { target: pinned.target, rect: boxOf(pinned.el), style: pinned.style },
  });
  const pick = (el: Element, inspect: boolean) => {
    const target = ownersOf(el)[0];
    current = widened(mode) ? el : null;
    pinned = inspect ? { el, target, style: styleOrigin(el) } : null;
    plainPick = pinned ? null : el;
    clearFlash();
    postHover();
    post({ type: "moss-point-pick", target });
  };

  function apply(input: PointInput): void {
    const was = mode;
    mode = nextMode(mode, input);
    if (widened(was) !== widened(mode)) {
      marks(false);
      if (!widened(mode) && current) {
        current = null;
        postHover();
      }
    }
    if (was.available === mode.available) return;
    if (!mode.available) current = pinned = plainPick = null;
    post({ type: "moss-point", on: mode.available });
  }

  function hover(el: Element | null): void {
    const node = ownerNode(el);
    marks(el !== null && node === null);
    if (node === current) return;
    current = node;
    postHover();
  }

  win.addEventListener("pointermove", (e) => {
    apply({ kind: "pointer", alt: e.altKey });
    if (widened(mode)) hover(e.target instanceof Element ? e.target : null);
  }, { capture: true, passive: true });

  doc.documentElement.addEventListener("pointerleave", () => apply({ kind: "leave" }));

  // Window capture runs before the document-capture link interceptor, the viewer guard and site scripts.
  const altOnly = (e: MouseEvent) => {
    apply({ kind: "pointer", alt: e.altKey });
    if (!pointing(mode) || !e.altKey) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  };
  win.addEventListener("click", (e) => {
    apply({ kind: "pointer", alt: e.altKey });
    if (!pointing(mode)) { clearFlash(); return; }
    const el = e.target instanceof Element ? e.target : null;
    // The page's own click, or the end of a drag that selected text, is no pick.
    if (!e.altKey && (isInteractive(el) || win.getSelection()?.isCollapsed === false)) return;
    const owner = ownerNode(el);
    if (e.altKey) e.preventDefault();
    else if (!owner) return;
    e.stopImmediatePropagation();
    if (owner) pick(owner, e.altKey);
    else hover(null);
  }, true);
  win.addEventListener("dblclick", altOnly, true);
  win.addEventListener("auxclick", altOnly, true);

  win.addEventListener("keydown", (e) => {
    apply({ kind: "key", alt: e.altKey });
    if (e.key === "Escape" && pinned) {
      pinned = null;
      postHover();
      return;
    }
    const step = STEPS[e.key];
    const from = pinned?.el ?? current ?? plainPick;
    if (!step || !e.altKey || !pointing(mode) || !from || !doc.body) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    const next = walk(ownerTree(doc.body), from, step);
    next.scrollIntoView({ block: "nearest" });
    pick(next, true);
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
    if (e.source !== win.parent) return;
    const d = e.data as { type?: unknown; on?: unknown; editorOpen?: unknown; line?: unknown; id?: unknown; file?: unknown } | null;
    if (d?.type === "moss-point-available") {
      editorOpen = (d.editorOpen ?? d.on) === true;
      if (!editorOpen) clearFlash();
      apply({ kind: "shell", available: editorOpen && d.on === true });
    } else if (d?.type === "moss-point-release") apply({ kind: "leave" });
    else if (d?.type === "moss-point-check" && editorOpen && typeof d.line === "number" && Number.isInteger(d.line) && d.line > 0) {
      post({ type: "moss-point-checked", id: d.id, text: uniqueRenderedText(doc, d.line) });
    } else if (d?.type === "moss-point-line") {
      clearFlash();
      if (!editorOpen || typeof d.line !== "number" || !Number.isInteger(d.line) || d.line <= 0) return;
      const owner = ownerOfLine(doc, d.line, typeof d.file === "string" ? d.file : null);
      if (!owner) return;
      // Reuse the preview's field wash, including its reduced-motion tint.
      flashed = owner;
      owner.classList.add("moss-fm-flash");
      timer = win.setTimeout(clearFlash, 1400);
    }
  });
  post({ type: "moss-point-request" });
}
