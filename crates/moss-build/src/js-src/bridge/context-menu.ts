/**
 * context-menu.ts — right-click context for the preview iframe.
 *
 * Design-vocabulary rule: "Every surface owns its right-click; the native
 * webview menu never leaks." Inside the previewed
 * page the native WebKit menu offered Reload/Back/Forward (bypassing the
 * shell's navigation orchestration) and "Copy Link" (handing out localhost
 * dev-server URLs), so the bridge suppresses it and reports the click's
 * context UP to the shell, which renders the moss menu with the shared
 * ctx-menu primitive.
 *
 * The one deliberate non-suppression: editable targets (inputs, textareas,
 * contenteditable — e.g. a site's search box). WebKit's editable menu carries
 * Paste, which no shell-rendered menu can offer (the clipboard belongs to the
 * focused webview), so suppressing there would take a capability away and
 * give nothing back.
 *
 * Coordinates are the iframe's own viewport CSS px (event.clientX/Y). The
 * shell translates them into shell-viewport coordinates using the iframe
 * element's bounding rect — which already reflects the preview-zoom CSS
 * transform — so no zoom math lives here.
 *
 * Standalone module (swipe-gesture.ts pattern): pure payload construction is
 * unit-tested in __tests__/context-menu.test.ts; iframe-bridge.ts only calls
 * `installContextMenu`.
 */

import { ANNOTATED, fileOf, resolveSourceTargets, themeRules, type SourceTarget } from "./source-target";

/** What the shell needs to build the menu. Posted to window.parent. */
export interface PreviewContextPayload {
  type: "moss-context-menu";
  /** Pointer position in the IFRAME's viewport CSS px (pre-zoom). */
  x: number;
  y: number;
  /** The iframe document's current URL at click time. */
  page: string;
  /** Source targets under the cursor, nearest first; empty when none. */
  targets: SourceTarget[];
  /** Theme-sheet selectors that style the clicked element; empty when none. */
  styles: ReturnType<typeof themeRules>;
  /** Absolute URL of the enclosing <a>, or null. */
  link: string | null;
  /** Absolute URL of the <img> under the cursor, or null. */
  image: string | null;
  /**
   * Which of the pictures sharing that picture's source line or range it is,
   * counted in page order from 0; null with no picture. Two pictures on one
   * line are told apart by it, since a URL can repeat on a line.
   */
  imageIndex: number | null;
  /** Current selection text (trimmed), or null when collapsed/empty. */
  selection: string | null;
  paragraph?: { block: string; offset: number; text: string };
}

/**
 * True when the native menu should stay: the click landed in an editable
 * region whose WebKit menu offers Paste/spelling — capabilities a
 * shell-rendered menu cannot replace.
 */
export function isEditableTarget(el: Element | null): boolean {
  if (!el) return false;
  const tag = el.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
  // `=== true` (not truthy): jsdom leaves isContentEditable undefined.
  return el instanceof HTMLElement && el.isContentEditable === true;
}

/** Href schemes that must never surface as a copyable link. */
function isCopyableHref(href: string): boolean {
  return !(
    href.startsWith("#") ||
    href.startsWith("javascript:") ||
    href.startsWith("data:") ||
    href.startsWith("vbscript:")
  );
}

export interface BuildContextOptions {
  x: number;
  y: number;
  /** The iframe document's URL (location.href). */
  pageHref: string;
  /** Raw selection string (window.getSelection()?.toString()). */
  selection: string | null | undefined;
}

const SOURCE = "[data-source-line],[data-source-range]";

/** The picture's place among the pictures annotated with the same line or range in the same file. */
function pictureIndex(img: HTMLImageElement): number {
  const owner = img.closest(SOURCE);
  if (!owner) return 0;
  const key = (i: Element) => {
    const o = i.closest(SOURCE);
    const file = fileOf(i) ?? "";
    // A marquee's second copy of each picture is hidden; it is counted among the copies.
    const copy = i.closest('[aria-hidden="true"]') !== null;
    return o ? `${file}|${o.getAttribute("data-source-line") ?? ""}|${o.getAttribute("data-source-range") ?? ""}|${copy}` : null;
  };
  const mine = key(img);
  return Array.from(img.ownerDocument.querySelectorAll("img")).filter((i) => key(i) === mine).indexOf(img);
}

/**
 * Build the context payload for a right-click on `el`. Pure: no listeners,
 * no postMessage — jsdom-testable.
 */
export function buildContextPayload(
  el: Element | null,
  opts: BuildContextOptions,
): PreviewContextPayload {
  let link: string | null = null;
  // A gallery picture's link is moss's full-screen viewer, not a link the author wrote.
  const anchor = el?.closest("a:not(.moss-gallery-link)") ?? null;
  const href = anchor?.getAttribute("href");
  if (href && isCopyableHref(href)) {
    try {
      // mailto: et al. resolve fine and ARE copyable addresses.
      link = new URL(href, opts.pageHref).href;
    } catch {
      link = null;
    }
  }

  let image: string | null = null;
  const img = el?.closest("img") as HTMLImageElement | null;
  if (img) {
    // currentSrc reflects source-set selection (the <picture> ladder); fall
    // back to the raw attribute resolved against the document.
    const raw = img.currentSrc || img.getAttribute("src") || "";
    if (raw) {
      try {
        image = new URL(raw, opts.pageHref).href;
      } catch {
        image = null;
      }
    }
  }

  const selText = (opts.selection ?? "").trim();

  return {
    type: "moss-context-menu",
    x: opts.x,
    y: opts.y,
    page: opts.pageHref,
    targets: resolveSourceTargets(el),
    styles: themeRules(el),
    link,
    image,
    imageIndex: img ? pictureIndex(img) : null,
    selection: selText.length > 0 ? selText : null,
  };
}

// The clicked paragraph's words, which find it when its line is out of date,
// and the selection within it (`text` empty without one). DOM ranges and
// CodeMirror both count UTF-16 units. Keep the occurrence, since the same words
// may appear twice within one paragraph.
function clickedParagraph(el: Element | null, selection: Selection | null, text: string | null) {
  const p = el?.closest(ANNOTATED);
  if (!p?.matches("p[data-source-line]")) return;
  const block = p.textContent ?? "";
  const unselected = { block, offset: 0, text: "" };
  if (!text || selection?.rangeCount !== 1) return unselected;
  const range = selection.getRangeAt(0);
  if (!p.contains(range.commonAncestorContainer)) return unselected;
  const prefix = range.cloneRange();
  prefix.selectNodeContents(p);
  prefix.setEnd(range.startContainer, range.startOffset);
  const raw = range.toString();
  if (raw.trim() !== text) return unselected;
  const offset = prefix.toString().length + raw.indexOf(text);
  return block.startsWith(text, offset) ? { block, offset, text } : unselected;
}

/**
 * Suppress the native context menu and post the moss context payload to the
 * shell. Editable targets keep the native menu (see isEditableTarget).
 */
export function installContextMenu(win: Window): void {
  win.document.addEventListener("contextmenu", (event: MouseEvent) => {
    const el = event.target instanceof Element ? event.target : null;
    if (isEditableTarget(el)) return; // native editable menu stays (Paste)

    event.preventDefault();
    const selection = win.getSelection();
    const payload = buildContextPayload(el, {
      x: event.clientX,
      y: event.clientY,
      pageHref: win.location.href,
      selection: selection?.toString(),
    });
    payload.paragraph = clickedParagraph(el, selection, payload.selection);
    win.parent.postMessage(payload, "*");
  });
}
