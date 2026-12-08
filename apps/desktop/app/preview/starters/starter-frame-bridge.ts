/**
 * Wires the starter frame into the main webview. One call from `app.ts` —
 * `wireStarterFrameBridge(previewManager, commands.starterList, backend, snapshotRect)`
 * — owns every cross-webview listener the picker needs, so `app.ts` itself
 * carries none of this module's size. It must run right after
 * `previewManager.initialize()`, in `initializePreviewSystem`: the settings
 * modal's initialiser runs earlier in the boot sequence, while the
 * `previewManager` it would pass in is still null, and wiring there skipped
 * the bridge on every launch — no unit test sees that, only the real app.
 *
 * Takes `fetchStarters` and a narrow `PreviewHost` interface as parameters
 * rather than importing `bindings.ts` / `PreviewManager` itself: the
 * `interim-bindings-tauri-importers` depcruise rule restricts `bindings.ts`
 * imports to already-baselined call sites (`app.ts` is one), so new code
 * reaches Tauri commands through an injected function. Depending on
 * `PreviewHost` instead of the concrete class also avoids a cycle:
 * `PreviewManager` imports `UIUtils` from `app.ts`.
 *
 * The picker (editor/action-panel webview) and the frame (this, main
 * webview) are different Tauri webviews, so the editor relays two signals
 * with the frontend's `emitTo("main", …)` (see `starter-picker-controller.ts`):
 * `starter-switch-to` (switch which starter's guest is active, lazily showing
 * the frame on the first one) and
 * `starter-preview-cleared` (leaving the picker entirely).
 *
 * What each starter is doing does not travel that way: Rust broadcasts every
 * change as `MossEvent::StarterState` to both webviews, and this one mirrors
 * the rows in its own `StarterStore`. A guest shows its poster until its row is
 * `ready`, then the frame itself asks `starter_preview` for the URL.
 *
 * The frame has NO gesture of its own: it is a preview only, and the editor
 * panel's card list is the only controller for everything.
 *
 * Pill wiring (title + back/forward) deliberately does NOT repoint
 * `NavigationManager` at the active guest: its `iframe` field is private, set
 * once in its constructor, and threaded through swipe gestures, zoom,
 * mobile-mode push, theme push and the ambient band, which would all need
 * re-auditing for "what if this points at a guest for a while, then back".
 * Instead the title comes straight from the active guest's own
 * `moss-navigation` message (`StarterFrame`'s `onActiveTitle` callback), and
 * back/forward is a capture-phase click intercept on the two existing nav
 * buttons that calls the active guest's own `IframeRPC`. Both buttons are
 * forced enabled while the picker is up, since `NavigationManager` only ever
 * disables them from the shared iframe's own history, which the picker never
 * touches.
 */

import { listen } from "../../platform/listen";
import { connectStarterStore, createStarterStore, type StarterStateSource } from "../../shared/starters/starter-store";
import type { StarterSignals } from "../../shared/starters/starter-signals";
import type { StarterRow } from "../../shared/starters/starter-row";
import { StarterFrame } from "./starter-frame";
import type { Rect } from "./watercolor/driver";
import type { ScreenHold } from "@symbiosis-lab/moss-ui/ui/preview/screen/screen-hold";

/** The one slice of `PreviewManager` this module touches. */
export interface PreviewHost {
  readonly screenHold: ScreenHold;
}

/** The publish, control-panel, syndication and settings chrome make no more
 *  sense over the picker than over the home gate (`style.css`'s
 *  `:is(.home-gate-active, .starter-picker-active)` rule), and its mobile-mode
 *  rules key off the same class. */
const BODY_CLASS = "starter-picker-active";

function holdScreen(previewManager: PreviewHost, on: boolean): void {
  previewManager.screenHold.active = on;
  document.body.classList.toggle(BODY_CLASS, on);
}

const BACK_BUTTON_ID = "btn-nav-back";
const FORWARD_BUTTON_ID = "btn-nav-forward";
const URL_TEXT_ID = "moss-url-text";

function onStarterSignal<K extends keyof StarterSignals>(
  name: K,
  handler: (payload: StarterSignals[K]) => void,
): void {
  void listen<StarterSignals[K]>(name, (event) => handler(event.payload));
}

/** The backend this webview's frame needs, injected like `fetchStarters` (see the module doc). */
export interface StarterFrameBackend extends StarterStateSource {
  /** `starter_preview`, as a URL or null. */
  previewUrl(id: string): Promise<string | null>;
  /** `starter_preview_failed`. */
  previewFailed(id: string): void;
}

export function wireStarterFrameBridge(
  previewManager: PreviewHost,
  fetchStarters: () => Promise<StarterRow[]>,
  backend: StarterFrameBackend,
  snapshotRect?: (rect: Rect) => Promise<ArrayBuffer>,
): void {
  const store = createStarterStore();
  void connectStarterStore(store, backend);
  const frame = new StarterFrame({
    store,
    previewUrl: backend.previewUrl,
    previewFailed: backend.previewFailed,
    raise: () => {
      const { container, slot } = previewManager.screenHold.overlay();
      return container ? slot.raise(container) : null;
    },
    clear: () => {
      const { container, slot } = previewManager.screenHold.overlay();
      slot.clear(container);
    },
    onActiveTitle: (title) => {
      const urlText = document.getElementById(URL_TEXT_ID);
      if (urlText) {
        urlText.textContent = title;
        urlText.dataset.mode = "title";
      }
    },
    snapshotRect,
  });

  const isDark = () => document.documentElement.getAttribute("data-theme") === "dark";
  frame.setTheme(isDark());
  new MutationObserver(() => frame.setTheme(isDark())).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme"],
  });

  // Back/forward: intercept before NavigationManager's own listener (wired
  // once to the shared iframe at its construction — see this file's doc)
  // and redirect to the active guest's own history instead. Capture phase +
  // stopImmediatePropagation so NavigationManager's bubble-phase handler
  // never also fires for the same click. Force-enabled while the picker is
  // up: NavigationManager disables these based on the SHARED iframe's own
  // history, which the picker never touches, so a folder with no history of
  // its own would otherwise leave them permanently unclickable here.
  const interceptNav = (id: string, run: () => void) => {
    const button = document.getElementById(id) as HTMLButtonElement | null;
    button?.addEventListener(
      "click",
      (event) => {
        if (!previewManager.screenHold.active) return;
        event.stopImmediatePropagation();
        event.preventDefault();
        run();
      },
      { capture: true },
    );
  };
  interceptNav(BACK_BUTTON_ID, () => void frame.activeRpc()?.historyBack());
  interceptNav(FORWARD_BUTTON_ID, () => void frame.activeRpc()?.historyForward());

  // Cached from the first `starter_list()` fetch this session; re-fetched
  // only if the picker is re-entered after a full exit (cleared below).
  let cachedStarters: StarterRow[] | null = null;

  onStarterSignal("starter-switch-to", ({ index }) => {
    void (async () => {
      if (!frame.isShowing()) {
        holdScreen(previewManager, true);
        for (const id of [BACK_BUTTON_ID, FORWARD_BUTTON_ID]) {
          (document.getElementById(id) as HTMLButtonElement | null)?.removeAttribute("disabled");
        }
        cachedStarters = await fetchStarters();
        frame.show(cachedStarters, index);
      } else {
        frame.switchTo(index);
      }
    })();
  });

  onStarterSignal("starter-preview-cleared", () => {
    frame.hide();
    cachedStarters = null;
    holdScreen(previewManager, false);
  });
}
