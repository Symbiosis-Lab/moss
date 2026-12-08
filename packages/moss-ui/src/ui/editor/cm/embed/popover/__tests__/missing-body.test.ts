import { describe, test, expect, afterEach, vi } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { embedPopoverExtension, openEmbedPopover, type EmbedPopoverDeps } from '../embed-popover';
import { problemsExtension } from '../../../../cm-problems';
import { pickAssetRef } from '../../../../asset-picker/browse-button';

vi.mock('../../../../asset-picker/browse-button', () => ({ pickAssetRef: vi.fn(async () => ({ insert: 'found.png' })) }));

const DOC = 'Intro.\n\n![[gone.png|60%]]\n\nAfter.\n';
const notFound = { target: 'gone.png', is_embed: true, kind: { kind: 'not-found' }, resolved: null, url: null, anchor: null, resolved_path: null, message: null, candidates: [] };
const cache = { get: (text: string, isEmbed: boolean) => (text === 'gone.png' && isEmbed ? notFound : undefined) } as never;

let view: EditorView;
afterEach(() => { view?.destroy(); document.body.innerHTML = ''; });

function open(pick: EmbedPopoverDeps['pick']) {
  view = new EditorView({
    state: EditorState.create({
      doc: DOC,
      extensions: [
        markdown({ extensions: [wikilinkConfig] }),
        problemsExtension({ resolvedCache: cache, projectRoot: () => '/site' }),
        embedPopoverExtension({ resolved: cache, open: () => {}, setWidth: () => {}, pick }),
      ],
    }),
    parent: document.body,
  });
  forceParsing(view, DOC.length, 5000);
  return openEmbedPopover(view, DOC.indexOf('![['), 'pinned');
}
const pop = () => document.querySelector<HTMLElement>('.moss-popover');
const buttons = () => [...document.querySelectorAll<HTMLButtonElement>('.moss-popover-missing button')];

describe('the popover of a picture that is not there', () => {
  test('says what was looked for and offers Choose a file… and Remove, with nothing to open', () => {
    expect(open({ pagePath: () => 'index.md', projectRoot: () => '/site' })).toBe(true);
    expect(pop()?.querySelector('.moss-popover-kind')?.textContent).toBe('Not found');
    expect(pop()?.querySelector('.moss-popover-missing p')?.textContent).toContain('gone.png');
    expect(pop()?.querySelector('.moss-popover-open')).toBeNull();
    expect(buttons().map((b) => b.textContent)).toEqual(['Choose a file…', 'Remove']);
  });

  test('Remove takes the line away', () => {
    open({ pagePath: () => 'index.md', projectRoot: () => '/site' });
    buttons()[1].click();
    expect(view.state.doc.toString()).not.toContain('gone.png');
    expect(pop()).toBeNull();
  });

  test('Choose a file… writes the chosen file in its place and keeps the options', async () => {
    open({ pagePath: () => 'index.md', projectRoot: () => '/site' });
    buttons()[0].click();
    await vi.waitFor(() => expect(view.state.doc.toString()).toContain('![[found.png|60%]]'));
    expect(pickAssetRef).toHaveBeenCalledOnce();
  });

  test('where there is no picker, Remove is the way out', () => {
    open(undefined);
    expect(buttons().map((b) => b.textContent)).toEqual(['Remove']);
  });
});
