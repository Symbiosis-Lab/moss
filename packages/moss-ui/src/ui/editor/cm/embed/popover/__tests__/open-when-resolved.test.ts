import { describe, test, expect, afterEach } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { shortcodeBlockConfig, wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { shortcodeBlockField } from '@symbiosis-lab/moss-syntax/cm6';
import { refsResolvedEffect } from '../../../../cm-reference-resolver';
import { embedPopoverExtension, toggleEmbedPopover } from '../embed-popover';

const IMAGE = { kind: { kind: 'image' }, resolved: { absolute_path: '/site/a.jpg', request_url: 'http://x/a.jpg', mime_type: 'image/jpeg', width: 400, height: 200, size_bytes: 1 } };
let view: EditorView;
afterEach(() => { view?.destroy(); document.body.innerHTML = ''; });

function mount(doc: string, answered: string[] = []) {
  let answer: unknown;
  view = new EditorView({
    state: EditorState.create({ doc, extensions: [shortcodeBlockField, markdown({ extensions: [shortcodeBlockConfig, wikilinkConfig] }), embedPopoverExtension({ resolved: { get: (t: string) => (answered.includes(t) ? IMAGE : answer) as never }, open: () => {}, setWidth: () => {} })] }),
    parent: document.body,
  });
  forceParsing(view, doc.length, 5000);
  return { resolve: () => { answer = IMAGE; view.dispatch({ effects: refsResolvedEffect.of() }); } };
}

describe('a pinned open asked for before the resolver has answered', () => {
  test('opens when the answer comes', async () => {
    const page = mount('Intro.\n\n![[a.jpg]]\n');
    expect(toggleEmbedPopover(view, 12)).toBe(false);
    expect(document.querySelector('.moss-popover')).toBeNull();
    page.resolve();
    await new Promise((r) => setTimeout(r));
    expect(document.querySelector('.moss-popover')).not.toBeNull();
  });

  test('is forgotten when the document changes first', async () => {
    const page = mount('Intro.\n\n![[a.jpg]]\n');
    toggleEmbedPopover(view, 12);
    view.dispatch({ changes: { from: 0, insert: 'x' } });
    page.resolve();
    await new Promise((r) => setTimeout(r));
    expect(document.querySelector('.moss-popover')).toBeNull();
  });

  test('a later open of another picture cancels the wait', async () => {
    const doc = 'Intro.\n\n![[a.jpg]]\n\n![[b.jpg]]\n';
    const page = mount(doc, ['b.jpg']);
    toggleEmbedPopover(view, doc.indexOf('![[a.jpg') + 2);
    expect(toggleEmbedPopover(view, doc.indexOf('![[b.jpg') + 2)).toBe(true);
    page.resolve();
    await new Promise((r) => setTimeout(r));
    expect(document.querySelectorAll('.moss-popover')).toHaveLength(1);
    expect(document.querySelector('.moss-popover-title')!.textContent).toBe('b.jpg');
  });
});
