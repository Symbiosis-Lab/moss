import { createDriver } from './driver.js?v=steps5';
import { play } from './player.js';
import { findTarget, findControl } from './surfaces/window.js';

const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

// A scripted pointer cannot set :hover. Use the editor’s equivalent open and selected
// states, leaving any existing keyboard selection or open menu alone.
function pointerFeedback(signal) {
  let current, added, pressed;
  function up() {
    if (pressed) pressed.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, pointerType: 'mouse' }));
    pressed = null;
  }
  function clear() {
    up();
    if (added) current.classList.remove(added);
    current = added = null;
  }
  signal.addEventListener('abort', clear, { once: true });
  function hover(element) {
    const hit = element?.closest('.cm-plus, .moss-menu-row');
    if (current === hit) return;
    clear();
    if (!hit) return;
    current = hit;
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
    if (pressed.matches('.moss-menu-row')) {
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

export async function runScene({ shell, frame, preview, api, built, until }, pointerEl, scene, locale, signal, stop, instant) {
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
  const controls = createDriver({ frame: shell, frameWrap: shell.parentElement, pointerEl, findTarget: findControl });
  const showEnd = () => preview.contentWindow.scrollTo(0, preview.contentDocument.documentElement.scrollHeight);
  // Creating the page can finish after the press returns. The scene already knows the title.
  let title;
  const typeInto = async (name, text) => {
    const doc = frame.contentDocument;
    findTarget(doc, name).focus({ preventScroll: true });
    // Focusing an unfocused editor puts the browser's caret at the start of the page.
    api.revealEnd();
    for (const ch of text) {
      signal.throwIfAborted();
      doc.execCommand('insertText', false, ch);
      await delay(instant ? 16 : 74);
    }
    title = text.replace(/^\[\[/, '');
    await until('completion', () => findTarget(doc, 'completion.createPage')?.innerText.includes(title));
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
    const plain = bracket < 0 ? text : text.slice(0, bracket);
    for (const ch of plain) {
      signal.throwIfAborted();
      api.append(ch);
      if (!instant) await delay(74);
    }
    if (bracket >= 0) return typeInto('link.title', text.slice(bracket));
    const words = text.trim().split('\n').at(-1).replaceAll('*', '');
    await until('preview text', () => built() && preview.contentDocument?.body?.innerText.includes(words));
    showEnd();
    return true;
  };
  const drag = async (from, to, options) => {
    if (from === 'window.divider') {
      if (!await controls.dragHandle(from, to, { ...options, instant, mouse: true })) return false;
      await until('closed editor', () => frame.hidden);
      return true;
    }
    const before = api.text;
    if (!await driver.dragHandle(from, to, { ...options, instant })) return false;
    if (api.text === before) throw new Error('Section did not move');
    api.revealEnd();
    const headings = api.text.split('\n').filter(line => line.startsWith('## ')).slice(-2);
    await until('moved section', () => built() && [...preview.contentDocument.querySelectorAll('h2')].slice(-2)
      .map(el => '## ' + el.textContent.trim()).join('\n') === headings.join('\n'));
    showEnd();
    return true;
  };
  const click = async (name, options) => {
    const pane = name.startsWith('window.') ? controls : driver;
    if (!await (instant ? pane.clickInstant : pane.click)(name, options)) return false;
    if (name === 'window.edit') await until('split', () => frame.offsetWidth && !frame.hidden);
    if (name === 'window.phone') await until('phone', () => preview.clientWidth === 390 && preview.clientHeight === 844);
    if (name === 'folder.second') {
      await until('second page', () => api.path !== 'index.md' && api.text.trim() &&
        preview.contentDocument?.body?.innerText.includes(api.text.trim().split('\n').at(-1)));
    }
    if (name === 'completion.createPage') {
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
  await play(scene, { ...driver, drag, dragInstant: drag, typeInto, setTextInto: typeInto, click, clickInstant: click, follow, write, writeInstant: write }, { locale, signal, instant });
}
