import { describe, test, expect, afterEach, beforeEach, vi } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { embedPopoverExtension, toggleEmbedPopover } from '../embed-popover';
import { shortcodeBlockConfig } from '@symbiosis-lab/moss-syntax';
import { PEEK_GRACE_MS, HINT_REST_MS } from '../embed-peek';
import { initTooltips, destroyTooltips } from '../../../../../components/tooltip';
import { closePopover, popoverState } from '../popover-shell';

/** jsdom has no PointerEvent: a MouseEvent carrying the one pointer field read. */
const pointer = (type: string, init: MouseEventInit = {}) => Object.assign(new MouseEvent(type, { bubbles: true, ...init }), { pointerType: 'mouse' });

const KINDS: Record<string, unknown> = { 'logo.png': { kind: { kind: 'image' } }, 'paper.pdf': { kind: { kind: 'pdf' } } };
const DOC = 'Intro.\n\n![[logo.png]]\n\n![[paper.pdf]]\n';
const LOGO = DOC.indexOf('![[logo.png]]');

let view: EditorView;
let pointerAt: number | null;
/** What a precise lookup finds: null when the pointer is on the empty rest of a line. */
let textAt: number | null | 'same' = 'same';
let mac = true;
const platform = vi.spyOn(navigator, 'platform', 'get');

/** The platform's peek key: Command on a Mac, Ctrl elsewhere. */
const keyFlags = (held: boolean) => (mac ? { metaKey: held } : { ctrlKey: held });

beforeEach(() => {
  mac = true;
  textAt = 'same';
  platform.mockImplementation(() => (mac ? 'MacIntel' : 'Linux x86_64'));
  vi.useFakeTimers();
  initTooltips();
  view = new EditorView({
    state: EditorState.create({
      doc: DOC,
      extensions: [markdown({ extensions: [wikilinkConfig] }), embedPopoverExtension({ resolved: { get: (text) => KINDS[text] as never }, open: vi.fn(), setWidth: vi.fn() })],
    }),
    parent: document.body,
  });
  forceParsing(view, view.state.doc.length, 5000);
  view.posAtCoords = ((_c: unknown, precise?: boolean) => (precise === false || textAt === 'same' ? pointerAt : textAt)) as typeof view.posAtCoords;
});
afterEach(() => { destroyTooltips(); view.destroy(); document.body.innerHTML = ''; vi.useRealTimers(); });

const move = (target: Element, held: boolean, buttons = 0) => target.dispatchEvent(pointer('pointermove', { ...keyFlags(held), buttons }));
const onLine = (held: boolean) => { pointerAt = LOGO + 2; move(view.contentDOM, held); };
const keyEvent = (type: 'keydown' | 'keyup', init: KeyboardEventInit) => document.dispatchEvent(new KeyboardEvent(type, init));
const hint = () => document.querySelector('.moss-tooltip.visible')?.textContent ?? null;
const onPopover = () => move(document.querySelector('.moss-popover')!, false);
const offBoth = () => move(document.body, false);
const open = () => document.querySelectorAll('.moss-popover').length;
const closeAll = () => closePopover(view);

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
    keyEvent('keydown', { key: 'Meta', metaKey: true });
    expect(open()).toBe(1);
  });

  test('Ctrl is the key off a Mac and Command is not; on a Mac Ctrl is not', () => {
    mac = false;
    pointerAt = LOGO + 2;
    view.contentDOM.dispatchEvent(pointer('pointermove', { metaKey: true }));
    expect(open()).toBe(0);
    view.contentDOM.dispatchEvent(pointer('pointermove', { ctrlKey: true }));
    expect(open()).toBe(1);
    closeAll();
    mac = true;
    view.contentDOM.dispatchEvent(pointer('pointermove', { ctrlKey: true }));
    expect(open()).toBe(0);
  });

  test('it opens only over the embed text, not the empty rest of its line', () => {
    pointerAt = LOGO + 2;
    textAt = null;
    move(view.contentDOM, true);
    expect(open()).toBe(0);
  });

  test('a key pressed with the modifier down is a chord, not a hold', () => {
    onLine(false);
    keyEvent('keydown', { key: 'c', metaKey: true });
    expect(open()).toBe(0);
  });

  test('the pointer leaving the page, or the window losing focus, closes it after the grace', () => {
    onLine(true);
    document.body.dispatchEvent(pointer('pointerout', { relatedTarget: null }));
    vi.advanceTimersByTime(PEEK_GRACE_MS + 1);
    expect(open()).toBe(0);
    onLine(true);
    window.dispatchEvent(new Event('blur'));
    vi.advanceTimersByTime(PEEK_GRACE_MS + 1);
    expect(open()).toBe(0);
  });

  test('resting on the embed without the key opens no popover', () => {
    onLine(false);
    vi.advanceTimersByTime(HINT_REST_MS * 4);
    expect(open()).toBe(0);
  });

  test('a pinned popover is left alone by the pointer', () => {
    view.dispatch({ selection: { anchor: LOGO } });
    toggleEmbedPopover(view);
    offBoth();
    vi.advanceTimersByTime(PEEK_GRACE_MS * 4);
    expect(popoverState(view)?.mode).toBe('pinned');
  });
});

describe('the hint', () => {
  test('a rest on the embed text names the key, Command on a Mac and Ctrl elsewhere', () => {
    onLine(false);
    expect(hint()).toBeNull();
    vi.advanceTimersByTime(HINT_REST_MS + 1);
    expect(hint()).toBe('Hold ⌘ to preview');
    offBoth();
    expect(hint()).toBeNull();
    mac = false;
    onLine(false);
    vi.advanceTimersByTime(HINT_REST_MS + 1);
    expect(hint()).toBe('Hold Ctrl to preview');
  });

  test('moving restarts the rest, and the hint goes when the peek opens', () => {
    onLine(false);
    vi.advanceTimersByTime(HINT_REST_MS - 100);
    onLine(false);
    vi.advanceTimersByTime(HINT_REST_MS - 100);
    expect(hint()).toBeNull();
    vi.advanceTimersByTime(200);
    expect(hint()).not.toBeNull();
    onLine(true);
    expect(popoverState(view)?.mode).toBe('peek');
    expect(hint()).toBeNull();
  });

  test('touch shows none', () => {
    pointerAt = LOGO + 2;
    view.contentDOM.dispatchEvent(Object.assign(new MouseEvent('pointermove', { bubbles: true }), { pointerType: 'touch' }));
    vi.advanceTimersByTime(HINT_REST_MS * 4);
    expect(hint()).toBeNull();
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

describe("Cmd-hover on a hero's picture", () => {
  const HERO = ':::hero {image=a.jpg align=left}\n# Title\n:::\n';
  let hero: EditorView;
  beforeEach(() => {
    hero = new EditorView({
      state: EditorState.create({
        doc: HERO,
        extensions: [markdown({ extensions: [shortcodeBlockConfig, wikilinkConfig] }), embedPopoverExtension({ resolved: { get: () => ({ kind: { kind: 'image' } }) as never }, open: vi.fn(), setWidth: vi.fn() })],
      }),
      parent: document.body,
    });
    forceParsing(hero, HERO.length, 5000);
  });
  afterEach(() => hero.destroy());
  const hover = (pos: number) => { hero.posAtCoords = (() => pos) as typeof hero.posAtCoords; hero.contentDOM.dispatchEvent(pointer('pointermove', { metaKey: true })); };

  test('over the file name it opens the picture popover, over the rest of the fence line it does not', () => {
    hover(HERO.indexOf('align'));
    expect(popoverState(hero)).toBeNull();
    hover(HERO.indexOf('a.jpg') + 1);
    expect(popoverState(hero)?.mode).toBe('peek');
    expect(document.querySelector('.moss-popover-title')?.textContent).toBe('a.jpg');
  });
});
