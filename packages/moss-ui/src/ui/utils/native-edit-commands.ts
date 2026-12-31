/**
 * On macOS the Edit menu sends the system's Select All, Copy and Cut to the web
 * view, past a list's keydown, where they would act on the page behind its rows.
 */

/**
 * Anything the user types into. An open inline rename box lives INSIDE its row,
 * so without this boundary a click in it resolves to the row underneath and acts
 * on the file being renamed, and Select All in it would select rows.
 */
export function isTextEntry(target: EventTarget | null): boolean {
  return (target as Element | null)?.closest('input, textarea, [contenteditable="true"]') != null;
}

/** The focus is in the list and not in a text field in it: edit commands are the list's. */
export function ownsEditCommands(list: HTMLElement | null): boolean {
  const focused = document.activeElement;
  return focused !== null && list?.contains(focused) === true && !isTextEntry(focused);
}

export function guardNativeEditCommands(list: HTMLElement, signal: AbortSignal): void {
  // On the document: WebKit aims these at the text selection, not the focused row.
  document.addEventListener('selectstart', e => { if (ownsEditCommands(list)) e.preventDefault(); }, { signal });
  // With the selection dropped, WebKit's Cut leaves the clipboard as it was but its Copy
  // empties it, so Copy is cancelled instead.
  // Capture and stop: CodeMirror copies, and cuts, from its own remembered selection.
  const dropText = (e: Event) => {
    if (!ownsEditCommands(list)) return;
    if (e.type === 'copy') e.preventDefault();
    else window.getSelection()?.removeAllRanges();
    e.stopPropagation();
  };
  document.addEventListener('copy', dropText, { signal, capture: true });
  document.addEventListener('cut', dropText, { signal, capture: true });
}
