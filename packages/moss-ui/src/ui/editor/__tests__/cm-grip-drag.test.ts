import { describe, test, expect, afterEach, beforeAll, vi } from 'vitest';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView, runScopeHandlers } from '@codemirror/view';
import { EditorState, Transaction } from '@codemirror/state';
import { history, undo } from '@codemirror/commands';
import { forceParsing } from '@codemirror/language';
import { MARKDOWN_EXTENSIONS, endsGesture } from '../cm-editor';
import { formatKeysExtension, lineIndicatorExtension } from '../cm-format-keys';
import { markdownStyleExtension } from '../cm-markdown-style';
import { wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { embedPopoverExtension } from '../cm/embed/popover/embed-popover';
import { popoverState } from '../cm/embed/popover/popover-shell';
import { gripDragExtension } from '../cm/grip-drag';

// jsdom paints nothing: every line is given a 10px row so gaps have places.
beforeAll(() => {
  const emptyRect = { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) } as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => emptyRect;
});

let view: EditorView;
afterEach(() => { view?.destroy(); document.body.innerHTML = ''; vi.restoreAllMocks(); });

const SRC = ':::callout\nx\n:::\n\nb\n\nc';
const row = (pos: number) => view.state.doc.lineAt(pos).number * 10;

let written: Transaction[] = [];

function mount(readOnly = false, doc = SRC): void {
  written = [];
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  view = new EditorView({
    parent,
    state: EditorState.create({
      doc,
      extensions: [markdown({ extensions: MARKDOWN_EXTENSIONS }), history(), formatKeysExtension(), lineIndicatorExtension(), markdownStyleExtension(), EditorState.readOnly.of(readOnly), EditorView.updateListener.of((u) => { written.push(...u.transactions.filter((tr) => tr.docChanged)); })],
    }),
  });
  forceParsing(view, doc.length, 1e9);
  view.coordsAtPos = (pos) => ({ left: 0, right: 0, top: row(pos) - 10, bottom: row(pos) }) as DOMRect;
}

const pointer = (target: Element, type: string, y = 0, pointerType = 'mouse') =>
  target.dispatchEvent(Object.assign(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: 0, clientY: y }), { isPrimary: true, pointerId: 1, pointerType }));
const grip = () => view.dom.querySelector('.cm-hang[data-grip]')!;
/** Press the first grip, travel past the threshold, then run `between` before releasing at `releaseY`. */
function drag(releaseY: number, between?: () => void): void {
  pointer(grip(), 'pointerdown', 0);
  pointer(view.dom, 'pointermove', 20);
  between?.();
  pointer(view.dom, 'pointermove', releaseY);
  pointer(view.dom, 'pointerup', releaseY);
}

describe('dragging a grip', () => {
  test('a block dropped past the last sibling moves, in one undo step', () => {
    mount();
    drag(85);
    expect(view.state.doc.toString()).toBe('b\n\nc\n\n:::callout\nx\n:::');
  });

  test('a document that changed mid-drag is left as it is: the siblings were read from the old one', () => {
    mount();
    drag(85, () => view.dispatch({ changes: { from: 0, insert: 'Z\n\n' } }));
    expect(view.state.doc.toString()).toBe('Z\n\n' + SRC);
    expect(view.dom.querySelector('.cm-grip-lifted')).toBeNull();
  });

  test('a read-only editor does not drag', () => {
    mount(true);
    drag(85, () => expect(view.dom.querySelector('.cm-grip-lifted')).toBeNull());
    expect(view.state.doc.toString()).toBe(SRC);
    expect(view.dom.classList.contains('cm-grippable')).toBe(false);
  });

  test('destroying the view mid-drag lets go of the Esc listener', () => {
    mount();
    const remove = vi.spyOn(document, 'removeEventListener');
    pointer(grip(), 'pointerdown', 0);
    view.destroy();
    expect(remove).toHaveBeenCalledWith('keydown', expect.any(Function), true);
  });

  test('losing the pointer cancels the drag', () => {
    mount();
    pointer(grip(), 'pointerdown', 0);
    pointer(view.dom, 'pointermove', 20);
    expect(view.dom.querySelector('.cm-grip-lifted')).not.toBeNull();
    view.dom.dispatchEvent(new Event('lostpointercapture'));
    expect(view.dom.querySelector('.cm-grip-lifted')).toBeNull();
    pointer(view.dom, 'pointerup', 85);
    expect(view.state.doc.toString()).toBe(SRC);
  });

  test('a drop is saved at once, while moving a block with Alt-ArrowDown waits for the typing pause', () => {
    mount();
    drag(85);
    expect(written.map(endsGesture)).toEqual([true]);
    written = [];
    view.dispatch({ selection: { anchor: 0 } });
    runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'ArrowDown', altKey: true, bubbles: true, cancelable: true }), 'editor');
    expect(written.map(endsGesture)).toEqual([false]);
  });
});

describe('a finger on a grip', () => {
  const HOLD = 350;
  const scrollBlocked = () => { const e = new Event('touchmove', { bubbles: true, cancelable: true }); view.contentDOM.dispatchEvent(e); return e.defaultPrevented; };
  afterEach(() => { vi.useRealTimers(); });

  test('moving before the hold is a scroll: nothing lifts, nothing moves, the page may scroll', () => {
    mount();
    pointer(grip(), 'pointerdown', 0, 'touch');
    pointer(view.dom, 'pointermove', 20, 'touch');
    expect(scrollBlocked()).toBe(false);
    pointer(view.dom, 'pointermove', 85, 'touch');
    pointer(view.dom, 'pointerup', 85, 'touch');
    expect(view.state.doc.toString()).toBe(SRC);
    expect(view.state.selection.main.empty).toBe(true);
  });

  test('held, then moved, it drags, and the page does not scroll with it', () => {
    vi.useFakeTimers();
    mount();
    pointer(grip(), 'pointerdown', 0, 'touch');
    vi.advanceTimersByTime(HOLD);
    grip().dispatchEvent(new Event('lostpointercapture', { bubbles: true })); // the grip gives the finger up to the editor
    expect(scrollBlocked()).toBe(true);
    pointer(view.dom, 'pointermove', 20, 'touch');
    pointer(view.dom, 'pointermove', 85, 'touch');
    pointer(view.dom, 'pointerup', 85, 'touch');
    expect(view.state.doc.toString()).toBe('b\n\nc\n\n:::callout\nx\n:::');
    expect(scrollBlocked()).toBe(false);
  });

  test('a tap is a press', () => {
    mount();
    pointer(grip(), 'pointerdown', 0, 'touch');
    pointer(view.dom, 'pointerup', 2, 'touch');
    expect(view.state.selection.main.to).toBe(SRC.indexOf('\n\nb'));
  });
});

describe('a block with options', () => {
  const GRID = ':::grid {per-line=3 .plate}\nx\n:::\n\nb';
  const panel = () => document.querySelector<HTMLElement>('.cm-block-options');
  const choice = (label: string) => [...panel()!.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent === label)!;

  test('a tap on its grip opens the options, and a choice rewrites the fence line in one undo step', () => {
    mount(false, GRID);
    pointer(grip(), 'pointerdown', 0);
    pointer(view.dom, 'pointerup', 2);
    expect(panel()).not.toBeNull();
    expect(choice('Text').getAttribute('aria-checked')).toBe('true');

    choice('Wide').click();
    expect(view.state.doc.line(1).text).toBe(':::grid {per-line=3 .plate wide}');
    expect(choice('Wide').getAttribute('aria-checked')).toBe('true');
    expect(written).toHaveLength(1);

    undo(view);
    expect(view.state.doc.toString()).toBe(GRID);

    panel()!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(panel()).toBeNull();
  });

  test('a drag moves the block and opens nothing', () => {
    mount(false, GRID);
    pointer(grip(), 'pointerdown', 0);
    pointer(view.dom, 'pointermove', 20);
    pointer(view.dom, 'pointermove', 55);
    pointer(view.dom, 'pointerup', 55);
    expect(panel()).toBeNull();
    expect(view.state.doc.toString()).toBe('b\n\n:::grid {per-line=3 .plate}\nx\n:::');
  });
});

test.each([['with no siblings', false], ['in a read-only editor', true]])('a grip %s is still pressed, and never dragged', (_name, readOnly) => {
  const press = vi.fn(), move = vi.fn();
  view = new EditorView({
    parent: document.body,
    state: EditorState.create({
      doc: SRC,
      extensions: [
        markdown({ extensions: MARKDOWN_EXTENSIONS }), markdownStyleExtension(), EditorState.readOnly.of(readOnly),
        gripDragExtension({ press, move, siblingsAt: () => null }),
      ],
    }),
  });
  forceParsing(view, SRC.length, 1e9);
  pointer(grip(), 'pointerdown');
  pointer(view.dom, 'pointerup');
  expect(press).toHaveBeenCalledTimes(1);
  pointer(grip(), 'pointerdown');
  pointer(view.dom, 'pointermove', 20);
  expect(view.dom.classList.contains('cm-grip-dragging')).toBe(false);
  pointer(view.dom, 'pointerup', 20);
  expect(press).toHaveBeenCalledTimes(1);
  expect(move).not.toHaveBeenCalled();
});

describe.each([['mouse', false], ['touch', false], ['mouse', true]])("a tile under a %s (read-only %s)", (pointerType, readOnly) => {
  const EMBEDS = '![[a.png]]\n\n![[b.png]]';
  const tile = (n: number) => view.dom.querySelectorAll('.cm-hang[data-grip]')[n];
  const click = (n: number) => { pointer(tile(n), 'pointerdown', 0, pointerType); pointer(view.dom, 'pointerup', 0, pointerType); };
  const opened = () => popoverState(view)?.title;

  test('opens its own embed, pinned; another press moves it, the same press closes it', () => {
    view = new EditorView({
      parent: document.body,
      state: EditorState.create({
        doc: EMBEDS,
        extensions: [
          markdown({ extensions: [...MARKDOWN_EXTENSIONS, wikilinkConfig] }), formatKeysExtension(), lineIndicatorExtension(), markdownStyleExtension(), EditorState.readOnly.of(readOnly),
          embedPopoverExtension({ resolved: { get: () => ({ kind: { kind: 'image' } }) as never }, open: () => {}, setWidth: () => {} }),
        ],
      }),
    });
    forceParsing(view, EMBEDS.length, 1e9);
    click(1);
    expect([opened(), popoverState(view)?.mode]).toEqual(['b.png', 'pinned']);
    click(0);
    expect(opened()).toBe('a.png');
    click(0);
    expect(opened()).toBeUndefined();
    expect(view.state.doc.toString()).toBe(EMBEDS);
  });
});
