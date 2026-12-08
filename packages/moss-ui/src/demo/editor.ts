/** The docs demo's entry: fills the host record, starts the editor, and tells the framing page when it is ready. */
import './host';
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

function ready(): void {
  // What scripts/check-docs-demo.mjs reads the page's text from.
  (window as unknown as { __editor: unknown }).__editor = { get text() { return liveView().state.doc.toString(); } };
  document.documentElement.dataset.ready = '1';
}

const mounted = new MutationObserver(() => {
  if (!document.querySelector('.cm-editor')) return;
  mounted.disconnect();
  ready();
});
mounted.observe(document.body, { childList: true, subtree: true });
