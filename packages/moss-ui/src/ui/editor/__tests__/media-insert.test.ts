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

  test('insertHeroAtCaret quotes image= and selects the Title placeholder', () => {
    const { view, cleanup } = makeView('', 0);
    insertHeroAtCaret(view, ['cover.jpg'], ['![](cover.jpg)']);
    const doc = view.state.doc.toString();
    // ASCII bareword — `renderShortcodeAttrValue` quotes only what the attr
    // grammar cannot read bare.
    expect(doc.startsWith(':::hero {image=cover.jpg}')).toBe(true);
    const sel = view.state.selection.main;
    expect(view.state.doc.sliceString(sel.from, sel.to)).toBe('Title');
    cleanup();
  });

  test('insertHeroAtCaret survives spaces and CJK in the picked filename', () => {
    // The attr grammar's bareword is ASCII-only — unquoted values break on
    // real-world names (macOS screenshots, CJK photos). Quoting is required,
    // and a literal `"` is ESCAPED, not stripped: `read_quoted` in attrs.rs
    // takes any char after a backslash, so the filename round-trips intact.
    const { view, cleanup } = makeView('', 0);
    insertHeroAtCaret(view, ['Screenshot 2026-07-27 at 09.15.30（山中"来信”）.png'], []);
    const doc = view.state.doc.toString();
    expect(doc.startsWith(':::hero {image="Screenshot 2026-07-27 at 09.15.30（山中\\"来信”）.png"}')).toBe(true);
    cleanup();
  });

  test('insertHeroAtCaret with several picks emits body-line slides', () => {
    // Multi-image hero grammar: consecutive leading media lines are the
    // crossfading slides; videos join as ambient loops.
    const { view, cleanup } = makeView('', 0);
    insertHeroAtCaret(view, ['a.jpg', 'clip 1.mp4', 'b.png'], ['![](a.jpg)', '![](clip%201.mp4)', '![](b.png)']);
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

  test('a hero with one pick fills image= and selects Title', async () => {
    const { view, cleanup } = makeView();
    await pickAndInsert(view, 'hero', { pickMedia: async () => ['assets/cover.jpg'], refFor });
    expect(view.state.doc.toString().startsWith(':::hero {image=cover.jpg}')).toBe(true);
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
