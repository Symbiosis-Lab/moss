import { describe, test, expect, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { buildGalleryInsert, insertHeroAtCaret, mediaEmbeds, pickAndInsert } from '../cm/media-insert';
import { pickedRef } from './mock-data';

function makeView(doc = '', anchor = doc.length) {
  const container = document.createElement('div');
  document.body.appendChild(container);
  const view = new EditorView({ state: EditorState.create({ doc, selection: { anchor } }), parent: container });
  return { view, cleanup: () => { view.destroy(); container.remove(); } };
}

describe('picker-backed builders', () => {
  test('buildGalleryInsert puts one embed line per picked file', () => {
    expect(buildGalleryInsert(['![](a.jpg)', '![](b%202.png)'])).toBe(
      ':::gallery {per-line=3}\n![](a.jpg)\n![](b%202.png)\n:::',
    );
  });

  test('mediaEmbeds writes the engine\'s embed for each picked file', async () => {
    const engine = async (t: string) => pickedRef('', `![](../${t.replaceAll(' ', '%20')})`);
    expect(await mediaEmbeds(['assets/a.jpg', 'assets/b 2.png'], engine))
      .toEqual(['![](../assets/a.jpg)', '![](../assets/b%202.png)']);
  });

  test('mediaEmbeds falls back to a wikilink when the backend gives no destination', async () => {
    expect(await mediaEmbeds(['assets/a.jpg'], async () => null)).toEqual(['![[a.jpg]]']);
  });

  test('insertHeroAtCaret opens the body with the picture embed and selects the Title placeholder', () => {
    const { view, cleanup } = makeView('', 0);
    insertHeroAtCaret(view, ['![](cover.jpg)']);
    expect(view.state.doc.toString()).toBe(':::hero\n![](cover.jpg)\n# Title\nSubtitle\n:::');
    const sel = view.state.selection.main;
    expect(view.state.doc.sliceString(sel.from, sel.to)).toBe('Title');
    cleanup();
  });

  test('insertHeroAtCaret writes a picked name with spaces and CJK as the engine embed, never an attribute', () => {
    const { view, cleanup } = makeView('', 0);
    insertHeroAtCaret(view, ['![](Screenshot%202026-07-27%20%E5%B1%B1.png)']);
    expect(view.state.doc.toString().startsWith(':::hero\n![](Screenshot%202026-07-27%20%E5%B1%B1.png)\n# Title')).toBe(true);
    expect(view.state.doc.toString()).not.toContain('image=');
    cleanup();
  });

  test('insertHeroAtCaret with several picks emits body-line slides', () => {
    // Multi-image hero grammar: consecutive leading media lines are the
    // crossfading slides; videos join as ambient loops.
    const { view, cleanup } = makeView('', 0);
    insertHeroAtCaret(view, ['![](a.jpg)', '![](clip%201.mp4)', '![](b.png)']);
    const doc = view.state.doc.toString();
    expect(doc.startsWith(':::hero\n![](a.jpg)\n![](clip%201.mp4)\n![](b.png)\n# Title')).toBe(true);
    const sel = view.state.selection.main;
    expect(view.state.doc.sliceString(sel.from, sel.to)).toBe('Title');
    cleanup();
  });
});

describe('pickAndInsert', () => {
  // The engine's answer (asset_ref_for_path) for a page in `posts/`.
  const refFor = async (t: string) => {
    const insert = encodeURI(t.startsWith('posts/') ? t.slice(6) : `../${t}`);
    return pickedRef(insert, `![](${insert})`);
  };

  test('a picture is written in the standard form and the host is told after', async () => {
    const { view, cleanup } = makeView();
    const afterMediaInsert = vi.fn();
    await pickAndInsert(view, 'media', { pickMedia: async () => ['posts/photo.jpg'], refFor, afterMediaInsert });
    expect(view.state.doc.toString()).toBe('![](photo.jpg)');
    expect(afterMediaInsert).toHaveBeenCalledTimes(1);
    cleanup();
  });

  test('a pick in another folder takes the destination the engine gives', async () => {
    const { view, cleanup } = makeView();
    await pickAndInsert(view, 'media', { pickMedia: async () => ['assets/clips/intro.mp4'], refFor });
    expect(view.state.doc.toString()).toBe('![](../assets/clips/intro.mp4)');
    cleanup();
  });

  test('a cancelled picker inserts nothing', async () => {
    const { view, cleanup } = makeView();
    const afterMediaInsert = vi.fn();
    await pickAndInsert(view, 'media', { pickMedia: async () => null, afterMediaInsert });
    expect(view.state.doc.toString()).toBe('');
    expect(afterMediaInsert).not.toHaveBeenCalled();
    cleanup();
  });

  test('a gallery takes every picked file, a parenthesised name escaped', async () => {
    const { view, cleanup } = makeView();
    await pickAndInsert(view, 'gallery', { pickMedia: async () => ['posts/photo (1).jpg', 'assets/b.png'], refFor });
    expect(view.state.doc.toString()).toBe(':::gallery {per-line=3}\n![](photo%20(1).jpg)\n![](../assets/b.png)\n:::');
    cleanup();
  });

  test('a hero with one pick writes its embed first in the body and selects Title', async () => {
    const { view, cleanup } = makeView();
    await pickAndInsert(view, 'hero', { pickMedia: async () => ['assets/cover.jpg'], refFor });
    expect(view.state.doc.toString().startsWith(':::hero\n![](../assets/cover.jpg)\n# Title')).toBe(true);
    const sel = view.state.selection.main;
    expect(view.state.doc.sliceString(sel.from, sel.to)).toBe('Title');
    cleanup();
  });

  test('a hero with several picks writes standard-form slides', async () => {
    const { view, cleanup } = makeView();
    await pickAndInsert(view, 'hero', { pickMedia: async () => ['posts/a.jpg', 'assets/b.png'], refFor });
    expect(view.state.doc.toString().startsWith(':::hero\n![](a.jpg)\n![](../assets/b.png)\n# Title')).toBe(true);
    cleanup();
  });
});
