/** The docs demo's entry: fills the host record, starts the editor, and tells the framing page when it is ready. */
import { openPath } from './host';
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
  // What scripts/check-docs-demo.mjs reads the page's text and path from.
  (window as unknown as { __editor: unknown }).__editor = {
    // The end of the document can be well past the last line CodeMirror has drawn.
    revealEnd() {
      const view = liveView();
      const end = view.state.doc.length;
      view.dispatch({ selection: { anchor: end }, effects: EditorView.scrollIntoView(end, { y: 'center' }) });
    },
    get endRect() {
      const view = liveView();
      return view.coordsAtPos(view.state.doc.length);
    },
    append(text: string) {
      const view = liveView();
      const from = view.state.doc.length;
      view.dispatch({
        changes: { from, insert: text },
        selection: { anchor: from + text.length },
        userEvent: 'input.type',
        scrollIntoView: true,
      });
    },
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
