/**
 * The platform seam for the current webview's OS drag-drop event.
 *
 * `getCurrentWebview().onDragDropEvent` is how the editor observes native
 * Finder→moss file drops. It is the ONE `@tauri-apps/api/webview` call on the
 * editor's boot path (`editor-main.ts` `init()`), so it must flow through a seam
 * or the editor cannot boot outside the desktop shell.
 *
 *   - **In the Tauri desktop shell:** a passthrough to
 *     `getCurrentWebview().onDragDropEvent`. Zero behaviour change.
 *   - **In a plain browser (no Tauri):** there is no Tauri webview and no
 *     OS-level drag session to observe, so this is a no-op returning an
 *     immediately-resolved unlisten (mirrors `platform/listen.ts`). The editor
 *     boots either way; OS drag-in is simply unavailable outside the shell
 *     (HTML5 drag-and-drop is a separate, in-DOM path).
 */

import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { DragDropEvent } from "@tauri-apps/api/webview";
import type { EventCallback, UnlistenFn } from "@tauri-apps/api/event";

import { inTauri } from "./in-tauri";

const NOOP_UNLISTEN: UnlistenFn = () => {};

/**
 * Register a handler for native OS drag-drop events over the current webview.
 * In a browser this is a no-op (there is no native drag session), returning a
 * resolved unlisten so callers can push it onto their teardown list unchanged.
 */
export function onWebviewDragDrop(
  handler: EventCallback<DragDropEvent>,
): Promise<UnlistenFn> {
  if (inTauri()) return getCurrentWebview().onDragDropEvent(handler);
  console.debug(
    "[platform/webview] onDragDropEvent: no native drag session in a browser (OS drag-in is shell-only)",
  );
  return Promise.resolve(NOOP_UNLISTEN);
}
