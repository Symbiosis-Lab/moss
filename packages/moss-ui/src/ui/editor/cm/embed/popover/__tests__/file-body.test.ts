import { describe, test, expect, afterEach } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { embedPopoverExtension, openEmbedPopover } from '../embed-popover';
import { refsResolvedEffect } from '../../../../cm-reference-resolver';
import { __resetAssetBustForTests, bumpAssetBust } from '../../../../asset-bust';

// Every revalidation answers each reference with new, equal envelopes.
const answer = (name: string, mime: string, kind: string) => ({ kind: { kind }, resolved: { absolute_path: `/v/${name}`, request_url: `/${name}`, mime_type: mime, size_bytes: 10, width: 4, height: 3 } });
let view: EditorView;
afterEach(() => { __resetAssetBustForTests(); view?.destroy(); document.body.innerHTML = ''; });

for (const [what, embed, tag, mime, kind] of [
  ['a player in the file body', '![[clip.mp4]]', 'video', 'video/mp4', 'video'],
  ['a picture in its width box', '![[logo.png]]', 'img', 'image/png', 'image'],
] as const) {
  describe(what, () => {
    const name = embed.slice(3, -2);
    function open(): HTMLElement {
      const doc = `Intro.\n\n${embed}\n`;
      view = new EditorView({
        state: EditorState.create({ doc, extensions: [markdown({ extensions: [wikilinkConfig] }), embedPopoverExtension({ resolved: { get: () => answer(name, mime, kind) as never }, open: () => {}, setWidth: () => {} })] }),
        parent: document.body,
      });
      forceParsing(view, doc.length, 5000);
      expect(openEmbedPopover(view, doc.indexOf('!['), 'pinned')).toBe(true);
      return document.querySelector<HTMLElement>(`.moss-popover ${tag}`)!;
    }
    const resolvedAgain = () => view.dispatch({ effects: refsResolvedEffect.of() });

    test('is the same element after an equal revalidation', () => {
      const first = open();
      expect(first).not.toBeNull();
      resolvedAgain();
      expect(document.querySelector(`.moss-popover ${tag}`)).toBe(first);
    });

    test('is a new element after its own file is bumped', () => {
      const first = open();
      bumpAssetBust(`/${name}`);
      resolvedAgain();
      const next = document.querySelector(`.moss-popover ${tag}`);
      expect(next).not.toBe(first);
      expect(next!.getAttribute('src')).toMatch(/\?_t=\d+$/);
    });
  });
}
