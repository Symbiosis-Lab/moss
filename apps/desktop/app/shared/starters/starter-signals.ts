/**
 * The three signals the starter picker (editor webview) sends the preview
 * frame (main webview). Tauri webviews are isolated, so these cross as events;
 * this module is the one definition of their names and payloads, in `shared/`
 * because the editor and the shell are separate bundles that may share only
 * `shared/` and `platform/`. Both ends index their emit/listen by
 * `keyof StarterSignals`, so a rename or a payload change fails to compile
 * instead of silently dropping the event.
 */

export interface StarterSignals {
  /** Which starter's guest iframe is the visible one. */
  "starter-switch-to": { index: number };
  /** The picker closed. */
  "starter-preview-cleared": undefined;
}
