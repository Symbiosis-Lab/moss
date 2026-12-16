import { createDriver } from './driver.js';
import { play } from './player.js';
import { findTarget } from './surfaces/editor.js';

const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

// The article owns the choreography. The embedded window only opens files, edits and builds.
export async function runScene(shell, pointerEl, scene, locale, signal, stop) {
  const win = shell.contentWindow;
  async function until(label, read) {
    const start = performance.now();
    for (;;) {
      signal.throwIfAborted();
      if (win.__playground?.error) throw new Error(win.__playground.error);
      const value = read();
      if (value) return value;
      if (performance.now() - start > 60000) throw new Error(label);
      await delay(40);
    }
  }
  function watch(target) {
    for (const type of ['pointerdown', 'keydown', 'wheel']) {
      target.addEventListener(type, event => { if (event.isTrusted) stop(); }, { capture: true, passive: true, signal });
    }
  }
  const { editorFrame: frame, previewFrame: preview } = await until('window', () => win.__docsWindow);
  watch(win);
  for (const pane of [frame, preview]) {
    watch(pane.contentWindow);
    pane.addEventListener('load', () => watch(pane.contentWindow), { signal });
  }
  const api = await until('editor', () => frame.contentWindow.__editor?.path && frame.contentWindow.__editor);
  const built = () => !win.__playground.building && win.__playground.builds.at(-1)?.pages;
  await until('preview', built);
  // A virtualized editor can redraw lines between scrolling and the press. Measure the caret
  // in the live document each time the driver checks the target.
  function target(doc, name) {
    if (name !== 'text.end') return findTarget(doc, name);
    const caret = () => {
      const { left, top, bottom } = api.endRect;
      return new DOMRect(left, top, 0, bottom - top);
    };
    return { startContainer: doc.querySelector('.cm-content'), getBoundingClientRect: caret };
  }
  const driver = createDriver({ frame, frameWrap: shell.parentElement, pointerEl, findTarget: target });
  const instant = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const follow = () => preview.contentWindow.scrollTo(0, preview.contentDocument.documentElement.scrollHeight);
  // Creating the page can finish after the press returns. The scene already knows the title.
  let title;
  const write = async (name, text) => {
    const doc = frame.contentDocument;
    if (name === 'text.end') {
      api.revealEnd();
      follow();
      await until('caret', () => {
        const rect = api.endRect;
        const box = doc.querySelector('.cm-scroller').getBoundingClientRect();
        return rect && rect.top >= box.top && rect.bottom <= box.bottom;
      });
    }
    if (!instant && !await driver.point(name, { signal, reveals: 0 })) return false;
    const bracket = text.indexOf('[[');
    for (const [i, ch] of [...text].entries()) {
      signal.throwIfAborted();
      if (bracket < 0 || i < bracket) api.append(ch);
      else {
        // The editor opens completion through its native text input handler.
        if (i === bracket) doc.querySelector('.cm-content').focus({ preventScroll: true });
        doc.execCommand('insertText', false, ch);
      }
      if (!instant || bracket >= 0) await delay(instant ? 16 : 74);
    }
    if (bracket >= 0) {
      title = text.slice(bracket + 2);
      await until('completion', () => doc.querySelector('.cm-tooltip-autocomplete')?.innerText.includes(title));
    } else {
      const words = text.trim().split('\n').at(-1).replaceAll('*', '');
      await until('preview text', () => built() && preview.contentDocument.body.innerText.includes(words));
      follow();
    }
    return true;
  };
  const result = await play(scene, { ...driver, write, writeInstant: write }, { locale, signal, instant });
  if (result !== 'done') return;
  if (!title) throw new Error('Missing page title');
  await until('new page', () => api.text.trimEnd().endsWith(`[[${title}]]`) && built() >= 2 &&
    [...preview.contentDocument.links].some(a => a.textContent === title));
  follow();
}
