/**
 * Platform seam for the native action panel: its page identity, its reload
 * button, and the pointer input it forwards to the shell's divider.
 *
 * Kept apart from `webview.ts`, which the launcher and the landing harvest
 * both bundle and must stay the drag-drop seam alone.
 */

import { commands, events, type DividerPointer, type PanelChrome } from "../bindings";
import { invoke } from "./invoke";

export type { PanelChrome } from "../bindings";

export const readPanelChrome = () => invoke<PanelChrome>("browser_panel_chrome");
export const reloadPanel = () => invoke<void>("browser_chrome_action", { action: "reload" });

/** Panel input has one consumer: the shell's divider controller. */
export const onDividerPointer = (handler: (input: DividerPointer) => void) =>
  events.dividerPointer.listen(({ payload }) => handler(payload));

export function savedSplit(): number {
  return parseFloat(localStorage.getItem('moss-divider-position') ?? '500');
}

/** Cover the preview with the panel's page, or bring the split back. The
 *  layout follows from PreviewTiling. */
export function setPageFullWidth(full: boolean): void {
  void commands.setPanelFullWidth(full, full ? null : savedSplit()).then((r) => {
    if (r.status === 'error') console.error('Failed to set the page full width:', r.error);
  });
}
