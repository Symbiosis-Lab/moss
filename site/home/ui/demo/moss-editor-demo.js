// `<moss-editor-demo>`: the "editor" surface (site/home/ui/demo/surfaces/editor.js) built on
// DemoFrameElement. This is the whole element — everything else lives in the base
// (site/home/ui/demo/demo-frame.js) or the adapter (surfaces/editor.js); adding a second surface later
// (a `<moss-preview-demo>`, say) means a new surfaces/*.js and a file this size, not a change here.
import { DemoFrameElement } from './demo-frame.js?v=steps5';
import * as editorSurface from './surfaces/editor.js';

class MossEditorDemo extends DemoFrameElement {
  get surface() {
    return editorSurface;
  }
}

customElements.define('moss-editor-demo', MossEditorDemo);
