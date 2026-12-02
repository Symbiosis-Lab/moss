import { describe, test, expect, afterEach, beforeEach, vi } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { embedPopoverExtension, toggleEmbedPopover } from '../embed-popover';
import { PEEK_GRACE_MS } from '../embed-peek';
import { popoverState } from '../popover-shell';

/** jsdom has no PointerEvent: a MouseEvent carrying the one pointer field read. */
const pointer = (type: string, init: MouseEventInit = {}) => Object.assign(new MouseEvent(type, { bubbles: true, ...init }), { pointerType: 'mouse' });

const KINDS: Record<string, unknown> = { 'logo.png': { kind: { kind: 'image' } }, 'paper.pdf': { kind: { kind: 'pdf' } } };
const DOC = 'Intro.\n\n![[logo.png]]\n\n![[paper.pdf]]\n';
const LOGO = DOC.indexOf('![[logo.png]]');

let view: EditorView;
let pointerAt: number | null;

beforeEach(() => {
  vi.useFakeTimers();
  view = new EditorView({
    state: EditorState.create({
      doc: DOC,
      extensions: [markdown({ extensions: [wikilinkConfig] }), embedPopoverExtension({ resolved: { get: (text) => KINDS[text] as never }, open: vi.fn(), setWidth: vi.fn() })],
    }),
    parent: document.body,
  });
  forceParsing(view, view.state.doc.length, 5000);
  view.posAtCoords = (() => pointerAt) as typeof view.posAtCoords;
});
afterEach(() => { view.destroy(); document.body.innerHTML = ''; vi.useRealTimers(); });

const move = (target: Element, meta: boolean, buttons = 0) => target.dispatchEvent(pointer('pointermove', { metaKey: meta, buttons }));
const onLine = (meta: boolean) => { pointerAt = LOGO + 2; move(view.contentDOM, meta); };
const onPopover = () => move(document.querySelector('.moss-popover')!, false);
const offBoth = () => move(document.body, false);
const open = () => document.querySelectorAll('.moss-popover').length;

describe('the Cmd-hover peek', () => {
  test('Cmd over an embed opens a peek that takes no focus; without Cmd nothing opens', () => {
    view.focus();
    onLine(false);
    expect(open()).toBe(0);
    onLine(true);
    expect(popoverState(view)?.mode).toBe('peek');
    expect(view.hasFocus).toBe(true);
  });

  test('it stays while the pointer is on the line, with Cmd released', () => {
    onLine(true);
    onLine(false);
    vi.advanceTimersByTime(PEEK_GRACE_MS * 4);
    expect(open()).toBe(1);
  });

  test('it stays while the pointer is on the popover, and closes once the pointer has left both', () => {
    onLine(true);
    onPopover();
    vi.advanceTimersByTime(PEEK_GRACE_MS * 4);
    expect(open()).toBe(1);
    offBoth();
    vi.advanceTimersByTime(PEEK_GRACE_MS - 1);
    expect(open()).toBe(1);
    vi.advanceTimersByTime(2);
    expect(open()).toBe(0);
  });

  test('crossing from the line to the popover slowly, through a moment over neither, never closes it', () => {
    onLine(true);
    for (let i = 0; i < 5; i++) {
      offBoth();
      vi.advanceTimersByTime(PEEK_GRACE_MS - 50);
      expect(open()).toBe(1);
      onLine(false);
    }
    offBoth();
    vi.advanceTimersByTime(PEEK_GRACE_MS - 50);
    onPopover();
    vi.advanceTimersByTime(PEEK_GRACE_MS * 4);
    expect(open()).toBe(1);
  });

  test('Cmd pressed with the pointer already resting on the line opens it', () => {
    onLine(false);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Meta', metaKey: true }));
    expect(open()).toBe(1);
  });

  test('a pinned popover is left alone by the pointer', () => {
    view.dispatch({ selection: { anchor: LOGO } });
    toggleEmbedPopover(view);
    offBoth();
    vi.advanceTimersByTime(PEEK_GRACE_MS * 4);
    expect(popoverState(view)?.mode).toBe('pinned');
  });
});

describe('the key', () => {
  test('Mod-Shift-y opens the popover of the embed at the caret, pinned, and closes it again', () => {
    view.dispatch({ selection: { anchor: LOGO + 3 } });
    const press = () => view.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: 'Y', keyCode: 89, ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
    press();
    expect(popoverState(view)?.mode).toBe('pinned');
    press();
    expect(popoverState(view)).toBeNull();
  });

  test('on a caret that is on no embed it does nothing', () => {
    view.dispatch({ selection: { anchor: 2 } });
    expect(toggleEmbedPopover(view)).toBe(false);
  });
});
