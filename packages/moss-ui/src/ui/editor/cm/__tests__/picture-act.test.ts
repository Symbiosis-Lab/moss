import { afterEach, describe, expect, test, vi } from 'vitest';
import { markdown } from '@codemirror/lang-markdown';
import { forceParsing } from '@codemirror/language';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { embedPopoverExtension } from '../embed/popover/embed-popover';
import { closePopover } from '../embed/popover/popover-shell';
import { pictureActExtension } from '../picture-act';
import { refsResolvedEffect } from '../../cm-reference-resolver';
import { MARKDOWN_EXTENSIONS } from '../source-extensions';
import { EDITOR_PICTURE_ACT, type PictureAct } from '../../session/editor-position';

const handlers = new Map<string, (payload: unknown) => void>();
const host = {
  emit: () => {},
  on: <T,>(name: string, handler: (payload: T) => void) => {
    handlers.set(name, (p) => handler(p as T));
    return () => { handlers.delete(name); };
  },
};
const IMAGE_ENVELOPE = { kind: { kind: 'image' }, resolved: { absolute_path: '/site/a.png', request_url: '/a.png', mime_type: 'image/png', width: 2000, height: 1000, size_bytes: 1 } };

let view: EditorView | null = null;
afterEach(() => { view?.destroy(); view = null; document.body.innerHTML = ''; handlers.clear(); });

function open(doc: string, resolved: (text: string) => unknown = () => IMAGE_ENVELOPE) {
  const replace = vi.fn(async () => {});
  const reveal = vi.fn();
  view = new EditorView({
    state: EditorState.create({ doc, extensions: [markdown({ extensions: MARKDOWN_EXTENSIONS }),
      embedPopoverExtension({ resolved: { get: (text) => resolved(text) as never }, open: () => {}, setWidth: () => {}, picture: { pictures: async () => [], frames: async () => [] } }),
      pictureActExtension({ host, replace, reveal })] }),
    parent: document.body,
  });
  forceParsing(view, doc.length, 10_000);
  /** A menu row: the caret goes to the line, then the act follows. */
  const row = (line: number, act: PictureAct, picture = 0) => {
    view!.dispatch({ selection: { anchor: view!.state.doc.line(line).from } });
    handlers.get(EDITOR_PICTURE_ACT)!({ line, act, picture });
  };
  const selected = () => view!.state.sliceDoc(view!.state.selection.main.from, view!.state.selection.main.to);
  return { view, replace, reveal, row, selected };
}

describe('a picture row in the editor', () => {
  test('acts on the picture clicked of two on a line, and on none when the line no longer has it', () => {
    const { replace, reveal, row } = open('Intro\n\n![First](a.png) ![Second](b.png)\n\nWords.');
    row(3, 'replace', 1);
    expect(replace).toHaveBeenCalledTimes(1);
    expect((replace.mock.calls[0] as unknown[])[1]).toMatchObject({ target: 'b.png' });
    row(3, 'reveal', 0);
    expect(reveal).toHaveBeenLastCalledWith(expect.objectContaining({ target: 'a.png', wiki: false }));
    row(3, 'replace', 2);
    row(5, 'reveal', 0);
    expect(replace).toHaveBeenCalledTimes(1);
    expect(reveal).toHaveBeenCalledTimes(1);
  });

  test("Edit description selects the words a picture is described by, or puts the caret where they go", () => {
    const { row, selected, view } = open('![A room](a.png)\n\n![Dusk|](b.png)\n\n![[c.png|Dawn|cover top]]\n\n![](d.png)\n\n![[e.png]]');
    row(1, 'description');
    expect(selected()).toBe('A room');
    row(3, 'description');
    expect(selected()).toBe('Dusk');
    row(5, 'description');
    expect(selected()).toBe('Dawn');
    row(7, 'description');
    expect(view.state.selection.main.head).toBe(view.state.doc.line(7).from + 2);
    row(9, 'description');
    expect(view.state.doc.line(9).text).toBe('![[e.png|]]');
    expect(view.state.selection.main.head).toBe(view.state.doc.line(9).to - 2);
  });

  test.each([
    ['![[e.png]]', '![[e.png|Dawn]]'],
    ['![[c.png|40%]]', '![[c.png|Dawn|40%]]'],
    ['![[c.png|cover top]]', '![[c.png|Dawn|cover top]]'],
    ['![[c.png|wide|Old]]', '![[c.png|wide|Dawn]]'],
    ['![Dusk|40%](b.png)', '![Dawn|40%](b.png)'],
    ['![40%](b.png)', '![Dawn|40%](b.png)'],
  ])('typing after Edit description on %s keeps the target and the words moss reads', (written, typed) => {
    const { row, view } = open(written);
    row(1, 'description');
    const { from, to } = view.state.selection.main;
    view.dispatch({ changes: { from, to, insert: 'Dawn' } });
    expect(view.state.doc.toString()).toBe(typed);
  });

  test("Frame picture opens the picture's popover on the picture clicked", () => {
    const { row } = open('Intro\n\n![A room|](a.png)\n\nWords.');
    row(3, 'focus');
    expect(document.querySelector('.moss-popover .moss-picture-stage')).not.toBeNull();
  });

  test('Frame picture before the page\'s references are resolved opens the popover once they are, and a change to the page in between drops it', async () => {
    const known = new Set<string>();
    const { row, view } = open('Intro\n\n![A room|](a.png)\n\nWords.', (text) => (known.has(text) ? IMAGE_ENVELOPE : undefined));
    const stage = () => document.querySelector('.moss-popover .moss-picture-stage');
    row(3, 'focus');
    expect(stage()).toBeNull();
    known.add('a.png');
    view.dispatch({ effects: refsResolvedEffect.of() });
    await Promise.resolve();
    expect(stage()).not.toBeNull();

    closePopover(view);
    expect(stage()).toBeNull();
    known.clear();
    row(3, 'focus');
    view.dispatch({ changes: { from: 0, insert: 'x' } });
    known.add('a.png');
    view.dispatch({ effects: refsResolvedEffect.of() });
    await Promise.resolve();
    expect(stage()).toBeNull();
  });
});
