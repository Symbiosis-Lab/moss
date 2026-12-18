import { describe, test, expect, afterEach, vi } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView } from '@codemirror/view';
import { EditorState, type Extension } from '@codemirror/state';
import { wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { embedPopoverExtension, openEmbedPopover } from '../embed-popover';
import { openPopover, popoverBodies, popoverState, closePopover, narrow as isNarrow } from '../popover-shell';

/** jsdom has no PointerEvent: a MouseEvent carrying the one pointer field read. */
const pointer = (type: string, init: MouseEventInit = {}) => Object.assign(new MouseEvent(type, { bubbles: true, ...init }), { pointerType: 'mouse' });

const PICTURE = { kind: { kind: 'image' }, resolved: { absolute_path: '/v/logo.png', request_url: 'logo.png', mime_type: 'image/png', size_bytes: 10, width: 4, height: 3 } };
const KINDS: Record<string, unknown> = { 'logo.png': PICTURE, 'paper.pdf': { kind: { kind: 'pdf' } }, 'gone.png': { kind: { kind: 'not-found' } } };
const DOC = 'Intro.\n\n![[logo.png]]\n\n![[paper.pdf]]\n\n![[gone.png]]\n';
const at = (text: string) => DOC.indexOf(text) + 1;

let view: EditorView;
/** Runs the pending measure now; CodeMirror leaves the method out of its types. */
const measure = () => (view as unknown as { measure(): void }).measure();
const open = vi.fn();
const setWidth = vi.fn();
afterEach(() => { view?.destroy(); document.body.innerHTML = ''; vi.restoreAllMocks(); open.mockReset(); setWidth.mockReset(); });

function mount(doc = DOC, more: Extension[] = []): EditorView {
  view = new EditorView({
    state: EditorState.create({
      doc,
      extensions: [
        markdown({ extensions: [wikilinkConfig] }),
        embedPopoverExtension({ resolved: { get: (text) => KINDS[text] as never }, open, setWidth }),
        ...more,
      ],
    }),
    parent: document.body,
  });
  forceParsing(view, view.state.doc.length, 5000);
  return view;
}
const popovers = () => [...document.querySelectorAll<HTMLElement>('.moss-popover')];
/** A window of `width` px whose primary pointer is `pointer`, answering the queries the shell asks. */
const screen = (width: number, pointer: 'coarse' | 'fine') => (q: string) => {
  const max = /max-width: (\d+)px/.exec(q);
  const coarse = q.includes('pointer: coarse');
  return { matches: (!max || width <= Number(max[1])) && (!coarse || pointer === 'coarse') && (!!max || coarse), addEventListener() {}, removeEventListener() {} };
};
const narrow = (on: boolean) => vi.stubGlobal('matchMedia', screen(on ? 390 : 1280, 'coarse'));

describe('the popover shell', () => {
  test("a wide window's popover starts at the text's left edge, so the margin's tiles stay clear", () => {
    narrow(false);
    mount();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    // The editor insets its lines, not its content. The card is placed when its row is measured, after the lines are drawn.
    for (const line of view.contentDOM.querySelectorAll<HTMLElement>('.cm-line')) {
      line.style.paddingLeft = '20px';
      line.getBoundingClientRect = () => ({ left: 100, right: 700, top: 0, bottom: 100, width: 600, height: 100, x: 100, y: 0 }) as DOMRect;
    }
    measure();
    expect(popovers()[0].style.left).toBe('120px');
  });

  test('an embed opens one dialog named for its target, with its kind in words', () => {
    mount();
    expect(openEmbedPopover(view, at('logo.png'), 'pinned')).toBe(true);
    const [dom] = popovers();
    expect(dom.getAttribute('role')).toBe('dialog');
    expect(dom.querySelector('.moss-popover-title')!.textContent).toBe('logo.png');
    expect(dom.querySelector('.moss-popover-kind')!.textContent).toBe('Picture');
    expect(dom.querySelector('.asset-preview')).not.toBeNull();
  });

  test('one is open at a time: opening another embed replaces the first', () => {
    mount();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    openEmbedPopover(view, at('paper.pdf'), 'pinned');
    expect(popovers().map((p) => p.querySelector('.moss-popover-title')!.textContent)).toEqual(['paper.pdf']);
  });

  test('a target that resolves to no object opens nothing', () => {
    mount();
    expect(openEmbedPopover(view, at('gone.png'), 'pinned')).toBe(false);
    expect(openEmbedPopover(view, at('Intro'), 'pinned')).toBe(false);
    expect(popovers()).toHaveLength(0);
  });

  test('the body is the one registered for the kind; the shell takes any kind', () => {
    mount(DOC, [popoverBodies.of({ kind: 'custom', make: () => ({ dom: Object.assign(document.createElement('p'), { textContent: 'custom body' }) }) })]);
    expect(openPopover(view, { from: 0, to: 3, kind: 'custom', mode: 'pinned', title: 'x', label: 'y' })).toBe(true);
    expect(popovers()[0].querySelector('.moss-popover-body')!.textContent).toBe('custom body');
    expect(openPopover(view, { from: 0, to: 3, kind: 'unregistered', mode: 'pinned', title: 'x', label: 'y' })).toBe(false);
  });

  test('Escape closes it and focus goes back to the text', () => {
    mount();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    const dom = popovers()[0];
    expect(document.activeElement).toBe(dom);
    dom.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(popovers()).toHaveLength(0);
    expect(popoverState(view)).toBeNull();
    expect(view.hasFocus).toBe(true);
  });

  test('Escape in the text closes it too, and with none open the key is left alone', () => {
    mount();
    const idle = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    view.contentDOM.dispatchEvent(idle);
    expect(idle.defaultPrevented).toBe(false);
    openEmbedPopover(view, at('logo.png'), 'pinned');
    view.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(popovers()).toHaveLength(0);
  });

  test('a peek takes no focus', () => {
    mount();
    view.focus();
    openEmbedPopover(view, at('logo.png'), 'peek');
    expect(popovers()).toHaveLength(1);
    expect(popovers()[0].contains(document.activeElement)).toBe(false);
    expect(view.hasFocus).toBe(true);
  });

  test('a press on a peek pins it', () => {
    mount();
    openEmbedPopover(view, at('logo.png'), 'peek');
    popovers()[0].dispatchEvent(pointer('pointerdown'));
    expect(popoverState(view)?.mode).toBe('pinned');
  });

  /** The helper arms one tick after the press that opened the surface. */
  const armed = () => new Promise((r) => setTimeout(r, 5));
  const press = (el: Element) => el.dispatchEvent(pointer('mousedown'));

  test('a press outside closes a pinned popover, but not on a grip, inside it, or on a peek', async () => {
    mount();
    const grip = document.body.appendChild(document.createElement('span'));
    grip.className = 'cm-hang';
    grip.dataset.grip = 'embed';
    openEmbedPopover(view, at('logo.png'), 'peek');
    await armed();
    press(document.body);
    expect(popovers()).toHaveLength(1);
    openEmbedPopover(view, at('logo.png'), 'pinned');
    await armed();
    press(grip);
    press(popovers()[0]);
    expect(popovers()).toHaveLength(1);
    press(view.contentDOM);
    expect(popovers()).toHaveLength(0);
  });

  test.each([
    ['the margin or the rest of the chrome', () => press(document.body)],
    ['a press in the preview, which posts it up', () => window.dispatchEvent(new MessageEvent('message', { data: { type: 'moss-preview-pointerdown' } }))],
    ['the webview losing focus', () => window.dispatchEvent(new Event('blur'))],
    ['Escape', () => popovers()[0].dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))],
  ])('a pinned popover closes on %s', async (_name, act) => {
    mount();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    await armed();
    act();
    expect(popovers()).toHaveLength(0);
  });

  test('focus moving into the popover\'s own frame does not close it', async () => {
    mount();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    const frame = popovers()[0].appendChild(document.createElement('iframe'));
    await armed();
    frame.focus();
    window.dispatchEvent(new Event('blur'));
    expect(popovers()).toHaveLength(1);
  });

  test('the press that closes it still reaches the text, so the caret lands', async () => {
    mount();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    await armed();
    let reached = false;
    view.contentDOM.addEventListener('mousedown', () => { reached = true; });
    press(view.contentDOM);
    expect(reached).toBe(true);
    expect(popovers()).toHaveLength(0);
  });

  test('it follows its embed through edits above, and closes when the embed is deleted', () => {
    mount();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    view.dispatch({ changes: { from: 0, insert: 'Added. ' } });
    expect(popoverState(view)!.from).toBe(DOC.indexOf('![[logo.png]]') + 'Added. '.length);
    const from = popoverState(view)!.from;
    view.dispatch({ changes: { from, to: from + '![[logo.png]]'.length } });
    expect(popoverState(view)).toBeNull();
    expect(popovers()).toHaveLength(0);
  });

  test('the original opens from the header', () => {
    mount();
    openEmbedPopover(view, at('paper.pdf'), 'pinned');
    popovers()[0].querySelector<HTMLButtonElement>('.moss-popover-open')!.click();
    expect(open).toHaveBeenCalledWith('paper.pdf', true);
  });

  test('a narrow screen shows it as a sheet, a wide one hangs it from the line', () => {
    narrow(true);
    mount();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    measure();
    expect(popovers()[0].dataset.placement).toBe('sheet');
    expect(popovers()[0].style.top).toBe('');
    closePopover(view);
    narrow(false);
    openEmbedPopover(view, at('logo.png'), 'pinned');
    measure();
    expect(popovers()[0].dataset.placement).not.toBe('sheet');
    expect(popovers()[0].style.top).not.toBe('');
  });

  test('destroying the editor removes the popover', () => {
    mount();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    view.destroy();
    expect(popovers()).toHaveLength(0);
  });
});

describe('what counts as a narrow screen', () => {
  const media = (narrowWidth: boolean) => screen(narrowWidth ? 390 : 1280, 'coarse');
  const inFrame = (frame: boolean, screen: boolean | 'cross-origin') => {
    const top = screen === 'cross-origin'
      ? { get matchMedia(): never { throw new DOMException('Blocked', 'SecurityError'); } }
      : { matchMedia: media(screen) };
    return { dom: { ownerDocument: { defaultView: { matchMedia: media(frame), top } } } } as unknown as EditorView;
  };

  test('an editor framed narrow on a wide screen is not narrow: the screen decides, not the frame', () => {
    expect(isNarrow(inFrame(true, false))).toBe(false);
    expect(isNarrow(inFrame(true, true))).toBe(true);
  });

  test('a narrow pane with a mouse is not narrow: only a touch screen gets the sheet', () => {
    const at = (width: number, pointer: 'coarse' | 'fine') => ({ dom: { ownerDocument: { defaultView: { top: { matchMedia: screen(width, pointer) } } } } }) as unknown as EditorView;
    expect(isNarrow(at(498, 'fine'))).toBe(false);
    expect(isNarrow(at(390, 'coarse'))).toBe(true);
    expect(isNarrow(at(1280, 'coarse'))).toBe(false);
    expect(isNarrow(inFrame(true, true))).toBe(true);
  });

  test('a frame that cannot read its top window falls back to its own width', () => {
    expect(isNarrow(inFrame(true, 'cross-origin'))).toBe(true);
    expect(isNarrow(inFrame(false, 'cross-origin'))).toBe(false);
  });
});

describe('the width body', () => {
  const box = () => document.querySelector<HTMLElement>('.moss-popover-width-box');
  function dragHandle(dx: number): void {
    const handle = box()!.querySelector('.moss-resize-handle')!;
    Object.defineProperty(box()!.parentElement!, 'clientWidth', { value: 400 });
    box()!.getBoundingClientRect = () => ({ width: 200 }) as DOMRect;
    Object.defineProperty(box()!, 'offsetWidth', { value: 200 });
    handle.dispatchEvent(pointer('pointerdown', { clientX: 0 }));
    window.dispatchEvent(pointer('pointermove', { clientX: dx }));
    window.dispatchEvent(pointer('pointerup', { clientX: dx }));
  }

  test('a PDF and a picture have it', () => {
    mount();
    openEmbedPopover(view, at('paper.pdf'), 'pinned');
    expect(box()).not.toBeNull();
    openEmbedPopover(view, at('logo.png'), 'pinned');
    expect(box()).not.toBeNull();
  });

  test('dragging the handle writes the width of this embed once, on release', () => {
    mount(DOC.replace('paper.pdf]]', 'paper.pdf|50%]]'));
    openEmbedPopover(view, at('paper.pdf'), 'pinned');
    expect(box()!.style.width).toBe('50%');
    dragHandle(40);
    expect(setWidth.mock.calls).toEqual([[view, DOC.indexOf('![[paper.pdf'), '60%']]);
  });

  test('the written width redraws the same popover without reloading the file', () => {
    mount();
    openEmbedPopover(view, at('paper.pdf'), 'pinned');
    const file = box()!.firstElementChild!.firstElementChild, from = DOC.indexOf('![[paper.pdf');
    view.dispatch({ changes: { from, to: from + '![[paper.pdf]]'.length, insert: '![[paper.pdf|60%]]' } });
    expect(box()!.style.width).toBe('60%');
    expect(box()!.firstElementChild!.firstElementChild).toBe(file);
  });
});
