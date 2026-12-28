/**
 * Preview-only record of what the site's own scripts attach to the page, injected first in `<head>` of
 * every previewed page so it wraps the browser's calls before any site script runs. The merge of a
 * rebuilt page reads it to tell what it can keep from what only a reload can (see morph-merge.ts).
 *
 * It only records, in weak sets, and passes every call on with the same `this`, arguments, result and
 * exception. A call counts when its stack passes through a script of the site's own (`stackIsSite`).
 */
import { SCRIPTED_ATTR } from "./scripted-load";
import { isAuthorAddress, stackIsSite } from "./author-address";

export interface Watch {
  releaseInert?: () => void;
  /** Elements the site's script gave a listener. */
  listeners: WeakSet<object>;
  /** Elements the site's script gave an `IntersectionObserver` or `ResizeObserver`. */
  observers: WeakSet<object>;
  /** First values before a script touched the element, including before observe(). */
  original: WeakMap<Node, Map<string, string | null>>;
  /** Elements the site's script gave a shadow root. */
  hosts: WeakSet<object>;
  /** Nodes the page's script wrote to, after the parser put them there. */
  written: WeakSet<object>;
  /** Listeners and observers the site's script registered anywhere, `document` and `window` included. */
  registered: number;
  /** `MutationObserver.observe` calls from the site's script: it would answer a merge by drawing again. */
  mutationObservers: number;
  /** Drop the writes not yet seen: the merge's own. */
  forgetWrites(): void;
}

(function () {
  const win = window as unknown as { __mossWatch?: Watch };
  if (win.__mossWatch) return;

  // WebKit can autoplay before load. Apply the policy before site code runs and
  // remove the tag immediately so the live page never inherits the restriction.
  let releaseInert: Watch["releaseInert"];
  if (window.frameElement?.hasAttribute(SCRIPTED_ATTR)) {
    // Chromium lets a script focus inside an inert iframe. Make the document
    // itself inert too, only until we read its attributes.
    const root = document.documentElement;
    if (!root.inert) {
      root.inert = true;
      releaseInert = () => { root.inert = false; };
    }
    const policy = document.createElement("meta");
    policy.httpEquiv = "Content-Security-Policy";
    policy.content = "media-src 'none'";
    document.head.append(policy);
    policy.remove();
  }

  const watch: Watch = {
    releaseInert, original: new WeakMap(),
    listeners: new WeakSet(), observers: new WeakSet(), hosts: new WeakSet(), written: new WeakSet(),
    registered: 0, mutationObservers: 0, forgetWrites: () => { own.takeRecords(); },
  };

  const fromSite = (): boolean => {
    try { return stackIsSite(new Error().stack ?? "", location); } catch { return true; }
  };

  const own = new MutationObserver((records) => {
    const script = document.currentScript;
    const site = script ? isAuthorAddress(script.getAttribute("src") ?? "") && script.hasAttribute("src") : document.readyState !== "loading";
    for (const r of records) {
      const name = r.attributeName;
      if (name === "class" || name === "style") {
        let values = watch.original.get(r.target);
        if (!values) watch.original.set(r.target, values = new Map());
        if (!values.has(name)) values.set(name, r.oldValue);
      }
      if (!site) continue;
      watch.written.add(r.target);
      for (const n of Array.from(r.addedNodes)) {
        watch.written.add(n);
        if (n instanceof Element) n.querySelectorAll("*").forEach((d) => watch.written.add(d));
      }
    }
  });
  own.observe(document, { subtree: true, childList: true, attributeOldValue: true, characterData: true });

  const noteListener = (target: unknown): void => {
    watch.registered++;
    if (target instanceof Node && target.nodeType !== Node.DOCUMENT_NODE) watch.listeners.add(target);
  };

  const add = EventTarget.prototype.addEventListener;
  EventTarget.prototype.addEventListener = function (this: EventTarget) {
    try { if (fromSite()) noteListener(this); } catch { /* the watcher never reaches the site's script */ }
    return Reflect.apply(add, this, arguments);
  } as typeof add;

  for (const name of Object.getOwnPropertyNames(HTMLElement.prototype)) {
    const d = name.startsWith("on") ? Object.getOwnPropertyDescriptor(HTMLElement.prototype, name) : undefined;
    if (!d?.set) continue;
    Object.defineProperty(HTMLElement.prototype, name, {
      ...d,
      set(this: HTMLElement, value: unknown) {
        try { if (typeof value === "function" && fromSite()) noteListener(this); } catch { /* as above */ }
        return Reflect.apply(d.set!, this, [value]);
      },
    });
  }

  for (const kind of ["IntersectionObserver", "ResizeObserver"] as const) {
    const Observer = window[kind];
    if (!Observer) continue;
    const observe = Observer.prototype.observe;
    Observer.prototype.observe = function (this: unknown, target: Element) {
      try { if (fromSite()) { watch.registered++; watch.observers.add(target); } } catch { /* as above */ }
      return Reflect.apply(observe, this, arguments);
    } as typeof observe;
  }

  const mutationObserve = MutationObserver.prototype.observe;
  MutationObserver.prototype.observe = function (this: MutationObserver) {
    try { if (fromSite()) watch.mutationObservers++; } catch { /* as above */ }
    return Reflect.apply(mutationObserve, this, arguments);
  } as typeof mutationObserve;

  const attachShadow = Element.prototype.attachShadow;
  Element.prototype.attachShadow = function (this: Element) {
    try { if (fromSite()) watch.hosts.add(this); } catch { /* as above */ }
    return Reflect.apply(attachShadow, this, arguments);
  } as typeof attachShadow;

  Object.defineProperty(window, "__mossWatch", { value: watch });
})();
