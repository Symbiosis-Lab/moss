// `<moss-settings-demo>`: the "settings" surface (surfaces/settings.js) built on DemoFrameElement.
// Behind the Settings modal the window's preview pane shows the sample site's home page, rendered
// by the same engine as the window demo's preview (surfaces/preview.js).
import { DemoFrameElement } from './demo-frame.js';
import * as settingsSurface from './surfaces/settings.js';
import * as preview from './surfaces/preview.js';
import { string } from './strings.js';

class MossSettingsDemo extends DemoFrameElement {
  get surface() {
    return settingsSurface;
  }

  async loadFrame(signal) {
    await super.loadFrame(signal);
    if (signal.aborted) return;
    const { previewFrame, folder } = this.frame.contentWindow.__docsWindow;
    this.previewFrame = previewFrame;
    previewFrame.title = string(this.locale, 'previewFrame');
    await new Promise((resolve, reject) => {
      previewFrame.addEventListener('load', () => preview.waitForReady(previewFrame.contentDocument).then(resolve, reject), { once: true });
      previewFrame.src = preview.frameUrl(this.locale);
    });
    if (signal.aborted) return;
    const win = previewFrame.contentWindow;
    win.addEventListener('moss-preview-input', () => this.stopForReader());
    win.document.addEventListener('pointerdown', this.onEditorInteract, { capture: true });
    win.document.addEventListener('keydown', this.onEditorInteract, { capture: true });
    preview.show(win.document, folder);
    this.syncTheme();
  }

  syncTheme() {
    super.syncTheme();
    const doc = this.previewFrame?.contentDocument;
    if (doc?.documentElement?.dataset.ready === '1') preview.setTheme(doc, document.documentElement.dataset.theme || 'light');
  }
}

customElements.define('moss-settings-demo', MossSettingsDemo);
