import { selectAll } from '@codemirror/commands';
import type { EditorView } from '@codemirror/view';

/**
 * Edit ▸ Select All / ⌘A on a long page.
 *
 * The system's select-all makes WebKit select the DOM the editor has drawn, the
 * lines near the screen, and CodeMirror turns that into a selection of just those
 * lines. The desktop sends that native action first, so every other surface
 * keeps it, and then a signal: when the body has the focus the editor answers by
 * selecting the whole document. False, doing nothing, when it does not.
 */
export function selectWholePage(view: EditorView | undefined): boolean {
  if (!view?.hasFocus) return false;
  selectAll(view);
  return true;
}
