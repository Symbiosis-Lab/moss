// `<moss-window-demo>`: the whole moss window, live — one frame holding the app's own title bar
// and divider (app-window.html), the editor left of the divider (where scenes play) and the page
// preview right of it, which moss's engine renders from the editor's folder after every command
// the editor sends, so the reader's own edits show too.
//
// Until the window is near the screen, or until Play under reduced motion or Save-Data, the
// page's still of the window (the `<img>` it is made around) stands in and nothing loads.
// Once half of it is on screen it plays its scene once; Play on the marker plays it again.
import { DemoFrameElement } from './demo-frame.js';
import { createDriver } from './driver.js';
import * as windowSurface from './surfaces/window.js';
import { string } from './strings.js';

const { preview } = windowSurface;
const RENDER_DELAY_MS = 120;

class MossWindowDemo extends DemoFrameElement {
  get surface() {
    return windowSurface;
  }

  connectedCallback() {
    this.still = this.querySelector('img');
    this.holdLoad = matchMedia('(prefers-reduced-motion: reduce)').matches || navigator.connection?.saveData === true;
    super.connectedCallback();
    this.setAttribute('role', 'group');
    this.setAttribute('aria-label', string(this.locale, 'window'));
    this.shellFrame = this.frame;
    // The still only stands in for the window: it is not a picture that opens in the viewer.
    this.classList.add('no-viewer');
    if (this.still) {
      this.still.classList.add('moss-demo__still');
      for (const name of ['role', 'aria-haspopup', 'tabindex', 'data-viewer']) this.still.removeAttribute(name);
      this.prepend(this.still);
    }
    if (!this.holdLoad) this.watchForView();
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.viewObserver?.disconnect();
    clearTimeout(this.renderTimer);
  }

  /** The connect-time load waits for the window to come near the screen, or for Play. */
  loadFrame(signal) {
    if (!this.load && this.holdLoad) return new Promise(() => {});
    if (!this.load && !this.near) return new Promise((resolve) => { this.whenNear = () => resolve(this.loadFrame(signal)); });
    return this.loadShell().then(() => Promise.all([super.loadFrame(signal), this.loadPreview()])).then(() => {
      if (signal.aborted) return;
      this.dataset.live = '';
      this.render();
    });
  }

  /** The window itself, once: a replay reloads only the editor inside it. Its editor frame becomes
   * the frame scenes play in. */
  loadShell() {
    this.shellReady ??= new Promise((resolve) => {
      this.shellFrame.addEventListener('load', resolve, { once: true });
      this.shellFrame.src = new URL(`../app-window.html?lang=${encodeURIComponent(this.locale)}`, import.meta.url).href;
    }).then(() => {
      const doc = this.shellFrame.contentDocument;
      const { editorFrame, previewFrame } = doc.defaultView.__docsWindow;
      editorFrame.title = string(this.locale, 'frame');
      previewFrame.title = string(this.locale, 'previewFrame');
      this.frame = editorFrame;
      this.previewFrame = previewFrame;
      this.driver = createDriver({ frame: this.frame, frameWrap: this.frameWrap, pointerEl: this.pointerEl, findTarget: this.surface.findTarget });
      // Dragging the divider or pressing the title bar is the reader taking over too.
      doc.addEventListener('pointerdown', this.onEditorInteract, { capture: true });
      this.syncShellTheme();
    });
    return this.shellReady;
  }

  syncShellTheme() {
    const root = this.shellFrame.contentDocument?.documentElement;
    if (!root) return;
    const theme = document.documentElement.dataset.theme || 'light';
    root.dataset.theme = theme;
    root.dataset.chromeTheme = theme;
  }

  loadPreview() {
    this.previewReady ??= new Promise((resolve, reject) => {
      this.previewFrame.addEventListener('load', () => {
        preview.waitForReady(this.previewFrame.contentDocument).then(resolve, reject);
      }, { once: true });
      this.previewFrame.src = preview.frameUrl(this.locale);
    }).then(() => {
      const win = this.previewFrame.contentWindow;
      win.addEventListener('moss-preview-input', () => this.stopForReader());
      win.addEventListener('moss-preview-shown', (event) => {
        const url = this.shellFrame.contentDocument?.getElementById('moss-url-text');
        if (url) url.textContent = event.detail;
      });
      win.document.addEventListener('pointerdown', this.onEditorInteract, { capture: true });
      win.document.addEventListener('keydown', this.onEditorInteract, { capture: true });
      preview.setTheme(win.document, document.documentElement.dataset.theme || 'light');
    });
    this.previewReady.catch(() => { this.previewReady = null; });
    return this.previewReady;
  }

  watchForView() {
    this.viewObserver = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting && !this.near) {
          this.near = true;
          this.whenNear?.();
        }
        // Plays once, the first time half of it is on screen.
        if (entry.intersectionRatio >= 0.5 && !this.load && this.scene) {
          this.viewObserver.disconnect();
          document.dispatchEvent(new CustomEvent('moss-demo-play', { detail: { name: this.scene } }));
        }
      }
    }, { rootMargin: '50% 0px', threshold: [0, 0.5] });
    this.viewObserver.observe(this);
  }

  get scene() {
    return this.getAttribute('scene');
  }

  bindReaderInteraction() {
    super.bindReaderInteraction();
    this.frame.contentWindow.addEventListener('moss-demo-change', this.scheduleRender, { signal: this.frameListenerController.signal });
  }

  scheduleRender = () => {
    clearTimeout(this.renderTimer);
    this.renderTimer = setTimeout(() => this.render(), RENDER_DELAY_MS);
  };

  render() {
    const editorDoc = this.frame.contentDocument;
    const previewDoc = this.previewFrame.contentDocument;
    if (!editorDoc?.defaultView?.__mossDemoFolder || previewDoc?.documentElement.dataset.ready !== '1') return;
    preview.show(previewDoc, { ...windowSurface.folderOf(editorDoc), toEnd: this.followScene });
  }

  // The preview shows the end of the page, where a scene writes, until the reader takes over.
  runPlayback(signal, name) {
    this.followScene = true;
    return super.runPlayback(signal, name);
  }

  stopForReader() {
    this.followScene = false;
    super.stopForReader();
  }

  syncTheme() {
    super.syncTheme();
    this.syncShellTheme();
    const doc = this.previewFrame?.contentDocument;
    if (doc?.documentElement?.dataset.ready === '1') preview.setTheme(doc, document.documentElement.dataset.theme || 'light');
  }
}

customElements.define('moss-window-demo', MossWindowDemo);
