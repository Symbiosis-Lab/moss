import { describe, test, expect, afterEach, vi } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { history, undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { embedPopoverExtension, openEmbedPopover, type EmbedPopoverDeps } from '../embed-popover';
import { createApplyEmbedWidth } from '../../../../embed-width';
import { replaceAsset } from '../../../../cm-reference-card';
import { problemsExtension } from '../../../../cm-problems';

vi.mock('../../../../asset-picker/browse-button', () => ({ pickAssetRef: vi.fn(async () => ({ insert: 'found.png' })) }));

// Each row's edit is one undo step of its own, even right after typing that touches the embed.
const pointer = (type: string, init: MouseEventInit = {}) => Object.assign(new MouseEvent(type, { bubbles: true, ...init }), { pointerType: 'mouse' });
const notFound = { target: 'gone.png', is_embed: true, kind: { kind: 'not-found' }, resolved: null, url: null, anchor: null, resolved_path: null, message: null, candidates: [] };
const KINDS: Record<string, unknown> = { 'paper.pdf': { kind: { kind: 'pdf' } }, 'gone.png': notFound };
const cache = { get: (text: string) => KINDS[text] } as never;
const applyWidth = createApplyEmbedWidth(async (md, width) => (width ? md.replace(']]', `|${width}]]`) : md));

let view: EditorView;
afterEach(() => { view?.destroy(); document.body.innerHTML = ''; });

function mount(doc: string, pick?: EmbedPopoverDeps['pick']): EditorView {
  view = new EditorView({
    state: EditorState.create({
      doc,
      extensions: [
        history(),
        markdown({ extensions: [wikilinkConfig] }),
        problemsExtension({ resolvedCache: cache, projectRoot: () => '/site' }),
        embedPopoverExtension({ resolved: cache, open: () => {}, setWidth: (v, from, w) => { void applyWidth(v, from, w); }, pick }),
      ],
    }),
    parent: document.body,
  });
  forceParsing(view, doc.length, 5000);
  return view;
}
/** Types `text` at `pos` the way a keystroke does. */
const type = (pos: number, text: string) => view.dispatch({ changes: { from: pos, insert: text }, userEvent: 'input.type' });
const doc = () => view.state.doc.toString();

describe('one undo step per popover row', () => {
  test('a width, then Done: one undo takes back the width and keeps the typing', async () => {
    const DOC = 'Intro.\n\n![[paper.pdf]]\n';
    mount(DOC);
    type(DOC.indexOf(']]') + 2, ' x');
    const typed = doc();
    openEmbedPopover(view, typed.indexOf('![[') + 1, 'pinned');
    const box = document.querySelector<HTMLElement>('.moss-popover-width-box')!;
    Object.defineProperty(box.parentElement!, 'clientWidth', { value: 400 });
    box.getBoundingClientRect = () => ({ width: 200 }) as DOMRect;
    Object.defineProperty(box, 'offsetWidth', { value: 200 });
    box.querySelector('.cm-lp-image-handle')!.dispatchEvent(pointer('pointerdown', { clientX: 0 }));
    window.dispatchEvent(pointer('pointermove', { clientX: 40 }));
    window.dispatchEvent(pointer('pointerup', { clientX: 40 }));
    await vi.waitFor(() => expect(doc()).toContain('|60%]]'));
    document.querySelector<HTMLButtonElement>('.moss-popover-done')!.click();
    undo(view);
    expect(doc()).toBe(typed);
  });

  test('Remove: one undo brings the picture back and keeps the typing', () => {
    const DOC = 'Intro.\n\n![[gone.png|60%]]\n';
    mount(DOC, { pagePath: () => 'index.md', projectRoot: () => '/site' });
    type(DOC.indexOf(']]') + 2, ' x');
    const typed = doc();
    openEmbedPopover(view, typed.indexOf('![[') + 1, 'pinned');
    [...document.querySelectorAll<HTMLButtonElement>('.moss-popover-missing button')][1].click();
    expect(doc()).not.toContain('gone.png');
    undo(view);
    expect(doc()).toBe(typed);
  });

  test('Choose a file…: one undo restores the old file and keeps the typing', async () => {
    const DOC = 'Intro.\n\n![[gone.png|60%]]\n';
    mount(DOC);
    const end = DOC.indexOf('|60%');
    type(end, 's');
    const typed = doc();
    await replaceAsset(view, { from: DOC.indexOf('gone.png'), to: end + 1 }, { pagePath: () => 'index.md', projectRoot: () => '/site' });
    expect(doc()).toContain('![[found.png|60%]]');
    undo(view);
    expect(doc()).toBe(typed);
  });
});
