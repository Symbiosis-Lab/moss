/**
 * Pure guards shared by the iframe-bridge morph handler and its unit tests.
 *
 * The bridge is an un-importable IIFE, so its morph tests normally MIRROR its
 * logic in a local harness. This module lets the bridge and the tests exercise
 * the SAME code for the script-change check instead — esbuild inlines it into
 * the bridge bundle, and the tests import it directly.
 */
import { importsLoaded, styleImport } from "./source-target";
import { normPath, stripBust, withBust } from "./asset-urls";
import { isAuthorAddress } from "./scripted/author-address";

// A `<script>` only needs a RELOAD to take effect if the browser executes it as
// JavaScript. `type="application/ld+json"` (moss emits it per page, carrying the
// title/description/date), `application/json`, `importmap`, `speculationrules`,
// `text/template`, etc. are DATA blocks — idiomorph morphs their text in place
// and nothing has to re-run, so they must not count as a script change (else a
// plain title/description edit would force a reload on every keystroke).
const EXECUTABLE_TYPES = new Set([
  "",
  "module",
  "text/javascript",
  "application/javascript",
  "text/ecmascript",
  "application/ecmascript",
]);

function isExecutableJs(s: HTMLScriptElement): boolean {
  return EXECUTABLE_TYPES.has((s.getAttribute("type") ?? "").trim().toLowerCase());
}

/**
 * Stable identity for a `<script>`: its `src` ATTRIBUTE (external) or its inline
 * text (inline). We read the raw `src` attribute, NOT the resolved `.src` URL —
 * a `DOMParser` document has no base URI, so `.src` would resolve differently
 * from the live document and manufacture false diffs.
 *
 * Caveat: an external script at a STABLE (non-content-hashed) path whose bytes
 * change without a URL change is not detected — the key is unchanged, so the
 * edit is missed until a manual reload. moss's own scripts are content-hashed
 * (`.../script.{hash}.js`); this only affects author raw-HTML `<script src>`s.
 */
function scriptKey(s: HTMLScriptElement): string {
  const src = s.getAttribute("src");
  return src !== null ? `src:${src}` : `inline:${s.textContent ?? ""}`;
}

/**
 * Keys of the site's EXECUTABLE scripts — excluding moss-managed permanent
 * scripts (the bridge is `[data-moss-permanent]`, injected consistently into
 * both the live document and every served page) and non-JS data blocks.
 */
function siteScriptKeys(root: ParentNode): string[] {
  return Array.from(root.querySelectorAll("script"))
    .filter((s) => isExecutableJs(s) && !s.closest("[data-moss-permanent]"))
    .map(scriptKey);
}

/**
 * True when the freshly-built page (`next`) introduces an executable script the
 * live document (`live`) has never run — a changed content-hash `src`, or a
 * genuinely new script. That is the only case a morph cannot handle: it reuses
 * matched `<script>` nodes and never re-executes them (the bridge keystone), so
 * a changed script would silently NOT take effect. When true the bridge asks the
 * shell to fall back to a full reload, which re-runs every script.
 *
 * We check "a `next` key absent from `live`", NOT ordered equality, on purpose:
 * a site/theme may inject `<script>`s at runtime (analytics, embeds) that live
 * in `live` but never in the served bytes. Ordered/length comparison would then
 * diff on EVERY morph → a reload on every keystroke, destroying the scroll/focus
 * the morph exists to preserve. Ignoring live-only scripts also means a removed
 * served script is not caught — acceptable: its already-run code is harmless and
 * clears on the next real reload.
 */
export function scriptsDiffer(live: ParentNode, next: ParentNode): boolean {
  return differingScriptKeys(live, next).length > 0;
}

/**
 * The keys behind a [`scriptsDiffer`] verdict — every executable-script key the
 * freshly-built page has that the live document lacks, in document order.
 *
 * Exists because "script-changed → reload fallback" was undiagnosable: the log
 * named the verdict but never the script, so a reload firing on every rebuild
 * of an unchanged page could not be told apart from a real theme edit without
 * hand-diffing two generations of HTML. `scriptsDiffer` is this predicate's
 * emptiness check, so the two can never disagree about what tripped.
 */
export function differingScriptKeys(live: ParentNode, next: ParentNode): string[] {
  const liveKeys = new Set(siteScriptKeys(live));
  return siteScriptKeys(next).filter((key) => !liveKeys.has(key));
}

/**
 * A [`scriptKey`] rendered short enough to log.
 *
 * An external key is already a path and is passed through. An INLINE key is the
 * script's entire body — moss emits a ~5 KB subscribe bundle inline — so it is
 * reported as its byte length plus a whitespace-collapsed head. The length is
 * what distinguishes two inline scripts that share an opening line, which is
 * the case the head alone cannot resolve.
 */
export function describeScriptKey(key: string): string {
  const INLINE = "inline:";
  if (!key.startsWith(INLINE)) return key;
  const body = key.slice(INLINE.length);
  const head = body.replace(/\s+/g, " ").trim().slice(0, 80);
  return `inline[${body.length}B]:${head}`;
}

/**
 * Loggable descriptors for the scripts that force a reload, or `null` when a
 * morph can proceed. One call so the bridge's hot path stays a single branch.
 */
export function describeScriptChange(live: ParentNode, next: ParentNode): string[] | null {
  const keys = differingScriptKeys(live, next);
  return keys.length > 0 ? keys.map(describeScriptKey) : null;
}

/** A script the author wrote and the site serves (see `isAuthorAddress`); inline scripts (moss emits unmarked ones) are not counted. */
function isAuthorScript(key: string): boolean {
  return key.startsWith("src:") && isAuthorAddress(key.slice(4));
}

/** The live page's author scripts, by key; any one that does something means it reloads rather than morphs. */
export function authorScriptKeys(root: ParentNode): string[] {
  return siteScriptKeys(root).filter(isAuthorScript);
}

/** True when `source` is only whitespace and comments: it draws nothing, so a morph cannot erase anything of it. */
export function isInertScript(source: string): boolean {
  const code = /\S/g;
  const lineEnd = /[\n\r\u2028\u2029]/g;
  for (let at = 0; ; ) {
    code.lastIndex = at;
    const hit = code.exec(source);
    if (!hit) return true;
    const line = source.startsWith("//", hit.index);
    if (!line && !source.startsWith("/*", hit.index)) return false;
    let end: number;
    if (line) { lineEnd.lastIndex = hit.index + 2; end = lineEnd.exec(source)?.index ?? -1; } else end = source.indexOf("*/", hit.index + 2);
    if (end === -1) return true;
    at = end + (line ? 1 : 2);
  }
}

/**
 * The live page's author scripts that run code, by key. A script that is only comments (a theme
 * keeps its `script.js` empty on purpose) is left out; one that cannot be read counts, so the page reloads.
 */
export async function activeAuthorScriptKeys(root: ParentNode, read: (src: string) => Promise<string> = readScript): Promise<string[]> {
  const keys = authorScriptKeys(root);
  const verdicts = await Promise.all(keys.map(async (key) => {
    try { return !isInertScript(await read(key.slice("src:".length))); } catch { return true; }
  }));
  return keys.filter((_, i) => verdicts[i]);
}

async function readScript(src: string): Promise<string> {
  const r = await fetch(src, { cache: "no-cache" });
  if (!r.ok) throw new Error(`script fetch ${r.status}`);
  return r.text();
}

/**
 * The attribute names `<body>` last carried FROM THE SERVER.
 *
 * Seeded by `captureServerBody()` at bridge INIT — not lazily on the first
 * morph. At init the document is still exactly the server's bytes; by the first
 * morph, site scripts have run and any class they added would be misread as the
 * server's and stripped.
 *
 * This is the whole trick. An `innerHTML` morph never touches its target's own
 * attributes, so `<body>`'s set was frozen at page load and the editor's Width
 * and Typesetting chips (`data-content-width` / `data-typesetting`, emitted by
 * shell.html from frontmatter) changed content but not layout until a reload.
 * Syncing them means stale ones have to be REMOVED — turning a chip off drops
 * the attribute entirely rather than changing its value.
 *
 * A blind "remove anything the new document lacks" removes runtime mutations
 * too. `js-src/site/immersive-mode.ts` adds the class `immersive-fs-active`
 * to `<body>` while a page is in its full-screen reading mode; the server
 * never emits it, so removing it mid-morph would drop the page out of that
 * mode.
 * Carrying a hand-written list of those forward is the include-list shape that
 * rots silently — the next runtime mutation anyone adds is a bug nobody sees.
 *
 * So: only unset what we previously set. Anything a runtime mutation introduced
 * was never in this set and is therefore never removed, without naming it.
 */
let serverBodyAttrs: Set<string> | null = null;
/** The classes `<body>` last carried from the server, same rationale. */
let serverBodyClasses: Set<string> | null = null;

const classesOf = (el: Element): string[] =>
  (el.getAttribute("class") ?? "").split(/\s+/).filter(Boolean);

/**
 * Reconcile `<body>`'s own attributes toward the freshly-fetched document.
 *
 * `class` is merged rather than overwritten: it is the one attribute the server
 * and the runtime both write, so classes the runtime added — those the previous
 * SERVER value did not contain — are carried on top of the new server value.
 */
export function syncBodyAttributes(next: HTMLElement, live: HTMLElement = document.body): void {
  // A missing memory means `captureServerBody()` never ran. Removing nothing is
  // the safe read: a stale attribute is a cosmetic miss, stripping a runtime one
  // breaks an open overlay.
  const prevAttrs = serverBodyAttrs ?? new Set<string>();
  const prevClasses = serverBodyClasses ?? new Set(classesOf(next));

  for (const name of prevAttrs) {
    if (name !== "class" && !next.hasAttribute(name)) live.removeAttribute(name);
  }
  for (const attr of Array.from(next.attributes)) {
    if (attr.name === "class") continue;
    if (live.getAttribute(attr.name) !== attr.value) live.setAttribute(attr.name, attr.value);
  }

  const nextClasses = classesOf(next);
  const runtimeClasses = Array.from(live.classList).filter((c) => !prevClasses.has(c));
  const merged = Array.from(new Set([...nextClasses, ...runtimeClasses]));
  if (merged.length) live.setAttribute("class", merged.join(" "));
  else live.removeAttribute("class");

  serverBodyAttrs = new Set(Array.from(next.attributes, (a) => a.name));
  serverBodyClasses = new Set(nextClasses);
}

/**
 * Record what the server put on `<body>`. Call once at bridge init, before any
 * site script has had a chance to mutate it.
 */
export function captureServerBody(live: HTMLElement = document.body): void {
  serverBodyAttrs = new Set(Array.from(live.attributes, (a) => a.name));
  serverBodyClasses = new Set(classesOf(live));
}

/** Test seam: forget the remembered server attribute set. */
export function resetBodyAttributeMemory(): void {
  serverBodyAttrs = null;
  serverBodyClasses = null;
}

/**
 * Ask WKWebView to repaint: it can leave the screen stale after both a reload
 * and an in-place DOM morph. Toggling translateZ(0) promotes the root to its own
 * GPU layer for a frame, which forces a compositor repaint.
 * Ref: https://bugs.webkit.org/show_bug.cgi?id=258375
 */
export function forceRepaint(root: HTMLElement = document.documentElement): void {
  requestAnimationFrame(() => {
    root.style.transform = "translateZ(0)";
    requestAnimationFrame(() => {
      root.style.transform = "";
    });
  });
}

const elementCount = (node: Node): number =>
  node instanceof Element ? 1 + node.querySelectorAll("*").length : 0;

/** Idiomorph callbacks that tally element nodes a morph added and removed, so a
 *  morph that changed nothing is visible in the ack. */
export function morphCounter(): {
  counts: { added: number; removed: number };
  callbacks: {
    afterNodeAdded: (node: Node) => void;
    afterNodeRemoved: (node: Node) => void;
  };
} {
  const counts = { added: 0, removed: 0 };
  return {
    counts,
    callbacks: {
      afterNodeAdded: (node) => { counts.added += elementCount(node); },
      afterNodeRemoved: (node) => { counts.removed += elementCount(node); },
    },
  };
}

const OUTGOING = "data-moss-outgoing";
type SheetOwner = HTMLLinkElement | HTMLStyleElement;
/** A stylesheet's owner: a `<link>`, or the `<style>@import` moss layers the theme with. */
const sheetOwners = (root: ParentNode): SheetOwner[] =>
  Array.from(root.querySelectorAll<SheetOwner>('link[rel~="stylesheet"], style')).filter((e) => e instanceof HTMLLinkElement || styleImport(e));
const ownerKey = (e: SheetOwner): string | null => (e instanceof HTMLLinkElement ? e.getAttribute("href") : styleImport(e));
const ownerLoaded = (e: SheetOwner): boolean => (e instanceof HTMLLinkElement ? !!e.sheet : importsLoaded(e));
const isOwner = (e: Element | null): e is SheetOwner => e instanceof HTMLLinkElement || e instanceof HTMLStyleElement;

/**
 * Before a head morph: each stylesheet the rebuild renames keeps its old owner, placed in `next` just before the new
 * one of the same name (`sheetName`), so the morph keeps the live element and its sheet. Rewriting the href in place would drop the old sheet (and a
 * token value scrubbed into it) before the new one applies, showing a frame of the core defaults. A held owner stays
 * held while its successor is still loading and kept by `next`; once the successor is itself renamed, the held owner
 * goes, so a rebuild that lands before the load keeps only the newest sheet.
 */
export function holdOutgoingSheets(next: ParentNode, live: ParentNode = document.head): void {
  const nextByKey = new Map(sheetOwners(next).map((l) => [ownerKey(l), l]));
  const liveKeys = new Set(sheetOwners(live).map(ownerKey));
  const hold = (old: SheetOwner, before: SheetOwner) => {
    const kept = before.ownerDocument.importNode(old, true) as SheetOwner;
    kept.setAttribute(OUTGOING, "");
    before.before(kept);
  };
  for (const old of sheetOwners(live).filter((l) => l.hasAttribute(OUTGOING))) {
    const successor = old.nextElementSibling;
    if (!isOwner(successor) || ownerLoaded(successor)) continue;
    const stays = nextByKey.get(ownerKey(successor));
    if (stays) hold(old, stays);
  }
  const coming = new Map(
    sheetOwners(next).filter((l) => !liveKeys.has(ownerKey(l))).map((l) => [sheetName(l), l]),
  );
  for (const old of sheetOwners(live)) {
    const successor = coming.get(sheetName(old));
    if (successor && !old.hasAttribute(OUTGOING) && !nextByKey.has(ownerKey(old))) hold(old, successor);
  }
}

/** A sheet's address without its query and content hash: `style.A.css` and `style.B.css` are one sheet. */
const sheetName = (owner: SheetOwner): string =>
  (ownerKey(owner) ?? "").replace(/[?#].*$/, "").replace(/\.[^./]+(\.[^./]+)$/, "$1");

/** After the head morph: each held owner goes once the sheet after it has loaded or failed. */
export function releaseOutgoing(live: ParentNode = document.head): void {
  for (const old of live.querySelectorAll<SheetOwner>(`[${OUTGOING}]`)) {
    const incoming = old.nextElementSibling;
    const go = () => old.remove();
    if (!isOwner(incoming) || ownerLoaded(incoming)) { go(); continue; }
    incoming.addEventListener("load", go, { once: true });
    incoming.addEventListener("error", go, { once: true });
  }
}

const FETCHED = "img[src], img[srcset], source[srcset], link[rel~='stylesheet'][href]";
const FETCHED_ATTRS = ["src", "srcset", "href"];

/**
 * Before a body morph: an element the page re-fetched on purpose (its address carries a `_t=` stamp) keeps that
 * address in `next`, where the build wrote it without. Otherwise the morph rewrites the attribute, and the browser
 * fetches a picture or sheet that has not changed since the stamp.
 */
export function carryCacheBusts(live: ParentNode, next: ParentNode): void {
  const stamped = new Map<string, string>();
  for (const el of live.querySelectorAll(FETCHED)) {
    for (const name of FETCHED_ATTRS) {
      const value = el.getAttribute(name);
      if (value && stripBust(value) !== value) stamped.set(`${name}\0${stripBust(value)}`, value);
    }
  }
  if (stamped.size === 0) return;
  for (const el of next.querySelectorAll(FETCHED)) {
    for (const name of FETCHED_ATTRS) {
      const value = el.getAttribute(name);
      const kept = value === null ? undefined : stamped.get(`${name}\0${value}`);
      if (kept !== undefined) el.setAttribute(name, kept);
    }
  }
}

const CLIP = "video[data-loop]:not([autoplay])";
let clipBoxes = 0;

/** What a clip plays: its `src`, or the first `<source>` of one served in several sizes. Null matches nothing. */
const clipSource = (clip: Element): string | null =>
  clip.getAttribute("src") ?? clip.querySelector("source")?.getAttribute("src") ?? null;

/**
 * Before a body morph: a looping clip in the text stands in a box the site script put around it, which a fetched
 * page lacks, so the morph would take box and clip out and start the clip again. Its counterpart in `next`, the
 * clip with the same source, gets the same box under a shared id, and the morph keeps the live one wherever it goes.
 */
export function carryClipBoxes(live: ParentNode, next: ParentNode): void {
  const boxed = Array.from(live.querySelectorAll<HTMLVideoElement>(`.moss-ambient-video > ${CLIP}`));
  for (const clip of next.querySelectorAll(CLIP)) {
    if (clip.closest(".moss-ambient-video")) continue;
    const source = clipSource(clip);
    const at = boxed.findIndex((video) => source !== null && clipSource(video) === source);
    if (at < 0) continue;
    const [video] = boxed.splice(at, 1);
    const box = video.parentElement!;
    box.id ||= `moss-clip-box-${++clipBoxes}`;
    const copy = box.cloneNode(false) as Element;
    clip.replaceWith(copy);
    for (const child of box.children) copy.append(child === video ? clip : child.cloneNode(true));
  }
}

function matchesLocalSheet(address: string, base: string, path: string): boolean {
  try {
    const url = new URL(address, base);
    return (url.protocol === "https:" || url.protocol === "http:") &&
      !url.username && !url.password && url.origin === location.origin && normPath(url.href) === path;
  } catch {
    return false;
  }
}

/**
 * A stylesheet at `absPath` changed under its own address: load it again beside the one in use and drop that one
 * once the new sheet has loaded, so no frame is drawn without it. Returns how many owners it replaced.
 */
export function swapStylesheet(absPath: string, stamp: number, root: ParentNode = document): number {
  let swapped = 0;
  for (const old of sheetOwners(root)) {
    if (old.hasAttribute(OUTGOING)) continue;
    const fresh = old.cloneNode(true) as SheetOwner;
    if (fresh instanceof HTMLLinkElement) {
      const href = fresh.getAttribute("href");
      if (!href) continue;
      const stamped = withBust(stripBust(href), stamp);
      if (!matchesLocalSheet(stamped, old.baseURI, absPath)) continue;
      fresh.href = stamped;
    } else {
      const key = styleImport(fresh);
      if (!key) continue;
      const stamped = withBust(stripBust(key), stamp);
      if (!matchesLocalSheet(stamped, old.baseURI, absPath)) continue;
      fresh.textContent = (fresh.textContent ?? "").replace(key, () => stamped);
    }
    old.setAttribute(OUTGOING, "");
    old.after(fresh);
    swapped++;
    releaseOutgoing(root);
  }
  return swapped;
}
