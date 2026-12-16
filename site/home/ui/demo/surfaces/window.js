// The "window" surface: the whole moss window, the editor (surfaces/editor.js) with the page
// preview (surfaces/preview.js) beside it. Scenes play on the editor; the preview follows what
// the editor's folder holds after every command it sends.
import * as editor from './editor.js';
import * as preview from './preview.js';

export const { findTarget, setTheme, frameUrl, waitForReady } = editor;
export { preview };
export const TARGET_NAMES = new Set([...editor.TARGET_NAMES, 'preview.home']);

/** The folder's texts and the page the editor has open, from the editor's document. */
export function folderOf(editorDoc) {
  const win = editorDoc.defaultView;
  const { root, rootName, texts } = win.__mossDemoFolder;
  const source = new URLSearchParams(win.location.search).get('source') ?? '';
  return { root, rootName, texts: texts(), path: source.startsWith(`${root}/`) ? source.slice(root.length + 1) : source };
}
