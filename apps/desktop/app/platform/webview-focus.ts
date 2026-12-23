/**
 * Platform seam for webview keyboard focus.
 *
 * Second tenant of `app/platform/` — the seam the depcruise rule
 * `interim-bindings-tauri-importers` reserves for new Tauri-touching code.
 * One call, no logic (see launcher-window.ts).
 */

import { getCurrentWebview } from "@tauri-apps/api/webview";

/**
 * Ask for the keyboard on behalf of the webview that calls this.
 *
 * moss's windows hold more than one webview — the action panel is a CHILD
 * webview of the shell's window (../../crates/moss-desktop/src/editor/panel.rs) — and the
 * native first responder is per-webview. So a surface that opens in the shell
 * in response to a key pressed in the editor (⌘, relays across the boundary)
 * paints where the user asked, but Escape and Tab keep going to the editor.
 * This is the receiving side saying "the keyboard is mine now".
 *
 * Fire-and-forget: focus is an improvement on the gesture, never a
 * precondition for it. Outside a Tauri runtime the call throws synchronously
 * (there are no internals to read) and a platform may refuse it; both leave
 * behaviour exactly as it was.
 */
export function focusThisWebview(): void {
  try {
    void getCurrentWebview().setFocus().catch((e: unknown) => {
      console.warn("[platform] setFocus refused", e);
    });
  } catch {
    /* no Tauri runtime (tests, plain browser) */
  }
}
