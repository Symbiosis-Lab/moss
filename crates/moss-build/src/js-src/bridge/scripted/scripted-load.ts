/**
 * The rebuilt page, loaded the way a visitor would load it: its own address in a frame the reader never
 * sees, so that the site's script runs in it. The live page keeps the reader's place, focus and state; only
 * what the merge takes from this copy reaches it.
 *
 * The frame hangs on `<html>` (no rule over `<body>` sees it), carries a mark on the element and not in
 * the address (a script that builds links from `location.href` would write the mark into the page), is
 * `inert` so that a script's `focus()` cannot take the keyboard from the editor, and may not autoplay.
 * It keeps the live viewport's size and `visibility: hidden`: WebKit throttles a frame that has no size.
 */

export const SCRIPTED_ATTR = "data-moss-scripted-load";

export const QUIET_MS = 100;
export const CAP_MS = 3000;

export interface Loaded {
  frame: HTMLIFrameElement;
  doc: Document;
}

/** Resolves true once `doc` has had no change for `quietMs` and its fonts are ready; false at `capMs`. */
export function whenQuiet(doc: Document, quietMs: number, capMs: number, signal?: AbortSignal): Promise<boolean> {
  return new Promise((resolve) => {
    let revision = 0;
    let timer: ReturnType<typeof setTimeout>;
    const view = doc.defaultView as (Window & typeof globalThis) | null;
    const watcher = new (view?.MutationObserver ?? MutationObserver)(schedule);
    const cancel = () => finish(false);
    const deadline = setTimeout(cancel, capMs);
    function finish(quiet: boolean) {
      revision++;
      clearTimeout(deadline);
      clearTimeout(timer);
      watcher.disconnect();
      signal?.removeEventListener("abort", cancel);
      resolve(quiet);
    }
    function schedule() {
      const started = ++revision;
      clearTimeout(timer);
      timer = setTimeout(() => {
        const ready = () => { if (started === revision) finish(true); };
        Promise.resolve(doc.fonts?.ready).then(ready, ready);
      }, quietMs);
    }
    if (signal?.aborted) return cancel();
    signal?.addEventListener("abort", cancel);
    watcher.observe(doc, { subtree: true, childList: true, attributes: true, characterData: true });
    schedule();
  });
}

let pending: { frame: HTMLIFrameElement; superseded: () => void } | null = null;

/**
 * Load `url` hidden, scrolled to `scrollY` (where the live page stood when its base was taken), until it
 * is quiet. Resolves `"never-settled"` at the cap and `"superseded"` when a newer load began; rejects when
 * the frame fails or navigates away. A load at most is pending, and the frame is gone once this settles.
 */
export function loadScripted(url: string, scrollY: number, quietMs = QUIET_MS, capMs = CAP_MS): Promise<Loaded | "never-settled" | "superseded"> {
  pending?.superseded();
  const frame = document.createElement("iframe");
  frame.setAttribute(SCRIPTED_ATTR, "");
  frame.setAttribute("allow", "autoplay 'none'");
  frame.setAttribute("aria-hidden", "true");
  frame.tabIndex = -1;
  frame.inert = true;
  frame.style.cssText = `position:fixed;left:0;top:0;width:${window.innerWidth}px;height:${window.innerHeight}px;visibility:hidden;pointer-events:none;border:0`;
  frame.src = url;
  return new Promise((resolve, reject) => {
    const controller = new AbortController();
    const end = (value: Loaded | "never-settled" | "superseded", error?: Error) => {
      if (pending?.frame !== frame) return;
      controller.abort();
      clearTimeout(cap);
      pending = null;
      if (error || typeof value === "string") frame.remove();
      return error ? reject(error) : resolve(value);
    };
    const cap = setTimeout(() => end("never-settled"), capMs);
    pending = { frame, superseded: () => end("superseded") };
    frame.addEventListener("error", () => end("never-settled", new Error("the hidden page did not load")), { once: true });
    frame.addEventListener("load", () => {
      const view = frame.contentWindow;
      const doc = frame.contentDocument;
      if (!view || !doc || view.location.href !== url) return end("never-settled", new Error("the hidden page navigated away"));
      view.scrollTo(0, scrollY);
      void whenQuiet(doc, quietMs, capMs, controller.signal).then((quiet) => {
        if (pending?.frame !== frame) return;
        if (frame.contentDocument !== doc || view.location.href !== url) {
          return end("never-settled", new Error("the hidden page navigated away"));
        }
        end(quiet ? { frame, doc } : "never-settled");
      });
    }, { once: true });
    document.documentElement.append(frame);
  });
}

/** Take the hidden frame out of the page. */
export function disposeScripted(loaded: Loaded): void {
  loaded.frame.remove();
}
