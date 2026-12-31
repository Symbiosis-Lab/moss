/**
 * The one merge of a rebuilt page into the live one, for both ways a rebuilt page arrives: fetched as text
 * (a page whose scripts draw nothing), or loaded and scripted in a hidden frame (a page whose own script
 * runs). Unchanged nodes are matched and kept: the bridge's own `<script>`, every stylesheet, what a
 * morph must not reach.
 *
 * With `scripted` the live page also has what its script and its reader did to it, which a fresh copy of
 * the page does not. A node keeps what it last held (`takeBase`, and every merge after): an attribute or
 * text the new page holds unchanged since then is left alone, and so is a node the page made while it ran.
 * What a merge cannot keep is named in `risk`, and the shell reloads for it.
 */
import { Idiomorph } from "idiomorph";
import type { Watch } from "./morph-watcher";
import { carryCacheBusts, carryClipBoxes, holdOutgoingSheets, morphCounter, releaseOutgoing, syncBodyAttributes } from "../morph-guard";

/** What a node held when the page last settled or was last merged. */
interface Held { attrs?: Map<string, string>; text?: string | null; value?: string }
let held = new WeakMap<Node, Held>();

const walk = (node: Node, visit: (n: Node) => void): void => {
  visit(node);
  for (let c = node.firstChild; c; c = c.nextSibling) walk(c, visit);
};

const snapshot = (n: Node): Held | null => {
  if (n.nodeType === Node.TEXT_NODE) return { text: n.nodeValue };
  if (n.nodeType !== Node.ELEMENT_NODE) return null;
  return { attrs: new Map(Array.from((n as Element).attributes, (a) => [a.name, a.value] as const)), value: (n as HTMLInputElement).value };
};

const remember = (root: Node): void => walk(root, (n) => { const h = snapshot(n); if (h) held.set(n, h); });

/** Take what the live page holds now as the base the next merge keeps it against. */
export function takeBase(root: ParentNode = document.documentElement): void {
  held = new WeakMap();
  remember(root);
}

/** Test seam: forget the base. */
export function resetBase(): void { held = new WeakMap(); }

/** The hidden page and the records of what the site's script did, in the hidden frame and in the live page. */
export interface Scripted {
  next: Watch;
  live: Watch | null;
}

export interface MergeResult {
  added: number;
  removed: number;
  /** What the merge could not keep (`listener`, `observer`, `shadow-root`, `canvas`, `script-wrote`), or null. */
  risk: string | null;
}

const hasCanvas = (el: Element): boolean => el.localName === "canvas" || !!el.querySelector("canvas");

/** Why an element cannot be copied or dropped without losing what a script gave it, or null. */
function riskOf(el: Element, watch: Watch | null): string | null {
  if (!watch) return null;
  if (watch.listeners.has(el)) return "listener";
  if (watch.observers.has(el)) return "observer";
  if (watch.hosts.has(el)) return "shadow-root";
  if (hasCanvas(el)) return "canvas";
  return watch.registered > 0 && watch.written.has(el) ? "script-wrote" : null;
}

/**
 * Hand over a DocumentFragment, NOT an innerHTML STRING: idiomorph sniffs a string for a literal
 * `</html>|</head>|</body>` and on a hit parses it as a whole document (the bridge bundle holds such a
 * literal), re-wrapping the page as `<body><head></head><body>…`. A fragment has no text to sniff and, unlike
 * `doc.body` itself, no element for `normalizeParent` to wrap. Imported into the template's own INERT
 * contents document, not `document`: the live registry would upgrade every matching custom element on a
 * clone that is then discarded. `origins` maps each clone to the element it copies.
 */
function fragmentOf(source: HTMLElement, live: HTMLElement, origins: WeakMap<Node, Node> | null): DocumentFragment {
  const holder = document.createElement("template");
  const inert = holder.content.ownerDocument;
  const pair = (from: Node, to: Node): void => {
    origins!.set(to, from);
    for (let a = from.firstChild, b = to.firstChild; a && b; a = a.nextSibling, b = b.nextSibling) pair(a, b);
  };
  for (const node of Array.from(source.childNodes)) {
    const copy = inert.importNode(node, true);
    holder.content.appendChild(copy);
    if (origins) pair(node, copy);
  }
  // Stamping a URL in the loaded frame starts a request that dies with the
  // frame. Chromium can share that cancelled request with the visible page.
  carryCacheBusts(live, holder.content);
  carryClipBoxes(live, holder.content);
  return holder.content;
}

// The innerHTML merges skip the two roots. Scripted roots follow the same
// three-way rule as descendants, per token for classes shared with the shell.
function syncRoot(live: HTMLElement, fresh: HTMLElement, scripted: boolean): void {
  const base = scripted ? held.get(live)?.attrs : undefined;
  if (!base && live === document.body) return syncBodyAttributes(fresh, live);
  if (base) {
    const classes = new Set(base.get("class")?.split(/\s+/).filter(Boolean));
    for (const token of classes) if (!fresh.classList.contains(token)) live.classList.remove(token);
    for (const token of Array.from(fresh.classList)) if (!classes.has(token)) live.classList.add(token);
    for (const name of base.keys()) if (name !== "class" && !fresh.hasAttribute(name)) live.removeAttribute(name);
  }
  for (const { name, value } of Array.from(fresh.attributes)) {
    if (base && (name === "class" || base.get(name) === value)) continue;
    if (live.getAttribute(name) !== value) live.setAttribute(name, value);
  }
  if (scripted) held.set(live, snapshot(fresh)!);
}

function originalAttribute(watch: Watch, el: Element, name: string): string | null {
  const values = watch.original.get(el);
  return values?.has(name) ? values.get(name)! : el.getAttribute(name);
}

/** Merge `next` (the rebuilt page, as a document) into the live document's head, body and body attributes. */
export function mergePage(next: Document, scripted: Scripted | null = null): MergeResult {
  const origins = scripted ? new WeakMap<Node, Node>() : null;
  const counter = morphCounter();
  let risk: string | null = null;
  const flag = (why: string | null): boolean => { if (why && !risk) risk = why; return !!why; };
  const incoming = new WeakMap<Node, Node>();

  const beforeNodeMorphed = (old: Node, fresh: Node) => {
    if (old instanceof Element && old.closest("[data-moss-permanent]")) return false;
    if (!scripted) return true;
    const base = held.get(old);
    if (old.nodeType === Node.TEXT_NODE) return !(base && base.text === fresh.nodeValue);
    incoming.set(old, fresh);
    const typed = base && (old instanceof HTMLInputElement || old instanceof HTMLTextAreaElement) && old.value !== base.value && (fresh as HTMLInputElement).value === base.value;
    return !typed;
  };
  // A JS-appended [data-moss-permanent] node (a theme's overlay) has no counterpart in the served bytes, so
  // idiomorph treats it as surplus; `querySelector` as well as `closest` because idiomorph fires this only
  // on the OUTERMOST surplus node and removes its whole subtree.
  const beforeNodeRemoved = (node: Node) => {
    if (node instanceof Element && (node.closest("[data-moss-permanent]") || node.querySelector("[data-moss-permanent]"))) return false;
    if (!scripted) return true;
    let keep = false;
    walk(node, (n) => { if (n instanceof Element && flag(riskOf(n, scripted.live))) keep = true; });
    // A node the page made while it ran was never in a base; it stays.
    if (keep) return false;
    return held.has(node);
  };
  const beforeNodeAdded = (node: Node) => {
    if (!scripted || !(node instanceof Element)) return true;
    let why: string | null = null;
    walk(node, (n) => { const from = origins!.get(n); if (!why && n instanceof Element && from?.nodeType === Node.ELEMENT_NODE) why = riskOf(from as Element, scripted.next); });
    return !flag(why);
  };
  const afterNodeAdded = (node: Node) => { if (scripted) remember(node); counter.callbacks.afterNodeAdded(node); };
  const afterNodeMorphed = (old: Node, fresh: Node) => { if (scripted) { const h = snapshot(fresh); if (h) held.set(old, h); } };
  // `<details open>` is the canonical user-toggled attribute the baked HTML never carries; with a base, a
  // closed disclosure stays closed because the page's own `open` equals what it was.
  const beforeAttributeUpdated = (name: string, node: Node, _type: "update" | "remove") => {
    if (!scripted) return !(name === "open" && (node as Element).tagName === "DETAILS");
    const fresh = incoming.get(node) as Element | undefined;
    const base = held.get(node);
    if (!fresh || !base?.attrs) return true;
    // Intersection callbacks can run on either side of scroll restoration. Their
    // marks belong to the reader unless the served attribute itself changed.
    if ((name === "class" || name === "style") && scripted.live?.observers.has(node)) {
      const source = origins!.get(fresh) as Element;
      if (originalAttribute(scripted.live, node as Element, name) !== originalAttribute(scripted.next, source, name)) flag("observed-style");
      return false;
    }
    return fresh.getAttribute(name) !== (base.attrs.get(name) ?? null);
  };
  const callbacks = {
    beforeNodeMorphed, beforeNodeRemoved, beforeNodeAdded, beforeAttributeUpdated, afterNodeMorphed,
    afterNodeAdded, afterNodeRemoved: counter.callbacks.afterNodeRemoved,
  };

  // WebKit can scroll while replacing a long scripted list. Take the reader's place
  // only for the synchronous patch, after any scrolling during the hidden load.
  const top = window.scrollY;
  const head = fragmentOf(next.head, document.head, origins);
  holdOutgoingSheets(head);
  Idiomorph.morph(document.head, head, { morphStyle: "innerHTML", ignoreActiveValue: true, callbacks });
  releaseOutgoing();
  // idiomorph leaves the focused element's children unmorphed under ignoreActiveValue; a click focuses
  // <main tabindex="-1">, so keep it for typing only.
  const active = document.activeElement as HTMLElement | null;
  Idiomorph.morph(document.body, fragmentOf(next.body, document.body, origins), {
    morphStyle: "innerHTML",
    ignoreActiveValue: !!active && (active.matches("input, textarea, select") || active.isContentEditable),
    callbacks,
  });
  const root = document.documentElement;
  if (root.hasAttribute("data-moss-color-scheme") && !next.documentElement.hasAttribute("data-moss-color-scheme")) {
    root.removeAttribute("data-moss-color-scheme");
    root.style.removeProperty("color-scheme");
  }
  syncRoot(root, next.documentElement, !!scripted);
  syncRoot(document.body, next.body, !!scripted);
  if (scripted && window.scrollY !== top) window.scrollTo({ top, behavior: "instant" });
  scripted?.live?.forgetWrites();
  return { ...counter.counts, risk };
}
