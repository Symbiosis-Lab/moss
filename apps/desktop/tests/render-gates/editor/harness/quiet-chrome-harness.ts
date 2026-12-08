// Harness for the quiet-chrome render gate. Mounts the real `.moss-editor`
// shell shape with a real
// EditorView carrying the shipped insertBarExtension and the new
// quietChromeExtension, so the gate exercises actual opacity/transition
// cascade rather than a hand-built picture.

import { EditorView, keymap } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { markdown } from '@codemirror/lang-markdown';
import { minimalSetup } from 'codemirror';
import { insertBarExtension } from "@symbiosis-lab/moss-ui/ui/editor/cm-insert-bar";
import { quietChromeExtension } from "@symbiosis-lab/moss-ui/ui/editor/editor-quiet-chrome";
import { initTooltips } from '@symbiosis-lab/moss-ui/ui/components/tooltip';

function build(): void {
  document.body.innerHTML = `
    <div class="moss-editor" id="moss-editor-root">
      <div class="nav-surface" id="nav-surface">
        <div class="nav-grid" id="nav-grid">
          <div class="nav-bc-strip" id="nav-bc-strip"><span class="seg bc">home</span></div>
          <div class="nav-body" id="nav-body">
            <div class="seg" data-path="/a.md">a.md</div>
            <div class="seg" data-path="/b.md">b.md</div>
          </div>
        </div>
      </div>
      <div class="moss-editor-cm" id="moss-editor-cm"></div>
    </div>
  `;
}

build();
const view = new EditorView({
  state: EditorState.create({
    doc: '',
    extensions: [
      minimalSetup,
      keymap.of([]),
      markdown(),
      insertBarExtension({}),
      quietChromeExtension(),
    ],
  }),
  parent: document.getElementById('moss-editor-cm')!,
});
initTooltips();
view.focus();

declare global {
  interface Window { __quietChrome: { view: EditorView } }
}
window.__quietChrome = { view };
