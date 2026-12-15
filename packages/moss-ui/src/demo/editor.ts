/** The docs demo's entry: fills the host record, starts the editor, and tells the framing page when it is ready. */
import { bus } from './host';
import '../ui/editor/editor.css';
import '../ui/editor/editor-main';
import { EditorView } from '@codemirror/view';

// Opening another page or leaving Versions mounts a new view, so it is looked up each time.
function liveView(): EditorView {
  const el = document.querySelector<HTMLElement>('.cm-editor');
  const view = el && EditorView.findFromDOM(el);
  if (!view) throw new Error('demo: no editor is mounted');
  return view;
}

// The page the editor last loaded, as the editor itself says it: scripts/check-docs-demo.mjs holds the
// window's preview to it.
let openPath = '';
bus.on<{ path: string }>('editor:file-ready', ({ path }) => { openPath = path; });

function ready(): void {
  // What scripts/check-docs-demo.mjs reads the page's text and path from.
  (window as unknown as { __editor: unknown }).__editor = {
    get text() { return liveView().state.doc.toString(); },
    get path() { return openPath; },
  };
  document.documentElement.dataset.ready = '1';
}

const mounted = new MutationObserver(() => {
  if (!document.querySelector('.cm-editor')) return;
  mounted.disconnect();
  ready();
});
mounted.observe(document.body, { childList: true, subtree: true });
