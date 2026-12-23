/**
 * The starter frame — the right pane's "previewing starters" surface.
 *
 * Every available starter (within `preloadIndices`'s cap) gets its OWN
 * guest iframe, created once and never navigated, reparented, or reordered
 * again — WebKit destroys an `<iframe>`'s browsing context (reloading the
 * guest page) the moment it is removed from the document, even for a
 * remove-then-reinsert that puts it right back where it was, so switching
 * the previewed starter has to stay a plain opacity crossfade between two
 * already-painted guests, stacked with `z-index` rather than DOM position.
 * A guest not yet painted shows its poster until its own first `moss-
 * navigation` message, then the poster fades (and is removed from the DOM,
 * not just hidden — see `fadePoster`'s doc on why that matters for hit-
 * testing). Each guest wrapper carries a `data-state` of `active` (topmost,
 * fading in), `leaving` (the guest active just before this switch, held
 * underneath at full opacity until the incoming one is opaque), or `idle`
 * (every other guest) — see `shared/starters/active-guest.ts`'s
 * `guestState` and `style.css`'s `.moss-starter-guest` rule for the timing.
 * Hit-testing and wheel scroll land on the active guest because it is the
 * only one with a raised `z-index` — never `pointer-events`/`visibility`,
 * which in WebKit still lets wheel gestures through to the guest underneath.
 *
 * `#moss-preview-iframe` plays no part in any of this — it stays on the
 * open folder's own site, untouched, for as long as the picker is up. That
 * is also what keeps a previewed starter's own accent/ambient-band chrome
 * tinting from ever reaching the app's own chrome: `NavigationManager`
 * only reacts to messages whose `event.source` is `#moss-preview-iframe`'s
 * contentWindow, and a guest is a different element with a different
 * contentWindow — structurally invisible to it, not filtered by a new
 * guard. (Routing the accent through the shared iframe `NavigationManager`
 * tracks would tint the shell's chrome.)
 *
 * A sibling of the waiting screen and the threshold screen (`../screen/
 * surface.ts`, `../threshold/threshold-screen.ts`): rendered into the SAME
 * `#moss-preview-overlay` slot, through the SAME `renderScreen`/`OverlaySlot`
 * the other two use. This module owns no grid of its own — see
 * `starter-frame-bridge.ts` for how it shares `PreviewManager`'s.
 *
 * `renderScreen` replaces the overlay's markup wholesale (it has no
 * partial-update mode), so it is called exactly ONCE per picker session
 * (`show()`, the first `starter-switch-to` after the picker opens) — every
 * guest iframe created afterwards is a plain `appendChild`, never rebuilt,
 * so a resize or a theme flip can never cost a reload.
 */

import { escapeHtml } from "@symbiosis-lab/moss-ui/ui/preview/screen/shell";
import { renderScreen } from "@symbiosis-lab/moss-ui/ui/preview/screen/overlay-slot";
import { guestState } from "../../shared/starters/active-guest";
import { MOBILE_VIEWPORT, designViewport, frameSize, mobileFrameSize, posterCovers, type FrameSize } from "../../shared/starters/grid-layout";
import { preloadIndices } from "../../shared/starters/preload-indices";
import { posterForTheme, posterSrc, type StarterRow } from "../../shared/starters/starter-row";
import { progressOf, type StarterState, type StarterStateRow, type StarterStore } from "../../shared/starters/starter-store";
import { IframeRPC } from "@symbiosis-lab/moss-ui/ui/preview/iframe-rpc";
import type { Guest } from "./starter-guest";
import { InPagePrints, frameGeometry } from "./inpage-prints";
import { t } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { createWatercolorDriver, type Rect, type WatercolorDriver } from "./watercolor/driver";
import { createPickerSim, pickerGround } from "./watercolor/create-sim";
import { PrintCache } from "./watercolor/prints";
import { debug, info } from "@symbiosis-lab/moss-ui/ui/log";
import { createCaptureScheduler, type CaptureScheduler } from "./watercolor/capture-scheduler";
import { cssMs } from "./css-time";

/** How long a guest's own poster takes to fade once its bridge reports
 *  ready, before being removed from the DOM — independent of the switch
 *  crossfade's own (asymmetric, CSS-custom-property-driven) timing in
 *  style.css's `.moss-starter-guest` rule; this is purely "how long until a
 *  loaded guest's poster is gone for good". */
const POSTER_FADE_MS = 200;

/** A frame or two for the guest to paint after the event that triggered a
 *  capture (a switch settling, a navigation message, its poster going away). */
const PAINT_MS = 50;
/** A guest's first `moss-navigation` only says its bridge is up; its fonts and first paint come after. Its
 *  bridge also reports every layout change (a late font or image resizing the document), so the poster
 *  waits until the guest has been quiet this long, which is what "fonts loaded, painted" looks like from
 *  outside a cross-origin iframe. */
const REVEAL_QUIET_MS = 250;
/** The longest a poster waits for the guest to go quiet (a page that keeps re-laying itself out). */
const REVEAL_CAP_MS = 2500;
/** How long a ready starter's guest waits before asking for its URL a second time. Exported for tests. */
export const PREVIEW_RETRY_MS = 1000;
/** How long a scroll must stay quiet before the guest counts as at rest. */
const SCROLL_IDLE_MS = 200;
/** After a resize, theme flip or device toggle the guest repaints on its own
 *  schedule and says nothing; wait this long before re-capturing it. */
const ENVIRONMENT_SETTLE_MS = 300;
/** The longest a leg start holds for a capture already in flight before the
 *  switch crossfades instead. */
const CAPTURE_WAIT_MS = 400;

/** Decodes `starter_snapshot_rect`'s PNG bytes (the command answers with a
 *  raw binary IPC response, so they arrive as an `ArrayBuffer`). */
function decodeSnapshot(bytes: ArrayBuffer): Promise<ImageBitmap> {
  return createImageBitmap(new Blob([bytes], { type: "image/png" }));
}

export interface StarterFrameDeps {
  /** Raise the shared overlay (grid running, canvas kept) and return its
   *  container, or null if the overlay element isn't in the DOM yet. */
  raise: () => HTMLElement | null;
  /** Take the overlay back down — only called on full exit (back to cards). */
  clear: () => void;
  /** The active guest reported a new title (its own `moss-navigation`
   *  message) — the bridge uses this to keep the address pill's title
   *  current without repointing `NavigationManager` at a guest (see
   *  `starter-frame-bridge.ts`'s doc on why that repointing was rejected). */
  onActiveTitle: (title: string) => void;
  /** `starter_snapshot_rect` through `platform/invoke`, injected the same way
   *  `onActiveTitle` and `raise`/`clear` are — `app.ts` owns the Tauri seam, and
   *  the command carries no specta binding (it answers with raw bytes).
   *  Absent where the platform cannot snapshot (only macOS can): the frame
   *  then never builds a wash driver or takes a capture, and every switch
   *  crossfades. A native failure rejects, which counts as "no capture". */
  snapshotRect?: (rect: Rect) => Promise<ArrayBuffer>;
  /** What each starter is doing: a guest shows its poster until its starter is `ready`. */
  store: StarterStore;
  /** `starter_preview`: the served URL of a `ready` starter's preview, or null when it could not be had. */
  previewUrl: (id: string) => Promise<string | null>;
  /** `starter_preview_failed`: no URL came, twice. Rust fails the starter, so its card offers Retry. */
  previewFailed: (id: string) => void;
}

export class StarterFrame {
  private starters: StarterRow[] = [];
  private previewed = 0;
  /** The previewed index just before the current one — `null` until the
   *  first `switchTo()` of a picker session. Feeds `guestState()`'s
   *  `leaving` case; reset alongside `this.guests` in `renderFrame()` so a
   *  fresh picker session starts with no guest owed a leaving fade. */
  private previousActive: number | null = null;
  private container: HTMLElement | null = null;
  private layout: (FrameSize & { frameLeft?: number; frameTop?: number }) | null = null;
  /** The device mode the frame was last laid out for. */
  private lastMobile = false;
  private resizeObserver: ResizeObserver | null = null;
  private darkTheme = false;
  private guests = new Map<number, Guest>();
  private readonly onMessage: (event: MessageEvent) => void;
  /** The watercolour leg driver for this picker session — created once
   *  `renderFrame()` has a `.moss-starter-frame` element to mount into, and
   *  rebuilt on every fresh session (a new `show()`'s own `renderFrame()`
   *  call). `switchTo()` delegates to it; it falls back to the pre-existing
   *  crossfade (`applyCrossfade()`) on its own, per `driver.ts`'s header
   *  doc, whenever WebGL2/the float extension are missing, the context is
   *  lost, `prefers-reduced-motion` is set, or a print can't be sourced. */
  private washDriver: WatercolorDriver | null = null;
  /** Every guest's print, keyed by frame size + theme + device mode (see
   *  `printKey()`); replaced wholesale per picker session because a session's
   *  guests are fresh iframes whose scroll state no stored print describes. */
  private printCache = new PrintCache();
  private modeObserver: MutationObserver | null = null;
  /** Photographs the guest on screen once it is at rest — see `capture-scheduler.ts`. */
  private captures: CaptureScheduler = this.createCaptures();
  /** Prints taken from inside a guest's own page, for guests the native snapshot has not seen. */
  private inPage = new InPagePrints({
    guest: (i) => this.guests.get(i), cache: () => this.printCache, key: () => this.printKey(), changed: () => this.washDriver?.printsChanged(),
    geometry: () => frameGeometry(this.frameEl(), this.layout, this.mobileMode()), wanted: () => this.washDriver?.available() === true,
  });
  /** The guest whose pixels are on screen at rest: the one a capture is OF.
   *  Differs from `previewed` between a hover and its settle. */
  private shown = 0;
  /** False from the moment the view starts changing (crossfade begun, wash
   *  canvas mounted) until it settles; nothing is captured meanwhile, since
   *  the snapshot is of the composited view. */
  private settled = true;
  /** Bumped whenever the composited view starts changing; a capture that
   *  straddles a bump photographed a transition and is dropped. */
  private viewEpoch = 0;
  private settleTimer: ReturnType<typeof setTimeout> | null = null;
  /** `environment()` when the driver was last told about it; see `environmentChanged()`. */
  private lastEnvironment = "";
  private unsubscribeStore: (() => void) | null = null;

  constructor(private readonly deps: StarterFrameDeps) {
    this.onMessage = (event) => this.handleGuestMessage(event);
  }

  setTheme(dark: boolean): void {
    if (dark === this.darkTheme) return;
    this.darkTheme = dark;
    this.syncPosters();
    // Every stored print was drawn in the old palette: the theme is part of
    // `printKey()`, so they stop matching on their own.
    this.environmentChanged();
  }

  /** The preview container's classes changed: a flip of the device mode re-lays the frame out, re-snaps every guest and swaps the posters. */
  private deviceChanged(): void {
    const mobile = this.mobileMode();
    if (mobile !== this.lastMobile) {
      this.lastMobile = mobile;
      this.applySize();
      this.syncPosters();
    }
    this.environmentChanged();
  }

  /** Posters are desktop screenshots: in the phone the element has no `src` and is a plain surface (style.css) until the quiet reveal. */
  private posterSrcFor(guestIndex: number): string | null {
    const row = this.starters[guestIndex];
    return row && !this.mobileMode() ? posterSrc(row, this.darkTheme) : null;
  }

  private syncPosters(): void {
    for (const guest of this.guests.values()) {
      if (!guest.posterImg) continue;
      const src = this.posterSrcFor(guest.index);
      if (src) guest.posterImg.src = src;
      else guest.posterImg.removeAttribute("src");
    }
  }

  /** The frame's size, theme or device mode, or the colour behind it, may have changed. Only a real change
   *  hands a playing leg off and re-records: a ResizeObserver or class mutation that moves none of them
   *  (a layout jitter, an unrelated class on the preview container) must not cut the wash short. */
  private environmentChanged(): void {
    const now = this.environment();
    if (now === this.lastEnvironment) return;
    this.lastEnvironment = now;
    this.washDriver?.printsStale();
    this.captures.schedule(ENVIRONMENT_SETTLE_MS);
  }

  /** What the prints describe (`printKey()`) and what the wash is measured against (`pickerGround()`). */
  private environment(): string {
    return `${this.printKey()}|${pickerGround()}`;
  }

  /** Show the frame (raising the overlay if it isn't already up) with
   *  `starters`, previewing `previewedIndex` — the one-time full render,
   *  then a guest per preloaded starter (poster-only; each gets its real
   *  `src` once its starter is `ready`, see `syncGuest()`). */
  show(starters: StarterRow[], previewedIndex: number): void {
    this.starters = starters;
    this.previewed = previewedIndex;
    if (!this.container) {
      // Listening starts with the frame, not the constructor: `hide()` removes
      // it, and a re-opened picker's guests must be heard again.
      window.addEventListener("message", this.onMessage);
      this.unsubscribeStore = this.deps.store.subscribe((row) => this.starterChanged(row));
      this.container = this.deps.raise();
      if (this.container && typeof ResizeObserver !== "undefined") {
        this.resizeObserver = new ResizeObserver(() => this.applySize());
        this.resizeObserver.observe(this.container);
      }
      // The device toggle is a class on the preview container, not a size
      // change the ResizeObserver is guaranteed to see.
      const preview = this.container?.closest(".moss-preview-container");
      if (preview && typeof MutationObserver !== "undefined") {
        this.modeObserver = new MutationObserver(() => this.deviceChanged());
        this.modeObserver.observe(preview, { attributes: true, attributeFilter: ["class"] });
      }
    }
    this.renderFrame();
    this.shown = this.previewed;
    // Stacking is z-index-by-data-state (ensureGuest sets it on creation),
    // not DOM/preload order, so the previewed index ends up on top
    // regardless of which guest the loop below creates first.
    for (const index of preloadIndices(this.previewed, this.starters.length)) {
      this.ensureGuest(index);
    }
    // Guests exist now, so there is something to record ahead of the first hover.
    this.washDriver?.prepare();
  }

  /** A starter's row changed: update its guest's progress hairline, and load its live page once it is `ready`. */
  private starterChanged(row: StarterStateRow): void {
    for (const guest of this.guests.values()) {
      if (this.starters[guest.index]?.id === row.id) this.syncGuest(guest);
    }
  }

  /** Brings a guest in line with its starter's state. Until the starter is `ready` the guest is only its
   *  poster (plus, while downloading, a quiet progress hairline); then, once, it asks for the served URL
   *  and loads it, and the existing first-paint fade takes the poster away. Not while a wash leg runs:
   *  loading would change the guest's page under a leg that already holds its prints, so `viewSettled`
   *  syncs every guest again once the leg is over. Idempotent, by `liveRequested`. */
  private syncGuest(guest: Guest): void {
    const starter = this.starters[guest.index];
    if (!starter) return;
    const state = this.deps.store.stateOf(starter.id);
    this.paintProgress(guest, state);
    if (state.kind !== "ready" || guest.liveRequested || this.washDriver?.running()) return;
    guest.liveRequested = true;
    void this.loadLive(guest, starter.id, true);
  }

  /** Loads a ready starter's served URL into its guest. A URL that does not come (null, or the call failing)
   *  is asked for once more after `PREVIEW_RETRY_MS`; when that fails too, Rust fails the starter as a failed
   *  download is failed, the card shows it with Retry, and the guest keeps its poster until Retry makes the
   *  starter `ready` again. Rust sends no further row for a starter already `ready`, so nothing else would. */
  private async loadLive(guest: Guest, id: string, again: boolean): Promise<void> {
    const current = () => this.guests.get(guest.index) === guest; // false once the picker closed or reopened
    if (!current()) return;
    const url = await this.deps.previewUrl(id).catch(() => null);
    if (!current()) return;
    if (url) guest.iframe.src = url;
    else if (again) setTimeout(() => void this.loadLive(guest, id, false), PREVIEW_RETRY_MS);
    else {
      guest.liveRequested = false;
      this.deps.previewFailed(id);
    }
  }

  private paintProgress(guest: Guest, state: StarterState): void {
    if (state.kind !== "downloading" || !guest.poster) {
      guest.progress?.remove();
      guest.progress = null;
      return;
    }
    if (!guest.progress) {
      guest.progress = document.createElement("div");
      guest.progress.className = "moss-starter-guest__progress";
      guest.progress.setAttribute("aria-hidden", "true");
      guest.progress.appendChild(document.createElement("span"));
      guest.wrapper.appendChild(guest.progress);
    }
    guest.progress.firstElementChild!.setAttribute("style", `width:${progressOf(state).percent}%`);
  }

  /** Switch the previewed starter: a watercolour leg to whichever guest
   *  exists for `index` (creating a poster-only one on the spot if
   *  hovering outside the initial preload window),
   *  or the plain opacity crossfade when the wash can't run. A no-op if
   *  `index` is already previewed. */
  switchTo(index: number): void {
    if (this.previewed === index) return;
    this.previousActive = this.previewed;
    this.previewed = index;
    // May create the target guest (hovering outside the preload window),
    // which sets its own initial data-state — `applyCrossfade()` (direct,
    // or via the wash driver's own fallback) then sets every guest's
    // data-state from the new (previewed, previousActive) pair, so the
    // just-created one is covered either way. Never touches DOM position:
    // see the module doc for why guests are never reordered.
    this.ensureGuest(index);
    if (this.washDriver) this.washDriver.switchTo(index);
    else {
      void info(`starter leg ${this.previousActive} -> ${index}: crossfade (no native snapshot command)`);
      this.applyCrossfade();
    }
  }

  /** The active guest's RPC handle, for the pill's back/forward buttons —
   *  null before any guest exists for the previewed index (shouldn't
   *  happen once `show()`/`switchTo()` has run, but costs nothing to guard). */
  activeRpc(): IframeRPC | null {
    return this.guests.get(this.previewed)?.rpc ?? null;
  }

  /** Take the overlay down entirely — leaving the picker (back to cards).
   *  Idempotent. */
  hide(): void {
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
    this.modeObserver?.disconnect();
    this.modeObserver = null;
    window.removeEventListener("message", this.onMessage);
    this.unsubscribeStore?.();
    this.unsubscribeStore = null;
    this.washDriver?.dispose();
    this.washDriver = null;
    this.captures.dispose();
    this.inPage.reset();
    if (this.settleTimer !== null) clearTimeout(this.settleTimer);
    this.settleTimer = null;
    this.dropGuests();
    this.deps.clear();
    this.container = null;
    this.layout = null;
  }

  isShowing(): boolean {
    return this.container !== null;
  }

  starterAt(index: number): StarterRow | undefined {
    return this.starters[index];
  }

  private dropGuests(): void {
    for (const guest of this.guests.values()) {
      this.cancelReveal(guest);
      guest.rpc.destroy();
    }
    this.guests.clear();
  }

  private frameEl(): HTMLElement | null {
    return this.container?.querySelector<HTMLElement>(".moss-starter-frame") ?? null;
  }

  private ensureGuest(index: number): Guest {
    const existing = this.guests.get(index);
    if (existing) return existing;

    const wrapper = document.createElement("div");
    wrapper.className = "moss-starter-guest";
    wrapper.dataset.starterIndex = String(index);
    wrapper.dataset.state = guestState(index, this.previewed, this.previousActive);

    const iframe = document.createElement("iframe");
    iframe.className = "moss-starter-guest__iframe";
    wrapper.appendChild(iframe);

    const row = this.starters[index];
    const src = this.posterSrcFor(index);
    let poster: HTMLImageElement | null = null;
    if (row && (src || posterSrc(row, this.darkTheme))) {
      poster = document.createElement("img");
      poster.className = "moss-starter-guest__poster";
      poster.crossOrigin = "anonymous"; // before src: moss-starter:// is another origin, and a tainted print makes texImage2D throw
      if (src) poster.src = src;
      poster.alt = ""; poster.draggable = false;
      wrapper.appendChild(poster);
    }

    this.frameEl()?.appendChild(wrapper);
    const guest: Guest = { index, wrapper, iframe, poster, posterImg: poster, navigations: 0, scrollTop: 0, revealTimer: null, revealCap: null, rpc: new IframeRPC(iframe), painted: false, posterFading: false, liveRequested: false, progress: null, capture: false };
    this.guests.set(index, guest);
    // A poster that finishes loading (or reloads for a theme flip) is a print from that moment.
    poster?.addEventListener("load", () => this.washDriver?.printsChanged());
    this.syncGuest(guest);
    this.washDriver?.printsChanged();
    return guest;
  }

  private handleGuestMessage(event: MessageEvent): void {
    const type = event.data?.type;
    if (type !== "moss-navigation" && type !== "moss-iframe-scroll") return;
    for (const guest of this.guests.values()) {
      if (event.source !== guest.iframe.contentWindow) continue;
      // Navigated, scrolled or re-laid-out: whatever was captured of this
      // guest no longer matches its pixels. (`moss-iframe-scroll` is the
      // guest bridge's rAF-coalesced scroll/resize report.)
      this.printCache.invalidate(guest.index);
      this.inPage.queue(guest.index);
      if (type === "moss-iframe-scroll") {
        if (typeof event.data.scrollTop === "number") guest.scrollTop = event.data.scrollTop;
        if (guest.painted) this.armReveal(guest); // a layout change: the page is not quiet yet
        if (guest.index === this.shown) this.captures.schedule(SCROLL_IDLE_MS);
        return;
      }
      guest.painted = true;
      guest.capture = event.data.capture === true;
      guest.navigations++;
      this.armReveal(guest);
      if (guest.index === this.previewed && typeof event.data.title === "string") {
        this.deps.onActiveTitle(event.data.title);
      }
      if (guest.index === this.shown) this.captures.schedule(PAINT_MS);
      return;
    }
  }

  /** The guest has spoken: fade its poster once it has been quiet for `REVEAL_QUIET_MS`, or at the latest
   *  `REVEAL_CAP_MS` after its first message. */
  private armReveal(guest: Guest): void {
    if (!guest.poster) return;
    if (guest.revealTimer !== null) clearTimeout(guest.revealTimer);
    guest.revealTimer = setTimeout(() => this.fadePoster(guest), REVEAL_QUIET_MS);
    guest.revealCap ??= setTimeout(() => this.fadePoster(guest), REVEAL_CAP_MS);
  }

  private cancelReveal(guest: Guest): void {
    if (guest.revealTimer !== null) clearTimeout(guest.revealTimer);
    if (guest.revealCap !== null) clearTimeout(guest.revealCap);
    guest.revealTimer = guest.revealCap = null;
  }

  /** Fade `guest`'s poster, then remove it from the DOM — removed, not
   *  merely hidden, so a loaded guest never needs a `pointer-events`/
   *  `visibility` override to keep a long-gone poster out of its own
   *  clicks/scroll. Cleared from `guest.poster` immediately (not after the
   *  timer) so an in-guest link click's OWN `moss-navigation` echo can't
   *  re-enter this method and double-fade/double-remove the same node. */
  private fadePoster(guest: Guest): void {
    const poster = guest.poster;
    if (!poster) return;
    this.cancelReveal(guest);
    guest.poster = null;
    if (this.reducedMotion()) {
      poster.remove();
      return;
    }
    poster.style.opacity = "0";
    guest.posterFading = true;
    setTimeout(() => {
      poster.remove();
      guest.posterFading = false;
      // The page is bare now: this is the first moment it can be captured.
      if (guest.index === this.shown) this.captures.schedule(PAINT_MS);
    }, POSTER_FADE_MS);
  }

  private applySize(): void {
    if (!this.container) return;
    this.placeFrame();
    this.environmentChanged();
  }

  /** Sizes, positions and re-snaps the frame for the device mode: the grid-inset desktop box, or the centred phone. */
  private placeFrame(): void {
    if (!this.container) return;
    const paneW = this.container.clientWidth || 1200;
    const paneH = this.container.clientHeight || 800;
    this.layout = this.mobileMode() ? mobileFrameSize(paneW, paneH) : frameSize(paneW, paneH);
    const frame = this.frameEl();
    if (frame) {
      frame.style.width = `${this.layout.frameWidth}px`;
      frame.style.height = `${this.layout.frameHeight}px`;
      // desktop: back to the stylesheet's grid inset
      frame.style.left = this.layout.frameLeft === undefined ? "" : `${this.layout.frameLeft}px`;
      frame.style.top = this.layout.frameTop === undefined ? "" : `${this.layout.frameTop}px`;
    }
    this.applyDesignViewport();
  }

  /** Lays every guest out at the posters' viewport width and scales it to the frame (style.css
   *  `.moss-starter-guest__iframe`), so a guest re-flows the same at any frame size and its poster, drawn at
   *  the same scale, is a print of it. Set as custom properties on the frame: guests created later inherit them. */
  private applyDesignViewport(): void {
    const frame = this.frameEl();
    if (!frame || !this.layout) return;
    const view = designViewport(frame.clientWidth || this.layout.frameWidth, frame.clientHeight || this.layout.frameHeight, this.mobileMode() ? MOBILE_VIEWPORT.width : undefined);
    frame.style.setProperty("--moss-starter-scale", String(view.scale));
    frame.style.setProperty("--moss-starter-design-w", `${view.width}px`);
    frame.style.setProperty("--moss-starter-design-h", `${view.height}px`);
  }

  private renderFrame(): void {
    if (!this.container) return;
    renderScreen(
      this.container,
      `<div class="moss-starter-frame" role="presentation" aria-label="${escapeHtml(t("starter.frame_aria"))}"></div>`,
    );
    this.lastMobile = this.mobileMode();
    this.placeFrame();
    this.dropGuests();
    this.previousActive = null;
    this.washDriver?.dispose();
    this.printCache = new PrintCache();
    this.captures.dispose();
    this.captures = this.createCaptures();
    this.inPage.reset();
    this.viewEpoch++;
    this.settled = true;
    this.washDriver = this.deps.snapshotRect ? this.createWashDriver() : null;
    this.lastEnvironment = this.environment();
  }

  /** The pre-existing opacity crossfade (`.moss-starter-guest[data-state]`,
   *  style.css). Called with no arguments it reads `this.previewed`/
   *  `this.previousActive`; the wash driver passes its own target and the
   *  guest that was really on screen when its run began — during a run
   *  `previousActive` is only the last hover's intermediate stop, never
   *  something the user saw. */
  private applyCrossfade(target = this.previewed, outgoing = this.previousActive): void {
    for (const other of this.guests.values()) {
      other.wrapper.dataset.state = guestState(other.index, target, outgoing);
    }
    this.viewChanging(this.fadeMs() + PAINT_MS, target);
  }

  /** The composited view starts changing: capture nothing until it settles
   *  on `target` — after `settleMs`, or never from here (`null`: the caller
   *  settles it itself, as the wash does at handoff). */
  private viewChanging(settleMs: number | null, target: number): void {
    this.viewEpoch++;
    this.settled = false;
    if (this.settleTimer !== null) clearTimeout(this.settleTimer);
    this.settleTimer = settleMs === null ? null : setTimeout(() => this.viewSettled(target), settleMs);
  }

  /** The view rests on `target`: its pixels are what a capture takes now. */
  private viewSettled(target: number): void {
    if (this.settleTimer !== null) clearTimeout(this.settleTimer);
    this.settleTimer = null;
    this.shown = target;
    this.settled = true;
    this.captures.schedule(PAINT_MS);
    for (const guest of this.guests.values()) this.syncGuest(guest);
  }

  private fadeMs(): number {
    return cssMs(this.frameEl(), "--moss-starter-fade-in-ms", 400);
  }

  /** Rests the frame on `target` with no fade, for the end of a wash: the
   *  canvas has just shown the destination's print, and the `.moss-starter-
   *  guest[data-state]` transitions (a 400ms fade-in, a held opacity for the
   *  guest leaving) would blank the frame or flash the old guest under it.
   *  Transitions are switched off for the one style flush that applies the
   *  new states. */
  private settleInstantly(target: number): void {
    const wrappers = [...this.guests.values()].map((g) => g.wrapper);
    for (const w of wrappers) w.style.transition = "none";
    this.applyCrossfade(target, null);
    void this.frameEl()?.offsetHeight; // flush with transitions off
    for (const w of wrappers) w.style.removeProperty("transition");
    this.viewSettled(target);
  }

  /** The end of a one-sided wash: the canvas over the frame is clear, and guest `index`'s live page
   *  fades in from the grid over `ms`. Every guest first drops to `idle` at once (transitions off for
   *  that one flush), so the fade starts from nothing and the outgoing page is not underneath; the
   *  fade is the stylesheet's own `active` transition with its length set for this run on the frame
   *  (`removeCanvas` takes it off). Not `applyCrossfade`: that schedules the view to settle, and this
   *  view settles at the run's handoff. */
  private fadeInFromGrid(index: number, ms: number): void {
    const frame = this.frameEl();
    const target = this.guests.get(index);
    if (!frame || !target) return;
    const wrappers = [...this.guests.values()].map((g) => g.wrapper);
    for (const w of wrappers) { w.style.transition = "none"; w.dataset.state = "idle"; }
    void frame.offsetHeight; // flush: every guest is at opacity 0 before the fade starts
    for (const w of wrappers) w.style.removeProperty("transition");
    frame.style.setProperty("--moss-starter-fade-in-ms", `${ms}ms`);
    target.wrapper.dataset.state = "active";
  }

  private reducedMotion(): boolean {
    return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
  }

  /** What a cached print is valid for: the frame's size, the theme and the
   *  device mode. Anything that changes one of them makes every stored print
   *  the wrong pixels, so they simply stop matching. */
  private printKey(): string {
    return `${this.layout?.frameWidth ?? 0}x${this.layout?.frameHeight ?? 0}|${this.darkTheme ? "dark" : "light"}|${this.mobileMode() ? "mobile" : "desktop"}`;
  }

  /** The frame's border box in the frame's own padding-box coordinates, which is where an absolutely
   *  positioned child is placed from: the print is a photograph of this whole box (border included),
   *  so the wash canvas covers the same box and draws the border itself. */
  private borderBox(): Rect {
    const frame = this.frameEl();
    const style = frame ? getComputedStyle(frame) : null;
    return {
      x: -(parseFloat(style?.borderLeftWidth ?? "") || 0),
      y: -(parseFloat(style?.borderTopWidth ?? "") || 0),
      w: this.layout?.frameWidth ?? 0,
      h: this.layout?.frameHeight ?? 0,
    };
  }

  private createWashDriver(): WatercolorDriver {
    return createWatercolorDriver(this.previewed, {
      createCanvas: () => {
        if (!this.frameEl()) return null;
        const canvas = document.createElement("canvas");
        canvas.className = "moss-starter-wash-canvas";
        return canvas;
      },
      mountCanvas: (canvas) => {
        this.viewChanging(null, this.previewed); // the wash covers the frame until `settleTo`
        const frame = this.frameEl();
        // the canvas draws the frame's border with the page, so the CSS one steps aside
        if (frame) frame.dataset.washing = "";
        frame?.appendChild(canvas);
      },
      removeCanvas: (canvas) => {
        canvas.remove();
        const frame = this.frameEl();
        if (frame) {
          delete frame.dataset.washing;
          frame.style.removeProperty("--moss-starter-fade-in-ms"); // a one-sided leg's own fade length
        }
      },
      fadeIn: (index, ms) => this.fadeInFromGrid(index, ms),
      rect: () => this.borderBox(),
      legMs: () => cssMs(this.frameEl(), "--moss-starter-wash-ms", 500),
      reducedMotion: () => this.reducedMotion(),
      printFor: async (index, mayWait) => {
        // Exact prints only: a guest's fresh at-rest capture, its poster while that
        // is the visible layer and was drawn for this theme, a capture taken inside its page, or
        // nothing (the switch then crossfades). A native capture already on its way is worth a short
        // wait, but only one that began after the guest's last change: an older one lands stale anyway.
        const key = this.printKey();
        let have = this.printCache.fresh(index, key) ?? this.posterPrint(index, key);
        if (!have && mayWait) {
          const flying = this.captures.inFlight();
          if (flying?.index === index && flying.token === this.printCache.begin(index)) {
            await this.captures.waitFor(index, CAPTURE_WAIT_MS);
            have = this.printCache.fresh(index, this.printKey());
          }
        }
        if (!have && mayWait) have = await this.inPage.take(index);
        return have;
      },
      recordable: () => [...this.guests.keys()].filter((i) => this.starters[i]?.available),
      washable: (index) => this.starters[index]?.available === true,
      setGuestVisible: (index, visible) => {
        const guest = this.guests.get(index);
        if (guest) guest.wrapper.style.visibility = visible ? "" : "hidden";
      },
      fallbackSwitchTo: (index, outgoing) => this.applyCrossfade(index, outgoing),
      settleTo: (index) => this.settleInstantly(index),
      createSim: (canvas, rect) => createPickerSim(canvas, rect, this.layout?.frameWidth ?? 800, this.layout?.frameHeight ?? 600),
      ground: pickerGround,
    });
  }

  /** A guest's print can be its poster, which is drawn at the live page's own scale (style.css) and so is those
   *  pixels. Two cases. While the poster layer is up it is what the frame shows, whatever the frame's shape
   *  (below a poster shorter than the frame the grid shows through, in the print as on screen). Once the layer
   *  is gone, the live page shows, and the poster is still its print while the guest has neither scrolled nor
   *  navigated away from the page it shows (`moss-navigation` more than once, or a scroll position other than
   *  the top) and reaches the bottom of the frame: that is what lets a neighbour that went live in the
   *  background be washed to on a first visit. Never in mobile mode (the page is 390px wide; no poster shows
   *  it), in a theme the poster was not drawn for, or before it has loaded. */
  private posterPrint(index: number, key: string): HTMLCanvasElement | null {
    const guest = this.guests.get(index);
    const row = this.starters[index];
    const img = guest?.posterImg;
    const frame = this.frameEl();
    if (!guest || !row?.available || !img || !frame || !this.layout) return null;
    if (guest.navigations > 1 || guest.scrollTop !== 0 || this.mobileMode()) return null;
    if (posterForTheme(row, this.darkTheme) === null || !img.complete || img.naturalWidth === 0) return null;
    const layerUp = guest.poster !== null && !guest.posterFading;
    const innerW = frame.clientWidth || this.layout.frameWidth;
    const innerH = frame.clientHeight || this.layout.frameHeight;
    if (!layerUp && !posterCovers(innerW, innerH, img.naturalWidth, img.naturalHeight)) return null;
    return this.printCache.set(index, key, this.layout.frameWidth, this.layout.frameHeight, img, img.naturalWidth, img.naturalHeight, this.printCache.begin(index));
  }

  private mobileMode(): boolean {
    return this.container?.closest(".moss-preview-container")?.classList.contains("mobile-mode") ?? false;
  }

  private createCaptures(): CaptureScheduler {
    return createCaptureScheduler({
      target: () => {
        const guest = this.guests.get(this.shown);
        // A print is only worth taking where a leg can run: no driver (no native
        // snapshot) or one that found no WebGL2 means every switch crossfades.
        // The same in the phone: its poster element is a plain surface that fades
        // like a desktop poster once the page is quiet, and the frame is then a
        // photographable page (the print is keyed by size, theme and device mode).
        const capturable = this.washDriver?.available() && this.settled && guest?.painted && !guest.poster && !guest.posterFading && this.layout;
        return capturable ? this.shown : null;
      },
      capture: (index) => this.captureGuest(index),
      token: (index) => this.printCache.begin(index),
    });
  }

  /** The native snapshot of the frame's region, decoded; null when unavailable. */
  private async snapshotFrame(): Promise<ImageBitmap | null> {
    const frame = this.frameEl();
    const snapshotRect = this.deps.snapshotRect;
    if (!frame || !snapshotRect) return null;
    const box = frame.getBoundingClientRect();
    try {
      return await decodeSnapshot(await snapshotRect({ x: box.x, y: box.y, w: box.width, h: box.height }));
    } catch {
      return null; // the native call failed: no print, so no wash
    }
  }

  /** Photographs the composited frame — which at rest IS guest `index` — and
   *  stores it as that guest's print. Dropped if the view changed meanwhile
   *  (a transition got photographed) or the print key moved on; stored but
   *  stale if the guest itself changed meanwhile (the print cache's token). */
  private async captureGuest(index: number): Promise<void> {
    const layout = this.layout;
    if (!this.frameEl() || !layout) return;
    const epoch = this.viewEpoch;
    const key = this.printKey();
    const token = this.printCache.begin(index);
    const bitmap = await this.snapshotFrame();
    if (!bitmap) { void debug(`starter capture of guest ${index} failed`); return; }
    if (epoch !== this.viewEpoch || key !== this.printKey() || !this.frameEl()) {
      bitmap.close();
      return;
    }
    this.printCache.set(index, key, layout.frameWidth, layout.frameHeight, bitmap, bitmap.width, bitmap.height, token);
    bitmap.close();
    this.washDriver?.printsChanged();
  }
}
