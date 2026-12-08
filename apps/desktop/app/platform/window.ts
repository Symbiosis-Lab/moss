/**
 * The current window, as the host's `window` member (`desktop-host.ts`, filled
 * only in the Tauri runtime). The caption buttons moss draws where it owns the
 * whole Windows caption call these.
 */
import { getCurrentWindow } from "@tauri-apps/api/window";

export function isFullscreen(): Promise<boolean> {
  return getCurrentWindow().isFullscreen();
}

export function isMaximized(): Promise<boolean> {
  return getCurrentWindow().isMaximized();
}

export function minimize(): void {
  void getCurrentWindow().minimize();
}

export function toggleMaximize(): void {
  void getCurrentWindow().toggleMaximize();
}

/**
 * For the main shell this is the same `CloseRequested` that
 * `system/window_controller.rs` intercepts for the tray-only-after-close
 * teardown: only who asked changes.
 */
export function close(): void {
  void getCurrentWindow().close();
}
