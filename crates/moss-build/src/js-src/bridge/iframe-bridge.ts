/**
 * iframe-bridge.ts - Cross-origin RPC bridge for preview iframe
 *
 * This script is built to JavaScript and injected into HTML responses
 * by the preview server. It provides:
 * 1. Dynamic RPC handler - calls any window property/method via postMessage
 * 2. URL change reporting - notifies parent when location changes
 * 3. External link interception - workaround for Tauri issue #9912
 *
 * Note: Navigation history tracking is handled in the parent window
 * (NavigationManager) because JavaScript globals don't persist across
 * page navigations within the iframe.
 */

import { pickThemeFromMessage, startPageColor } from "./iframe-bridge-theme";
import { activeAuthorScriptKeys, authorScriptKeys, describeScriptChange, captureServerBody, forceRepaint, swapStylesheet } from "./morph-guard";
import { mergePage, takeBase, type Scripted } from "./scripted/morph-merge";
import { disposeScripted, loadScripted, whenQuiet, CAP_MS, QUIET_MS, SCRIPTED_ATTR, type Loaded } from "./scripted/scripted-load";
import type { Watch } from "./scripted/morph-watcher";
import { createAssetSwapBuffer } from "./asset-swap-buffer";
import { bustSrcset, normPath, refetchSrc, srcsetMatches } from "./asset-urls";
import { readScrollPosition, scrollToSourceLine, trackReaderInput } from "./scroll-interpolate";
import { installBlueprintFallback, installStyleOffNotice } from "./blueprint-fallback";
import { installSwipeNavigation } from "./swipe-gesture";
import { startChromeAmbient } from "./chrome-ambient";
import { startSiteAccent } from "./site-accent";
import type { ThemeSettled } from "./theme-settled";
import { classifyClickGesture, installViewerGuard, loadsDocument, shouldLeaveClickToPage } from "./click-vocabulary";
import { installContextMenu } from "./context-menu";
import { installPoint } from "./point";
import { installReach, type ReachRequest } from "./reach";
import { installPlainTabReload } from "./plain-tab-reload";
import { installSelectionSync, queryIn, resolveSourceTarget } from "./source-target";
import { installCaptureResponder } from "./capture/responder";

const RULED_UNSETTLED = "never-settled";
const RULED_OBSERVER = "mutation-observer";

(function () {
  "use strict";

  // The hidden copy of a page being merged (scripted-load.ts) runs the site's script and nothing of the shell's.
  if (window.frameElement?.hasAttribute(SCRIPTED_ATTR)) return;

  // G3 probe (morph keystone): the bridge IIFE must run EXACTLY ONCE per loaded
  // document. A morph must NOT re-execute this <script> — idiomorph reuses the
  // node, so the IIFE's closures/listeners persist (that is what makes the
  // in-bridge morph viable). window.__bridgeInitCount must stay 1 across morphs.
  // It is a DIAGNOSTIC, not a gate — it rides in the morph ack, and nothing under
  // tests/ asserts on it. The keystone's coverage is the jsdom harness in
  // __tests__/iframe-bridge-morph.test.ts, which embeds the shipped bundle.
  (window as unknown as { __bridgeInitCount?: number }).__bridgeInitCount =
    ((window as unknown as { __bridgeInitCount?: number }).__bridgeInitCount || 0) + 1;

  // Record <body>'s server-sent attributes NOW, while the document is still
  // exactly the bytes the server sent. A morph reconciles <body>'s attributes
  // against a freshly-fetched document, and telling a stale server attribute
  // (remove it) from a runtime one (never touch it) needs this baseline. Site
  // scripts run after this point and would poison it.
  captureServerBody();

  // ============================================================
  // Chrome clearance: `moss-shell-frame` class on <html>
  // ============================================================
  // No stylesheet rule reads this class today: the shell insets the preview
  // iframe, so the document needs no clearance. The class is still kept true
  // to the topology, stamped by the server off the `?__moss_shell=1` marker
  // and corrected here: added when page script navigated and dropped the
  // marker, removed when the marker leaked into a nested iframe, which chrome
  // geometry must never reach. A published site never carries the bridge;
  // the preview server injects it into every page, embedded or not.
  const embedded = window !== window.top;
  // The shell's preview iframe carries `name="moss-preview"` in its markup. The
  // shell may be a frame itself (the browser editor) and lives on another
  // origin, so the parent cannot be inspected; a frame's name is readable from
  // inside and survives navigation. A nested site iframe has another name.
  const isShellMounted = embedded && window.name === "moss-preview";
  const hasFrameClass =
    document.documentElement.classList.contains("moss-shell-frame");
  if (isShellMounted && !hasFrameClass) {
    // Case 2a: marker-loss recovery. Server didn't add the class, but
    // we are in fact shell-mounted. Add it now. (The browser may have
    // already painted one frame without the padding — visible jump —
    // but only on this rare path.)
    document.documentElement.classList.add("moss-shell-frame");
  } else if (!isShellMounted && hasFrameClass) {
    // Case 2b: nested-iframe defense. Server thought this was shell-
    // mounted (marker presumably leaked) but topology says otherwise.
    // Remove the class so chrome geometry doesn't leak into the
    // nested iframe.
    document.documentElement.classList.remove("moss-shell-frame");
  }

  // A page open in a plain browser tab has no moss around it. Everything
  // below talks to a parent window or holds a gesture for one, so none of it
  // runs there: the page reloads itself on a rebuild and is otherwise the
  // browser's, as the published page will be.
  if (!embedded) {
    installPlainTabReload(window);
    installBlueprintFallback();
    return;
  }

  // ============================================================
  // Theme bridge (shell-mounted preview only). The moon toggle in the
  // site (theme.ts) is the single theme control inside moss: relay its
  // choice UP to the shell, and apply the shell's choice when pushed DOWN.
  // The listeners below are gated on isShellMounted, so a page open in a
  // plain tab keeps its own theme control.
  // ============================================================
  let currentShellTheme: "light" | "dark" | null = null;

  // Device-preview mode (mobile phone-frame vs desktop), pushed DOWN by the
  // shell. INERT now — no document-side clearance left to drop, and
  // site.css defines no rule for either class. Kept as the revert path in
  // case this insetting is ever undone; it formerly undid the
  // clearance, which showed as a gap inside the phone
  // frame because that frame already sits BELOW the titlebar.
  // The iframe CANNOT infer this from its own width: a desktop preview dragged
  // to MIN_PANEL_WIDTH (390px) is byte-identical in width to the phone frame,
  // so the shell must signal the mode explicitly.
  let currentDeviceMobile = false;

  // The page-colour and ambient reporters (shell-mounted only). The morph path
  // re-fires them: a morph repaints without touching `data-theme`.
  let pageColor: ThemeSettled | null = null;
  let chromeAmbient: ThemeSettled | null = null;

  function applyDeviceMode(mobile: boolean): void {
    document.documentElement.classList.toggle("moss-mobile-frame", mobile);
  }

  function applyShellTheme(theme: "light" | "dark"): void {
    // Set the attribute WITHOUT dispatching moss-theme-change (no echo loop);
    // a same-value write would still fire the reporters' observer, so skip it.
    const root = document.documentElement;
    if (root.hasAttribute("data-moss-color-scheme")) return;
    if (root.getAttribute("data-theme") !== theme) root.setAttribute("data-theme", theme);
    // The site's own key, so the next document's pre-paint (shell.html) shows
    // what the shell last pushed instead of what the site last toggled. The
    // preview origin is loopback-only; this never reaches a visitor's browser.
    try { localStorage.setItem("moss-theme", theme); } catch { /* private mode */ }
    // No reporter re-fire here: the attribute write above is their trigger.
  }

  if (isShellMounted) {
    // Up: the site flipped its theme (moon) → tell the shell. theme.ts sets
    // data-theme before dispatching, so detail.theme is the new value.
    document.documentElement.addEventListener("moss-theme-change", (e: Event) => {
      const theme = (e as CustomEvent<{ theme?: string }>).detail?.theme;
      if (theme === "light" || theme === "dark") {
        window.parent.postMessage({ type: "moss-theme-change", theme }, "*");
      }
    });

    // Down: the shell pushed a theme (every iframe load, every shell flip).
    window.addEventListener("message", (e: MessageEvent) => {
      const theme = pickThemeFromMessage(e.data);
      if (theme) {
        currentShellTheme = theme;
        applyShellTheme(theme);
      }
    });

    // Cold start: this script sits before </body> and the shell's next push
    // waits for window `load`; ask now so a disagreeing page flips at parse end.
    window.parent.postMessage({ type: "moss-theme-request" }, "*");

    // Down: the shell pushes device mode on load and whenever the user toggles
    // the device-preview button. The bridge listener is registered during parse
    // (before the shell's iframe `load` push fires), so no handshake is needed.
    window.addEventListener("message", (e: MessageEvent) => {
      const data = e.data;
      if (data && typeof data === "object" && data.type === "moss-set-device-mode") {
        currentDeviceMobile = data.mobile === true;
        applyDeviceMode(currentDeviceMobile);
      }
    });
  }

  // Scroll sync lock — shared between the RPC handler (which sets it after
  // programmatic scrolls) and the scroll observer (which reads it to avoid echo).
  let _scrollSyncLock = false;

  // Until when a load leaving this page may still be under way. A reload asked
  // before the shell heard of it would cancel that load, so it is dropped. The
  // bound frees a page whose load never left it (a 204, a download).
  let leavingUntil = 0;
  window.addEventListener("pageshow", () => { leavingUntil = 0; });

  // ============================================================
  // Helper Functions
  // ============================================================

  function serializeElement(el: Element): object {
    const rect = el.getBoundingClientRect();
    return {
      tagName: el.tagName.toLowerCase(),
      id: el.id || null,
      className: el.className || null,
      textContent: el.textContent?.substring(0, 500) || null,
      innerHTML: el.innerHTML.substring(0, 1000),
      href: (el as HTMLAnchorElement).href || null,
      src: (el as HTMLImageElement).src || null,
      value: (el as HTMLInputElement).value || null,
      boundingRect: {
        top: rect.top,
        left: rect.left,
        width: rect.width,
        height: rect.height,
        bottom: rect.bottom,
        right: rect.right
      },
      attributes: Object.fromEntries(
        Array.from(el.attributes).map(attr => [attr.name, attr.value])
      ),
      childElementCount: el.childElementCount
    };
  }

  // ============================================================
  // RPC Handler (explicit method dispatch)
  // ============================================================
  // Handles RPC calls from the parent window for navigation control.
  // Uses explicit method dispatch to prevent arbitrary code execution.

  const reach = installReach(window);
  let heldFollow: (() => void) | null = null;

  const find = (selector: string, file: unknown): Element | null =>
    file === undefined ? document.querySelector(selector) : queryIn(document, selector, typeof file === "string" ? file : null);

  window.addEventListener("message", (e: MessageEvent) => {
    if (e.data?.type !== "moss-rpc-call") return;

    // One held request at most: a newer follow replaces it.
    if (e.data.method === "scrollToSourceLine") heldFollow?.();
    // The restore after a reload (args[4]) is judged once the browser has put
    // the page back where it was, which it does as the load finishes; judged
    // earlier, the page is still at the top and the reader's place is scrolled
    // away. The reader's own scroll or key, or a load that never ends, drops it.
    if (e.data.method === "scrollToSourceLine" && e.data.args?.[4] === true && document.readyState !== "complete") {
      const data = e.data;
      const drop = () => {
        heldFollow = null;
        clearTimeout(giveUp);
        for (const type of ["load", "wheel", "pointerdown", "keydown"]) window.removeEventListener(type, onEvent, true);
      };
      const onEvent = (ev: Event) => {
        drop();
        if (ev.type === "load") requestAnimationFrame(() => window.dispatchEvent(new MessageEvent("message", { data })));
      };
      const giveUp = setTimeout(drop, 8_000);
      heldFollow = drop;
      for (const type of ["load", "wheel", "pointerdown", "keydown"]) window.addEventListener(type, onEvent, { capture: true, passive: true });
      return;
    }

    const { id, method, args = [] } = e.data;
    let result: unknown;
    let error: string | undefined;

    try {
      // Explicit dispatch table - no dynamic property access
      // This prevents arbitrary code execution via user-controlled method strings
      switch (method) {
        case "history.back":
          history.back();
          result = undefined;
          break;
        case "history.forward":
          history.forward();
          result = undefined;
          break;
        case "history.go":
          history.go(args[0] as number);
          result = undefined;
          break;
        case "location.href":
          result = location.href;
          break;
        case "location.reload":
          if (performance.now() >= leavingUntil) location.reload();
          result = undefined;
          break;

        // DOM Query Methods
        case "document.title":
          result = document.title;
          break;

        // A trailing file argument (null: the page's own) limits the match to what was written in that file.
        case "document.querySelector":
          const qsEl = find(args[0] as string, args[1]);
          result = qsEl ? serializeElement(qsEl) : null;
          break;

        case "document.querySelectorAll":
          const qsaElements = document.querySelectorAll(args[0] as string);
          result = Array.from(qsaElements).map(serializeElement);
          break;

        case "document.body.outerHTML":
          result = document.body.outerHTML.substring(0, 100000); // Cap at 100KB
          break;

        // DOM Modification Methods
        case "element.click":
          const clickEl = document.querySelector(args[0] as string) as HTMLElement;
          if (!clickEl) throw new Error(`Element not found: ${args[0]}`);
          clickEl.click();
          result = true;
          break;

        case "element.classAll": {
          // Toggle a class on EVERY match (element.setStyle touches only the
          // first). Used by the chip-hover flash: a frontmatter field can
          // render in several places (data-source-fm on title, byline, and a
          // colophon row), and pointing at one of them would misanswer the
          // question. Zero matches is a fine answer — the field simply isn't
          // rendered on this page — so result is the count, never an error.
          const [classSelector, className, classOn] = args as [string, string, boolean];
          const classEls = document.querySelectorAll(classSelector);
          classEls.forEach((el) => el.classList.toggle(className, classOn === true));
          result = classEls.length;
          break;
        }

        case "element.setStyle":
          const [styleSelector, styleProp, styleValue] = args as [string, string, string];
          const styleEl = find(styleSelector, args[3]) as HTMLElement;
          if (!styleEl) throw new Error(`Element not found: ${styleSelector}`);
          styleEl.style.setProperty(styleProp, styleValue);
          result = true;
          break;

        // What a theme token styles on this page, measured without keeping any change.
        case "reach.probe":
          result = reach.probe(args[0] as ReachRequest);
          break;

        // A widget's value for the token, shown through its line's rule; null puts the page's own back.
        case "reach.set":
          result = reach.set(args[0] as ReachRequest, args[1] as string | null);
          break;

        case "reach.clear":
          reach.clear();
          result = true;
          break;

        case "input.setValue":
          const [inputSelector, inputValue] = args as [string, string];
          const inputEl = document.querySelector(inputSelector) as HTMLInputElement;
          if (!inputEl) throw new Error(`Input not found: ${inputSelector}`);
          inputEl.value = inputValue;
          inputEl.dispatchEvent(new Event('input', { bubbles: true }));
          inputEl.dispatchEvent(new Event('change', { bubbles: true }));
          result = true;
          break;

        case "window.scrollTo":
          window.scrollTo(args[0] as number, args[1] as number);
          result = true;
          break;

        case "element.scrollIntoView":
          const scrollEl = document.querySelector(args[0] as string);
          if (!scrollEl) throw new Error(`Element not found: ${args[0]}`);
          scrollEl.scrollIntoView({ behavior: 'smooth', block: 'center' });
          result = true;
          break;

        // Where the preview is right now, for an editor that has just opened
        // and must follow it. The same reading a scroll reports, asked for
        // instead of waited for: an unscrolled page never reports at all.
        // Unlike the report it ignores _scrollSyncLock — that lock hides the
        // echo of a scroll the editor caused, and a question is not an echo.
        case "scrollPosition":
          result = readScrollPosition(window);
          break;

        case "scrollToSourceLine": {
          // Strict === true (not truthy): coercing 1/"true"/{} would honour
          // buggy callers; ignoring them keeps the RPC to its typed contract.
          const moved = scrollToSourceLine(window, args[0] as number, {
            atTop: args[1] === true,
            atBottom: args[2] === true,
            onlyIfOffscreen: args[3] === true,
          });
          if (moved.scrolled) {
            _scrollSyncLock = true;
            _lockedAt = Date.now();
            setTimeout(() => { _scrollSyncLock = false; }, 400);
          }
          result = moved.line;
          break;
        }

        case "find":
          // window.find(aString, caseSensitive, backwards, wrapAround)
          // Used by PreviewFindController to highlight matches in the rendered page.
          result = window.find(args[0] as string, args[1] as boolean, args[2] as boolean, args[3] as boolean);
          break;

        default:
          throw new Error(`Method not allowed: ${method}`);
      }
    } catch (err: unknown) {
      error = err instanceof Error ? err.message : String(err);
    }

    window.parent.postMessage(
      { type: "moss-rpc-result", id, result, error },
      "*"
    );
  });

  // ============================================================
  // URL Change Reporter
  // ============================================================

  // True when the current document is the preview server's synthetic 404 page,
  // detected via the `<meta name="moss-not-found">` marker the server stamps
  // (router.rs). The shell uses this to retry a rename-navigation that raced
  // ahead of the generation being published — see preview-actions.ts
  // `decideRenameRetry`. Matching the marker (not the "Not Found" title) avoids
  // false positives from a real page that happens to be titled "Not Found".
  function isNotFoundPage(): boolean {
    return !!document.querySelector('meta[name="moss-not-found"]');
  }

  // The document's REAL navigation type ("navigate" | "back_forward" |
  // "reload"). Sent ONLY with the document-load notification: for
  // popstate/hashchange re-notifications the performance entry still
  // describes the original load, not the same-document traversal, so those
  // omit it. The shell uses this to classify echoes by what the iframe
  // actually did — guessing from pendingNavType alone let the parent stack
  // drift from the iframe's session history (dead forward button).
  function documentNavType(): string | undefined {
    try {
      const entry = performance.getEntriesByType("navigation")[0] as
        | PerformanceNavigationTiming
        | undefined;
      return entry?.type;
    } catch {
      return undefined;
    }
  }

  function notifyNavigation(navType?: string): void {
    window.parent.postMessage(
      {
        type: "moss-navigation",
        url: location.href,
        title: document.title,
        notFound: isNotFoundPage(),
        navType,
        // Additive capability flag: this bridge answers `moss-capture-request`
        // (capture/responder.ts). A parent talking to an older bridge sees it
        // undefined.
        capture: true,
      },
      "*"
    );
  }

  // Initial notification — the only one that carries the document's real
  // navigation type (see documentNavType).
  notifyNavigation(documentNavType());
  forceRepaint();

  // ============================================================
  // Missing-image placeholder upgrade (preview/editor ONLY)
  // ============================================================
  // The placeholder in <head> gives any picture that fails an empty stand-in
  // (class .moss-img-fallback); here the live grid is laid over its exact box.
  // Both exist only in pages the preview server serves. See
  // ./blueprint-fallback.ts.
  installBlueprintFallback();
  // A plugin listing that waits on the folder's trust says so where it would be.
  installStyleOffNotice();

  // Handle popstate (back/forward navigation). Wrapped: the listener must
  // not leak the Event object into notifyNavigation's navType parameter.
  window.addEventListener("popstate", () => notifyNavigation());

  // Handle hashchange
  window.addEventListener("hashchange", () => notifyNavigation());

  // A document load leaving this page is told to the shell before the frame
  // unloads, so a build that lands meanwhile yields to it instead of reloading
  // the page being left, which would cancel the load. Site scripts navigate
  // too (search, the series keys, forms), so where the Navigation API exists
  // every push or replace that loads a document is read from it; elsewhere
  // only a link click is. A same-document change (pushState, replaceState, a
  // #fragment) loads nothing, so announcing it would hold off the next refresh.
  type NavigateEvent = Event & { navigationType: string; downloadRequest: string | null; destination: { url: string; sameDocument: boolean } };
  const navigation = (window as unknown as { navigation?: EventTarget }).navigation;
  const announceLeaving = (url: string) => {
    leavingUntil = performance.now() + 10_000;
    window.parent.postMessage({ type: "moss-navigation-start", url }, "*");
  };
  if (isShellMounted && navigation) {
    navigation.addEventListener("navigate", (event) => {
      const e = event as NavigateEvent;
      if ((e.navigationType === "push" || e.navigationType === "replace") && !e.destination.sameDocument && e.downloadRequest === null) {
        announceLeaving(e.destination.url);
      }
    });
  }

  // ============================================================
  // Link Click Interceptor
  // ============================================================
  // Handles two cases:
  // 1. External links (http/https or data-external) -> open in browser
  // 2. Internal links -> navigate via resolved URL

  document.addEventListener(
    "click",
    (event: MouseEvent) => {
      const anchor = (event.target as Element).closest("a");
      if (!anchor) return;

      const href = anchor.getAttribute("href");
      if (!href) return;

      // A gallery image's link is the full-screen viewer's trigger; the site
      // script opens the viewer, so navigating to the image file would pre-empt it.
      if (shouldLeaveClickToPage(anchor)) return;

      // Skip special links (including potentially dangerous URL schemes)
      if (
        href.startsWith("#") ||
        href.startsWith("javascript:") ||
        href.startsWith("mailto:") ||
        href.startsWith("data:") ||
        href.startsWith("vbscript:")
      ) {
        return;
      }

      // Check if link should open externally:
      // 1. Absolute HTTP/HTTPS URLs
      // 2. Links with data-external attribute (e.g., RSS feeds)
      const isAbsoluteExternal =
        href.startsWith("http://") || href.startsWith("https://");
      const hasExternalAttr = anchor.hasAttribute("data-external");

      if (isAbsoluteExternal || hasExternalAttr) {
        event.preventDefault();
        event.stopPropagation();

        // Resolve relative URLs to absolute for data-external links
        const absoluteUrl = isAbsoluteExternal
          ? href
          : new URL(href, window.location.href).href;

        window.parent.postMessage(
          { type: "open-external-link", url: absoluteUrl },
          "*"
        );
        return;
      }

      // Internal link: navigate via URL resolution.
      //
      // No cache-busting needed — server sets Cache-Control: no-cache, no-store
      // and strips conditional request headers, so every request hits the server.
      //
      // Propagate the shell marker (`__moss_shell`) so the next document
      // also gets the `moss-shell-frame` class server-side and avoids the
      // first-paint flash. We only propagate when WE are shell-mounted
      // (isShellMounted above) — never propagate
      // out of a nested iframe. This keeps nested cover/embed iframes
      // free of the marker even if the bridge were somehow loaded inside
      // them. See `iframe_bridge.rs::SHELL_MARKER` for the contract.
      event.preventDefault();
      const url = new URL(href, window.location.href);
      if (isShellMounted) {
        url.searchParams.set("__moss_shell", "1");
        if (!navigation && loadsDocument(anchor, url, new URL(location.href))) announceLeaving(url.href);
      }
      window.location.href = url.href;
    },
    true
  );

  // ============================================================
  // Click-to-Source Handler (Preview → Editor navigation)
  // ============================================================
  // Preview-click vocabulary: single click = reveal (editor scrolls + flashes, focus stays here),
  // double click = jump (editor focused, caret placed). Disambiguation is by
  // click count — see click-vocabulary.ts for why there is no delay timer.
  // Native word-selection from the double click is left alone: the message
  // carries the words, so the editor selects the same ones.
  const selection = installSelectionSync(window);

  function postSourceTarget(event: MouseEvent, eventType: 'click' | 'dblclick'): void {
    // Don't interfere with link navigation
    if ((event.target as Element).closest('a')) return;

    const interaction = classifyClickGesture(eventType, event.detail);
    if (!interaction) return;

    const target = resolveSourceTarget(event.target as Element);
    if (!target) return;

    const words = interaction === 'dblclick' ? selection.takeWords(event.target as Element) : null;
    const endLine = target.kind === 'body-line' ? target.endLine ?? target.line : target.kind === 'body-range' ? target.endLine : null;

    window.parent.postMessage({
      type: 'moss-source-target',
      target: words && endLine !== null ? { ...target, span: { ...words, endLine } } : target,
      interaction,
    }, '*');
  }

  installViewerGuard(document);
  document.addEventListener('click', (event: MouseEvent) => postSourceTarget(event, 'click'));
  document.addEventListener('dblclick', (event: MouseEvent) => postSourceTarget(event, 'dblclick'));

  installContextMenu(window);

  installPoint(window);

  // A press here is a different document: it never bubbles into the shell, and
  // blur cannot stand in once focus is already in this iframe — the state a
  // right-click leaves behind, which is why the shell's own preview context
  // menu could not be dismissed by clicking the page it was about. Capture
  // phase, so a page that stops propagation cannot strand the menu. See
  // dismiss-outside.ts.
  document.addEventListener("mousedown", () => {
    window.parent.postMessage({ type: "moss-preview-pointerdown" }, "*");
  }, true);

  // ============================================================
  // Keyboard Shortcut Handler (Cmd+R / Ctrl+R to refresh)
  // ============================================================
  // When the iframe has focus, keyboard events don't reach the parent
  // window. We capture Cmd+R/Ctrl+R here and notify the parent to refresh.

  document.addEventListener("keydown", (event: KeyboardEvent) => {
    // Cmd+R (macOS) or Ctrl+R (Windows/Linux)
    if ((event.metaKey || event.ctrlKey) && event.key === "r") {
      event.preventDefault();
      window.parent.postMessage({ type: "moss-refresh-request" }, "*");
    }

    // Escape key forwarding (for immersive fullscreen exit)
    // When the interactive iframe has focus, Escape events don't reach the
    // article page where immersive-mode.ts listens. Forward via postMessage.
    if (event.key === "Escape") {
      window.parent.postMessage({ type: "moss-escape-key" }, "*");
    }

    // Preview zoom forwarding (iframe focus path).
    // Cmd+=, Cmd++ → zoom in; Cmd+- → zoom out; Cmd+0 → reset.
    // These are consumed here so the shell's initializeKeyboardShortcuts does
    // not also fire (it only fires when the SHELL window has focus, not the iframe).
    if (event.metaKey || event.ctrlKey) {
      if (event.key === "=" || event.key === "+") {
        event.preventDefault();
        window.parent.postMessage({ type: "moss-zoom-request", delta: 1 }, "*");
      } else if (event.key === "-") {
        event.preventDefault();
        window.parent.postMessage({ type: "moss-zoom-request", delta: -1 }, "*");
      } else if (event.key === "0") {
        event.preventDefault();
        window.parent.postMessage({ type: "moss-zoom-request", delta: 0 }, "*");
      }
    }
  });

  // Trackpad swipe back/forward (macOS): wheel events over the preview land
  // in this iframe, never the shell — see bridge/swipe-gesture.ts.
  installSwipeNavigation(window);

  // Ambient chrome colour. Shell-mounted only: this reports the page's own
  // colours up so the titlebar can look translucent over content that no
  // longer passes beneath it. See bridge/chrome-ambient.ts.
  if (isShellMounted) {
    chromeAmbient = startChromeAmbient(window, (colors) => {
      window.parent.postMessage({ type: "moss-chrome-ambient", colors }, "*");
    });
    // Site identity: the accent token, for the shell's chrome veil and mobile
    // room wash. Nulls are posted too — a token-less page must clear the
    // previous page's sticky tint. See bridge/site-accent.ts.
    startSiteAccent(window, (color) => {
      window.parent.postMessage({ type: "moss-site-accent", color }, "*");
    });
    // The page's backdrop, which the shell turns into `data-chrome-theme`.
    // Owned here rather than in link-preview.ts so it cannot be switched off by
    // `[site].link_preview` — see iframe-bridge-theme.ts for the full story.
    pageColor = startPageColor(window, (color) => {
      window.parent.postMessage({ type: "moss-page-color", color }, "*");
    });
  }


  // ============================================================
  // Asset Path Resolution
  // ============================================================
  // HTML attributes use document-relative paths (e.g., "../clip.mp4") set by
  // adjust_relative_paths_for_pretty_urls, while AssetReady events use
  // site-root-relative paths (e.g., "videos/clip.mp4") from build.rs.
  //
  // toAbsPath resolves document-relative attributes to absolute URL paths
  // using the browser's own URL resolution, making them comparable to
  // event paths (which just need a "/" prefix).
  //
  // The conversion itself is `normPath` in ./asset-urls — shared with the
  // blueprint placeholder rather than reimplemented, which is what this helper's
  // two former hand-synced twins were.
  const toAbsPath = (rel: string | null): string => normPath(rel ?? "");

  // ============================================================
  // Asset Ready Handler (Placeholder Swapping)
  // ============================================================
  // Parent posts moss-asset-ready messages when background assets
  // (images, video thumbnails, converted MP4s) become available.
  // Images: cache-bust src, remove LQIP background on load.
  // Thumbnails: set poster on matching video elements.
  // Videos: load matching video elements that hold no data yet.

  // Apply a single asset swap against the CURRENT DOM. Returns the number of
  // elements matched (0 = nothing in the DOM references this asset yet). Pure
  // w.r.t. the buffering below — the message handler decides whether to buffer.
  function applyAssetSwap(assetType: string, eventAbsPath: string): number {
    let matched = 0;
    if (assetType === "thumbnail") {
      // Thumbnail event sends the actual .thumb.jpg path directly
      // (no more re-deriving from .mov source — see asset_paths::to_thumb in Rust)
      document
        .querySelectorAll<HTMLVideoElement>("video[data-thumb-src]")
        .forEach((video) => {
          if (toAbsPath(video.getAttribute("data-thumb-src")) === eventAbsPath) {
            video.setAttribute("poster", eventAbsPath);
            matched++;
          }
        });
    } else if (assetType === "video") {
      // Pick up the now-available MP4. A rebuild announces every video again, and `load()` stops and rewinds
      // one that has its file, so only a video holding nothing loads, and goes on if it had been started.
      document
        .querySelectorAll<HTMLVideoElement>("video[data-placeholder-src]")
        .forEach((video) => {
          if (toAbsPath(video.getAttribute("src")) === eventAbsPath) {
            if (video.readyState === HTMLMediaElement.HAVE_NOTHING) {
              const started = !video.paused;
              video.load();
              if (started) video.play().catch(() => {});
            }
            video.removeAttribute("data-placeholder-src");
            matched++;
          }
        });
    } else if (assetType === "stylesheet") {
      matched += swapStylesheet(eventAbsPath, Date.now());
    } else if (assetType === "image") {
      // 2026-05-20: matching is by URL against <img src> and <source srcset>,
      // not the legacy data-placeholder-src attribute. Mutating a srcset
      // triggers fresh source-set selection on the parent <picture> per HTML
      // spec; combined with Cache-Control: no-store on the placeholder response
      // this re-fetches the real bytes. For <img src>: cache-bust + LQIP cleanup.
      const stamp = Date.now();

      // srcset matches: <source srcset> inside a <picture>, and the bare
      // <img srcset> ladder html_post.rs also emits.
      //
      // Match per CANDIDATE, not against the whole attribute. moss emits
      // ladders (`photo.w800.webp 800w, photo.w1600.webp 1600w`), so the old
      // whole-string compare matched only single-candidate sources — every
      // laddered cover silently failed to swap and sat on its placeholder until
      // a reload.
      document
        .querySelectorAll<HTMLElement>("source[srcset], img[srcset]")
        .forEach((el) => {
          const srcset = el.getAttribute("srcset") || "";
          if (srcsetMatches(srcset, eventAbsPath)) {
            el.setAttribute("srcset", bustSrcset(srcset, stamp));
            matched++;
          }
        });

      // <img src> matches (original URLs and raw-HTML markdown <img>)
      document
        .querySelectorAll<HTMLImageElement>("img[src]")
        .forEach((img) => {
          const refetch = refetchSrc(img.getAttribute("src") || "", eventAbsPath, stamp);
          if (refetch !== null) {
            img.src = refetch;
            img.addEventListener("load", () => {
              img.style.removeProperty("background-image");
              img.style.removeProperty("background-size");
            }, { once: true });
            matched++;
          }
        });
    }

    // Finally: undo any blueprint placeholder standing on this asset.
    //
    // A placeheld <img> is INVISIBLE to every selector above — the placeholder
    // moves `src`/`srcset` into `data-moss-ph-*` so the browser stops
    // re-selecting a URL it already failed on. Only the placeholder module knows
    // those attribute names, so we call through the handle it publishes rather
    // than duplicating them here. Without this call a pending image that errored
    // once matched nothing forever, the swap buffer evicted it after 20 futile
    // drains, and the blueprint grid survived until the user pressed Cmd+R.
    //
    // Runs for EVERY asset type: a missing video poster is an <img> too (the old
    // thumb-swap.js existed only to handle that one case).
    const placeholder = (window as unknown as {
      __mossAssetPlaceholder?: { restore(absPath: string): number };
    }).__mossAssetPlaceholder;
    matched += placeholder?.restore(eventAbsPath) ?? 0;

    return matched;
  }

  // Buffer for swaps that race ahead of the reload's parse (the signal arrives
  // before the matching element exists). The bookkeeping (dedup, bound,
  // clear-on-navigation, drain-and-evict) lives in the unit-tested
  // asset-swap-buffer module; here we wire it to the real DOM apply + a
  // MutationObserver that replays as elements appear.
  const swapBuffer = createAssetSwapBuffer({
    apply: applyAssetSwap,
    currentUrl: () => location.href,
  });
  let pendingObserver: MutationObserver | null = null;

  window.addEventListener("message", (e: MessageEvent) => {
    if (e.data?.type !== "moss-asset-ready") return;

    const { assetType, path } = e.data;
    // Event paths are site-root-relative ("videos/clip.thumb.jpg").
    // Prepend "/" to get the absolute URL path that toAbsPath produces.
    const eventAbsPath = "/" + path;

    // Try immediately; if nothing in the DOM references this asset yet, the
    // buffer holds it and the observer replays once the element appears.
    if (swapBuffer.handle(assetType, eventAbsPath) === "buffered" && !pendingObserver) {
      pendingObserver = new MutationObserver(() => {
        swapBuffer.drain();
        if (swapBuffer.size() === 0 && pendingObserver) {
          pendingObserver.disconnect();
          pendingObserver = null;
        }
      });
      pendingObserver.observe(document.documentElement, { childList: true, subtree: true });
    }
  });

  // ============================================================
  // Scroll Sync: Preview → Editor
  // ============================================================
  // Observes user scroll and reports {url, line, atTop} to the parent
  // window, which forwards to the editor. The atTop flag carries
  // "user is in the chrome-visible region of the preview" — independent
  // of whether any data-source-line element is currently in view.

  let _scrollThrottleTimer: ReturnType<typeof setTimeout> | null = null;

  const readerInput = trackReaderInput(window);
  // The lock hides the echo of a scroll the editor asked for; the reader acting since it began is no echo.
  let _lockedAt = 0;
  const lockedOut = () => _scrollSyncLock && !readerInput.since(_lockedAt);

  function reportScrollPosition(): void {
    if (lockedOut()) return;
    const { line, atTop, atBottom } = readScrollPosition(window);
    // A reader below the authored body still owns the preview position.
    const hand = readerInput.isHand();
    if (line > 0 || atBottom || hand) {
      window.parent.postMessage(
        { type: 'moss-scroll-position', url: location.href, line, atTop, atBottom, hand },
        '*'
      );
    }
  }

  window.addEventListener('scroll', () => {
    if (lockedOut() || _scrollThrottleTimer) return;
    _scrollThrottleTimer = setTimeout(() => {
      _scrollThrottleTimer = null;
      reportScrollPosition();
    }, 100);
  }, { passive: true });

  // Scroll-coordination protocol (iframe ↔ shell).
  // The parent shell paints the fake scrollbar (chrome). This iframe is
  // the single source of scroll truth: it reports scroll geometry to the
  // shell and accepts scroll-to commands. The shell never reads scroll
  // from us — it only reflects what we report.
  //
  // Outgoing message: { type: 'moss-iframe-scroll', scrollTop,
  //                     scrollHeight, clientHeight, gen }
  //   - rAF-coalesced: at most one message per frame.
  //   - Sent on scroll, on resize, on ResizeObserver fires, and once
  //     synchronously at startup so the shell can size the thumb before
  //     the user touches anything.
  //
  // Incoming message: { type: 'moss-iframe-scroll-to', scrollTop }
  //   - Shell sends this when the user drags the scrollbar thumb or
  //     wheels over chrome regions (titlebar, scrollbar track).
  //   - We call window.scrollTo synchronously; the resulting scroll
  //     event fires our reporter, closing the loop.
  //
  // `gen` (navigation generation): a counter the shell uses to drop
  // late messages after the iframe navigates.

  let _scrollGen = 0;
  let _scrollRafScheduled = false;

  function reportIframeScroll(): void {
    if (_scrollRafScheduled) return;
    _scrollRafScheduled = true;
    requestAnimationFrame(() => {
      _scrollRafScheduled = false;
      const doc = document.documentElement;
      window.parent.postMessage(
        {
          type: "moss-iframe-scroll",
          scrollTop: window.scrollY,
          scrollHeight: doc.scrollHeight,
          clientHeight: window.innerHeight,
          gen: _scrollGen,
        },
        "*"
      );
    });
  }

  window.addEventListener("scroll", reportIframeScroll, { passive: true });
  window.addEventListener("resize", reportIframeScroll, { passive: true });
  // pageshow fires on bfcache restore as well as initial load
  window.addEventListener("pageshow", (e: PageTransitionEvent) => {
    _scrollGen++;
    reportIframeScroll();
    // bfcache restore: document scripts do NOT re-execute, so the init-time
    // notifyNavigation never fires for this traversal. Without an echo the
    // shell's URL pill goes stale and the traversal watchdog would treat a
    // SUCCESSFUL traversal as phantom and drop real history entries. No
    // navType: the performance entry describes the original load, not this
    // restore — the legacy pendingNavType hint classifies it.
    if (e.persisted) notifyNavigation();
  });
  // Document layout can change without window resize (images load,
  // late-injected content). Track scrollHeight changes too.
  if (document.documentElement) {
    new ResizeObserver(reportIframeScroll).observe(document.documentElement);
  }
  // Initial sync push so the shell has dimensions before any user input
  reportIframeScroll();

  installCaptureResponder();

  window.addEventListener("message", (e: MessageEvent) => {
    if (e.data?.type !== "moss-iframe-scroll-to") return;
    const top = Number(e.data.scrollTop);
    if (!Number.isFinite(top)) return;
    // The shell's scrollbar and the wheel over its chrome are the reader's hand.
    readerInput.touch();
    window.scrollTo(0, top);
  });

  // ============================================================
  // In-place morph (Fix A) — apply a rebuilt page WITHOUT location.reload()
  // ============================================================
  //
  // After a rebuild the parent shell posts { type:'moss-morph', gen }
  // instead of reassigning `iframe.src` / calling location.reload(). We
  // re-FETCH our own current URL (same-origin with the preview server — no
  // CORS, unlike a parent fetch from tauri://localhost) and reconcile our
  // document in place with idiomorph. No cross-origin Window teardown, so
  // no WebKit blank-until-scroll (bug #135275); scroll / undo / focus survive.
  //
  // KEYSTONE: this <script> (the bridge IIFE) is NOT re-executed by a
  // morph — idiomorph matches the unchanged <script> node and REUSES it
  // rather than re-inserting, so every closure and listener in this file
  // persists across morphs. That is what makes an in-bridge morph viable
  // at all. Verified by the jsdom harness, which embeds the shipped bundle and
  // morphs it three times. On ANY failure we tell the parent to fall back to
  // location.reload() — the bridge stays alive to receive the next message.
  //
  // Model: Eleventy Dev Server `reload-client.js` morph branch — it too
  // `fetch`es its own `location.href` and idiomorphs the live document
  // (full <head>+<body>, restore focus). Scope is REFRESH only (same
  // URL), not morph-driven navigation.
  // The live page waits to be quiet before its base is taken (morph-merge.ts): an edit before that has
  // nothing to keep the reader's changes against.
  const watch = (window as unknown as { __mossWatch?: Watch }).__mossWatch ?? null;
  let baseScroll: number | null = null;
  if (authorScriptKeys(document).length > 0) {
    const settle = () => void whenQuiet(document, QUIET_MS, CAP_MS).then((quiet) => {
      if (quiet) { takeBase(); baseScroll = window.scrollY; } else rule(RULED_UNSETTLED);
    });
    if (document.readyState === "complete") settle(); else window.addEventListener("load", settle, { once: true });
  }
  // A page that cannot be merged is tried again each edit, and only a reload says so; the session
  // remembers it by its scripts' addresses (content-hashed, so a changed script is tried again).
  const ruledKey = () => `moss-morph-ruled:${authorScriptKeys(document).join(",")}`;
  const ruled = (): string | null => { try { return sessionStorage.getItem(ruledKey()); } catch { return null; } };
  function rule(cause: string): void { try { sessionStorage.setItem(ruledKey(), cause); } catch { /* storage refused */ } }

  let latestMorph: number | undefined;
  window.addEventListener("message", (e: MessageEvent) => {
    if (e.data?.type !== "moss-morph" || e.source !== window.parent) return;
    const { gen } = e.data as { gen?: number };
    latestMorph = gen;
    const url = location.href; // same-origin; carries ?__moss_shell=1
    const initCount = (window as unknown as { __bridgeInitCount?: number }).__bridgeInitCount;
    const tell = (message: Record<string, unknown>) => window.parent.postMessage({ gen, url, initCount, ...message }, "*");
    // The page cannot be merged: the shell reloads it, and the log says why.
    const decline = (cause: string, scripts: string[]) => tell({ type: "moss-morph-declined", detail: [cause, ...scripts].join(" ") });

    const rebuilt = async (): Promise<{ doc: Document; scripted: Scripted | null; loaded: Loaded | null } | null> => {
      const scripts = await activeAuthorScriptKeys(document);
      if (latestMorph !== gen) return null;
      if (scripts.length === 0) {
        // `cache: "reload"` forces a fresh fetch of the just-rebuilt page.
        const r = await fetch(url, { cache: "reload" });
        if (!r.ok) throw new Error(`morph fetch ${r.status}`);
        return { doc: new DOMParser().parseFromString(await r.text(), "text/html"), scripted: null, loaded: null };
      }
      const cause = ruled() ?? (baseScroll === null ? "not-settled" : (watch?.mutationObservers ?? 0) > 0 ? RULED_OBSERVER : !watch ? "not-watched" : null);
      if (cause) {
        if (cause === RULED_OBSERVER) rule(cause);
        decline(cause, scripts);
        return null;
      }
      const loaded = await loadScripted(url, baseScroll!);
      if (latestMorph !== gen) {
        if (typeof loaded !== "string") disposeScripted(loaded);
        return null;
      }
      if (loaded === "superseded") return null;
      if (loaded === "never-settled") { rule(RULED_UNSETTLED); decline(RULED_UNSETTLED, scripts); return null; }
      const next = (loaded.frame.contentWindow as unknown as { __mossWatch?: Watch }).__mossWatch ?? null;
      if (!next) { disposeScripted(loaded); decline("not-watched", scripts); return null; }
      if (next.mutationObservers > 0) { disposeScripted(loaded); rule(RULED_OBSERVER); decline(RULED_OBSERVER, scripts); return null; }
      next.releaseInert?.();
      return { doc: loaded.doc, scripted: { next, live: watch }, loaded };
    };

    rebuilt()
      .then((page) => {
        if (!page) return;
        const { doc, scripted, loaded } = page;
        try {
          if (latestMorph !== gen) return;
          // A morph REUSES matched <script> nodes and never re-executes them, so a rebuild that changed a site
          // script (the theme author edited it, its content-hashed src changed) would silently not take
          // effect: bail to a full reload so every script re-runs. Permanent scripts (the bridge) are excluded.
          const changedScripts = describeScriptChange(document, doc);
          if (changedScripts) return tell({ type: "moss-morph-failed", error: "script-changed", changedScripts });
          const merged = mergePage(doc, scripted);
          if (merged.risk) return decline(merged.risk, []);
          // Re-assert the shell-driven theme (the fetched HTML may carry another; fixed sites keep their own
          // policy), the shell chrome class and the device mode, none of which the served bytes carry. Only on a
          // real difference, since a same-value write still queues a mutation record (reporters re-fire).
          if (currentShellTheme && !document.documentElement.hasAttribute("data-moss-color-scheme") && document.documentElement.getAttribute("data-theme") !== currentShellTheme) {
            document.documentElement.setAttribute("data-theme", currentShellTheme);
          }
          if (isShellMounted) document.documentElement.classList.add("moss-shell-frame");
          applyDeviceMode(currentDeviceMobile);
          // Tell site scripts (theme.ts et al.) the DOM was patched, so what binds once at script-init time can
          // re-scan for elements that only now exist; listeners are expected to be idempotent per element.
          document.dispatchEvent(new CustomEvent("moss-morph-patched"));
          // A merge is a pure in-place update: no navigation or scroll signal (a same-URL re-notify made the
          // shell run scroll-restore and yank the editor). `data-theme` is untouched, so the reporters'
          // observer never fires; this path asks for a re-read explicitly.
          pageColor?.fire();
          chromeAmbient?.fire();
          forceRepaint();
          tell({
            type: "moss-morph-applied",
            // The title, so the shell's nav pill recovers when a merge changed it (a merge is not a navigation).
            title: document.title,
            added: merged.added,
            removed: merged.removed,
          });
        } finally {
          if (loaded) disposeScripted(loaded);
        }
      })
      .catch((err: unknown) => {
        // Bridge stays alive; parent falls back to location.reload().
        const eo = err as { name?: string; message?: string };
        tell({ type: "moss-morph-failed", error: eo?.name ? `${eo.name}: ${eo.message ?? ""}` : String(err) });
      });
  });
})();
