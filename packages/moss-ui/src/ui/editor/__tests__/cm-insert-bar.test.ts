import { shortcodeBlockExtension } from '@symbiosis-lab/moss-syntax/cm6';
import { describe, test, expect, beforeEach, afterEach } from 'vitest';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { insertBarVisible, InsertBar, insertBarExtension, type InsertBarHooks } from '../cm-insert-bar';
import { slashMenuField, setSlashMenu } from '../cm-slash-menu';

function makeState(doc: string, anchor: number, head?: number) {
  return EditorState.create({
    doc,
    selection: { anchor, head: head ?? anchor },
    extensions: [slashMenuField, shortcodeBlockExtension()],
  });
}

describe('insertBarVisible', () => {
  test('present while the editor has focus, on an empty line or a text line', () => {
    expect(insertBarVisible(makeState('', 0), true)).toBe(true);
    expect(insertBarVisible(makeState('hello', 3), true)).toBe(true);
    expect(insertBarVisible(makeState('hello', 0, 5), true)).toBe(true);
  });

  test('hidden without focus', () => {
    expect(insertBarVisible(makeState('hello', 3), false)).toBe(false);
  });

  test('hidden while the insert menu is open', () => {
    const state = makeState('/', 1).update({
      effects: setSlashMenu.of({ active: true, query: '', triggerFrom: 0, selectedIndex: 0 }),
    }).state;
    expect(insertBarVisible(state, true)).toBe(false);
  });

  test('hidden when read-only', () => {
    const state = EditorState.create({ doc: 'x', extensions: [slashMenuField, EditorState.readOnly.of(true)] });
    expect(insertBarVisible(state, true)).toBe(false);
  });
});

describe('InsertBar controller', () => {
  let view: EditorView;
  let container: HTMLDivElement;
  let bar: InsertBar;
  let commented: number;
  let hooks: InsertBarHooks;

  beforeEach(() => {
    commented = 0;
    hooks = { onComment: () => { commented++; } };
    container = document.createElement('div');
    document.body.appendChild(container);
    view = new EditorView({ state: makeState('', 0), parent: container });
    bar = new InsertBar(view, hooks);
  });

  afterEach(() => {
    bar.destroy();
    view.destroy();
    container.remove();
  });

  test('mounts hidden, falling back to document.body when there is no CM pane', () => {
    expect(document.body.contains(bar.dom)).toBe(true);
    expect(bar.dom.classList.contains('visible')).toBe(false);
    expect(bar.dom.getAttribute('aria-hidden')).toBe('true');
  });

  // The bar is anchored INSIDE the CM pane so it rides above .create-status
  // without measuring it. The fallback above is what jsdom exercises, so the
  // real target needs its own test or the anchoring silently regresses to
  // body-mounted (viewport-anchored) and overlaps the create status line again.
  test('mounts into the pane\'s band, which is what divides the row', () => {
    const pane = document.createElement('div');
    pane.id = 'moss-editor-cm';
    document.body.appendChild(pane);
    const paneView = new EditorView({ state: makeState('', 0), parent: pane });
    const paneBar = new InsertBar(paneView, hooks);
    try {
      expect(pane.contains(paneBar.dom)).toBe(true);
      // The BAND, not the pane: the bar's width fit reads its column gap and
      // the cluster's floor off that element, so a bar parked one level up
      // would measure a grid it is not in.
      expect(paneBar.dom.parentElement).toBe(pane.querySelector('.editor-band'));
    } finally {
      paneBar.destroy();
      paneView.destroy();
      pane.remove();
    }
  });

  test('hides while the slash menu is open', () => {
    bar.sync(true);
    view.dispatch({
      effects: setSlashMenu.of({ active: true, query: '', triggerFrom: 0, selectedIndex: 0 }),
    });
    bar.sync(true);
    expect(bar.dom.classList.contains('visible')).toBe(false);
  });

  test('shows on focus and hides again', () => {
    bar.sync(true);
    expect(bar.dom.classList.contains('visible')).toBe(true);
    bar.sync(false);
    expect(bar.dom.classList.contains('visible')).toBe(false);
  });

  test('has no insert page: nothing in it inserts a block', () => {
    expect(bar.dom.querySelector('[data-cmd], .insert-bar-more, .insert-bar-chip')).toBeNull();
  });

  test('format page renders heading, quote, + the six ftbar actions', () => {
    const btns = bar.dom.querySelectorAll('.insert-bar-page button[data-fmt]');
    expect([...btns].map((b) => b.getAttribute('data-fmt'))).toEqual([
      'heading', 'quote', 'bold', 'italic', 'strike', 'code', 'link', 'comment',
    ]);
  });

  test('every format button carries the tooltip shortcut chip of its keymap twin', () => {
    // Chips must mirror the live bindings (cm-format-keys.ts / cm-comment.ts);
    // a wrong chip is worse than none.
    const chips = Object.fromEntries(
      [...bar.dom.querySelectorAll('.insert-bar-page button[data-fmt]')]
        .map((b) => [b.getAttribute('data-fmt'), b.getAttribute('data-tooltip-kbd')]),
    );
    expect(chips).toEqual({
      heading: '⌘⌥2', quote: '⌘⇧9', bold: '⌘B', italic: '⌘I',
      strike: '⌘⇧S', code: '⌘~', link: '⌘K', comment: '⌘⇧M',
    });
  });

  test('heading button on a text line turns it into an H2 via toggleHeading', () => {
    view.dispatch({ changes: { from: 0, insert: 'hello' }, selection: { anchor: 3 } });
    bar.sync(true);
    (bar.dom.querySelector('button[data-fmt="heading"]') as HTMLButtonElement)
      .dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(view.state.doc.toString()).toBe('## hello');
  });

  test('quote button on a text line prefixes it with "> " via toggleBlockquote', () => {
    view.dispatch({ changes: { from: 0, insert: 'hello' }, selection: { anchor: 3 } });
    bar.sync(true);
    (bar.dom.querySelector('button[data-fmt="quote"]') as HTMLButtonElement)
      .dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(view.state.doc.toString()).toBe('> hello');
  });

  test('bold button on a range wraps it via the formatMark engine', () => {
    view.dispatch({ changes: { from: 0, insert: 'hello' }, selection: { anchor: 0, head: 5 } });
    bar.sync(true);
    (bar.dom.querySelector('button[data-fmt="bold"]') as HTMLButtonElement)
      .dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(view.state.doc.toString()).toBe('**hello**');
  });

  test('bold button at a collapsed caret mid-word toggles the word (⌘B parity)', () => {
    view.dispatch({ changes: { from: 0, insert: 'hello' }, selection: { anchor: 3 } });
    bar.sync(true);
    (bar.dom.querySelector('button[data-fmt="bold"]') as HTMLButtonElement)
      .dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(view.state.doc.toString()).toBe('**hello**');
  });

  test('comment button routes to the onComment hook', () => {
    view.dispatch({ changes: { from: 0, insert: 'hello' }, selection: { anchor: 0, head: 5 } });
    bar.sync(true);
    (bar.dom.querySelector('button[data-fmt="comment"]') as HTMLButtonElement)
      .dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(commented).toBe(1);
  });

  test('mousedown anywhere on the bar is prevented (editor keeps focus + caret)', () => {
    const ev = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
    bar.dom.querySelector('button[data-fmt="heading"]')!.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
  });

  test('destroy removes the DOM node', () => {
    const dom = bar.dom;
    bar.destroy();
    expect(document.body.contains(dom)).toBe(false);
  });
});

// ── insertBarExtension — lifecycle through the real plugin path ───────────

describe('insertBarExtension lifecycle', () => {
  function mount(hooks: InsertBarHooks) {
    const container = document.createElement('div');
    document.body.appendChild(container);
    const view = new EditorView({
      state: EditorState.create({
        doc: '',
        selection: { anchor: 0 },
        extensions: [slashMenuField, shortcodeBlockExtension(), insertBarExtension(hooks)],
      }),
      parent: container,
    });
    return { view, container };
  }
  const stubHooks: InsertBarHooks = {};

  test('view.destroy() removes the bar from document.body', () => {
    const { view, container } = mount(stubHooks);
    expect(document.querySelectorAll('.insert-bar').length).toBe(1);
    view.destroy();
    container.remove();
    expect(document.querySelectorAll('.insert-bar').length).toBe(0);
  });

  test('an editor remount never stacks bars', () => {
    const a = mount(stubHooks);
    a.view.destroy();
    a.container.remove();
    const b = mount(stubHooks);
    expect(document.querySelectorAll('.insert-bar').length).toBe(1);
    b.view.destroy();
    b.container.remove();
  });
});
