import { createDriver } from './driver.js';
import { play } from './player.js';
import { findTarget } from './surfaces/editor.js';

const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

// A scripted pointer cannot set :hover. Use the editor’s equivalent open and selected
// states, leaving any existing keyboard selection or open menu alone.
function pointerFeedback(signal) {
  let current, added, pressed, tint;
  function up() {
    if (pressed) pressed.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerType: 'mouse' }));
    pressed = null;
  }
  function clear() {
    up();
    tint?.cancel();
    tint = null;
    if (added) current.classList.remove(added);
    current = added = null;
  }
  signal.addEventListener('abort', clear, { once: true });
  function hover(element) {
    const hit = element?.closest('.cm-plus, .moss-menu-row, .editor-create-btn, a.site-name');
    if (current === hit) return;
    clear();
    if (!hit) return;
    current = hit;
    if (hit.matches('.editor-create-btn, a.site-name')) {
      tint = hit.animate({ backgroundColor: 'var(--moss-hover-overlay, color-mix(in srgb, currentColor 9%, transparent))' },
        { duration: 120, fill: 'forwards' });
      return;
    }
    const active = hit.matches('.cm-plus') ? 'cm-plus--open' : 'is-active';
    if (!hit.classList.contains(active)) {
      added = active;
      hit.classList.add(active);
    }
  }
  function down(duration) {
    if (!current) return false;
    pressed = current;
    pressed.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, pointerType: 'mouse', buttons: 1 }));
    if (tint || pressed.matches('.moss-menu-row')) {
      pressed.animate([{ backgroundColor: 'var(--moss-color-accent-quiet)' }, {}], { duration });
    }
    return true;
  }
  return { hover, down, up, clear };
}

// The article owns the choreography. The embedded window only opens files, edits and builds.
export async function waitForWindow(shell, signal) {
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
  const { editorFrame: frame, previewFrame: preview } = await until('window', () => win.__docsWindow);
  const api = await until('editor', () => frame.contentWindow.__editor?.path && frame.contentWindow.__editor);
  const built = () => !win.__playground.building && win.__playground.builds.at(-1)?.pages;
  await until('preview', built);
  return { shell, frame, preview, api, built, until };
}

export async function runScene({ shell, frame, preview, api, built, until }, pointerEl, scene, locale, signal, stop) {
  function watch(target) {
    for (const type of ['pointerdown', 'keydown', 'wheel']) {
      target.addEventListener(type, event => { if (event.isTrusted) stop(); }, { capture: true, passive: true, signal });
    }
  }
  watch(shell.contentWindow);
  for (const pane of [frame, preview]) {
    watch(pane.contentWindow);
    pane.addEventListener('load', () => watch(pane.contentWindow), { signal });
  }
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
  const driver = createDriver({ frame, frameWrap: shell.parentElement, pointerEl, findTarget: target, feedback: pointerFeedback(signal) });
  const home = createDriver({ frame: preview, frameWrap: shell.parentElement, pointerEl,
    findTarget: doc => doc.querySelector('a.site-name'), feedback: pointerFeedback(signal) });
  const original = api.path;
  const instant = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const showEnd = () => preview.contentWindow.scrollTo(0, preview.contentDocument.documentElement.scrollHeight);
  // Creating the page can finish after the press returns. The scene already knows the title.
  let title;
  const typeInto = async (name, text) => {
    const doc = frame.contentDocument;
    const heading = findTarget(doc, name);
    for (const ch of text) {
      signal.throwIfAborted();
      doc.execCommand('insertText', false, ch);
      if (!instant) await delay(74);
    }
    heading.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await until('named preview', () => built() >= 2 && preview.contentDocument.querySelector('h1')?.textContent.trim() === text);
    return true;
  };
  const write = async (name, text) => {
    const doc = frame.contentDocument;
    if (name === 'text.end') {
      api.revealEnd();
      showEnd();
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
        if (i === bracket) {
          doc.querySelector('.cm-content').focus({ preventScroll: true });
          api.revealEnd();
        }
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
      showEnd();
    }
    return true;
  };
  const click = async (name, options) => {
    const pane = name === 'preview.home' ? home : driver;
    if (!await (instant ? pane.clickInstant : pane.click)(name, options)) return false;
    if (name === 'page.new') {
      await until('new title', () => api.path !== original && frame.contentDocument.activeElement.id === 'editor-heading');
    } else if (name === 'preview.home') {
      await until('original page', () => api.path === original);
    } else if (name.startsWith('completion.')) {
      await until('new page', () => api.text.trimEnd().endsWith(`[[${title}]]`) && built() >= 2 &&
        [...preview.contentDocument.links].some(a => a.textContent === title));
      showEnd();
    }
    return true;
  };
  const follow = async (name, options) => {
    if (!await driver.follow(name, options)) return false;
    await until('linked page', () => api.path.endsWith(title + '.md'));
    return true;
  };
  await play(scene, { ...driver, typeInto, setTextInto: typeInto, click, clickInstant: click, follow, write, writeInstant: write }, { locale, signal, instant });
}
