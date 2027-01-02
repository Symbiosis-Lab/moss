import { ViewPlugin, type EditorView } from '@codemirror/view';

/**
 * On macOS the Edit menu sends the system's Select All, Copy and Cut to the web
 * view, past a list's keydown, where they would act on the page behind its rows.
 */

const TEXT_ENTRY = 'input, textarea, [contenteditable="true"]';

/**
 * Anything the user types into. An open inline rename box lives INSIDE its row,
 * so without this boundary a click in it resolves to the row underneath and acts
 * on the file being renamed, and Select All in it would select rows.
 */
export function isTextEntry(target: EventTarget | null): boolean {
  return (target as Element | null)?.closest(TEXT_ENTRY) != null;
}

/** The focus is in the list and not in a text field in it: edit commands are the list's. */
export function ownsEditCommands(list: HTMLElement | null): boolean {
  const focused = document.activeElement;
  return focused !== null && list?.contains(focused) === true && !isTextEntry(focused);
}

/**
 * With the selection dropped, WebKit's Cut leaves the clipboard as it was but its
 * Copy empties it, so Copy is cancelled instead. A bare caret stays: Cut takes
 * nothing there. Capture and stop: CodeMirror copies, and cuts, from its own
 * remembered selection.
 */
function refuse(e: Event): void {
  const selection = window.getSelection();
  if (e.type === 'copy') e.preventDefault();
  else if (selection?.isCollapsed === false) selection.removeAllRanges();
  e.stopPropagation();
}

export function guardNativeEditCommands(list: HTMLElement, signal: AbortSignal): void {
  // On the document: WebKit aims these at the text selection, not the focused row.
  document.addEventListener('selectstart', e => { if (ownsEditCommands(list)) e.preventDefault(); }, { signal });
  const dropText = (e: Event) => {
    if (ownsEditCommands(list)) refuse(e);
  };
  document.addEventListener('copy', dropText, { signal, capture: true });
  document.addEventListener('cut', dropText, { signal, capture: true });
}

/**
 * The page's text answers Copy and Cut only while something is selected:
 * CodeMirror takes the whole line when nothing is. Cut also needs the focus,
 * since CodeMirror would take the selection it remembers. Copy does not:
 * cancelled with the focus nowhere, it empties the clipboard on macOS.
 */
export const editCommandsNeedASelection = ViewPlugin.define((view: EditorView) => {
  const decline = (e: Event) => {
    // A field inside or beside the text answers for itself.
    if ((e.target as Element | null)?.closest?.(TEXT_ENTRY) !== view.contentDOM) return;
    const answers = e.type === 'copy' || view.root.activeElement === view.contentDOM;
    if (answers && view.state.selection.ranges.some(range => !range.empty)) return;
    refuse(e);
  };
  view.dom.addEventListener('copy', decline, { capture: true });
  view.dom.addEventListener('cut', decline, { capture: true });
  return { destroy() {
    view.dom.removeEventListener('copy', decline, { capture: true });
    view.dom.removeEventListener('cut', decline, { capture: true });
  } };
});
