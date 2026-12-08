import { describe, test, expect, vi } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { markdown } from '@codemirror/lang-markdown';
import { GFM } from '@lezer/markdown';
import { ensureSyntaxTree } from '@codemirror/language';
import { wikilinkConfig, footnoteConfig, mathConfig, shortcodeBlockConfig } from '@symbiosis-lab/moss-syntax';
import { criticmarkupExtension } from '@symbiosis-lab/moss-syntax/cm6';
import { commentExtension } from '../cm-comment';
import {
  blockEmbedsExtension,
  embedAt,
  type ResolveEmbedFn,
} from '../cm-block-embeds';
import { blockEmbedsIn, blockEmbedOnLine } from '../cm/embed/embed-lines';
import { MediaEmbedBlockWidget, type ResolveImageFn } from '../cm-block-embed-widgets';
import { markdownStyleExtension } from '../cm-markdown-style';
import { refsResolvedEffect } from '../cm-reference-resolver';

describe('a link-wrapped embed alone on its line is one block, its source untouched', () => {
  // `[![[x.jpg]]](url)` renders as ONE clickable image block — the
  // enclosing `[` … `](url)` must not count as "something else on the line"
  // and demote the embed to an inline picture. Its source line stays as text and
  // the rendered block sits below it.
  test('[![[x]]](url) is a block embed carrying its link unit', () => {
    const state = EditorState.create({
      doc: '[![[report.pdf]]](/reports/)',
      extensions: [markdown({ extensions: [wikilinkConfig] })],
    });
    const b = blockEmbedOnLine(state, 3)!;
    expect(b.from).toBe(1);
    expect(b.to).toBe(16);
    expect(b.unit?.href).toBe('/reports/');
    expect(b.line).toEqual({ from: 0, to: state.doc.length });
  });

  test('[![alt](x.jpg)](url) markdown-link form too', () => {
    const state = EditorState.create({
      doc: '[![cover](cover.png)](/about/)',
      extensions: [markdown()],
    });
    expect(blockEmbedOnLine(state, 3)?.unit?.href).toBe('/about/');
  });
});

describe('embedAt', () => {
  const wiki = [markdown({ extensions: [wikilinkConfig] })];
  test('any position on a block embed line answers, text elsewhere does not', () => {
    const state = EditorState.create({ doc: '![[a.png]]\n\nplain', extensions: wiki });
    expect(embedAt(state, 0)).toMatchObject({ from: 0, to: 10, inline: false });
    expect(embedAt(state, 10)).toMatchObject({ from: 0, to: 10, inline: false });
    expect(embedAt(state, 14)).toBeNull();
  });
  test('an inline embed answers over every one of its own characters, edges included, and only there', () => {
    const state = EditorState.create({ doc: 'see ![[a.png]] here', extensions: wiki });
    for (const pos of [4, 5, 7, 10, 13, 14]) expect(embedAt(state, pos)).toMatchObject({ from: 4, to: 14, inline: true, parts: { targetFrom: 7 } }); // the start of the path, not of the node
    expect(embedAt(state, 1)).toBeNull();
    expect(embedAt(state, 16)).toBeNull();
  });
  test('![alt](x.png) inline: its target starts at its path', () => {
    const state = EditorState.create({ doc: 'see ![a](x.png) here', extensions: [markdown()] });
    expect(embedAt(state, 5)).toMatchObject({ from: 4, to: 15, inline: true, parts: { targetFrom: 9 } });
  });
});

describe('an embed in a line of prose', () => {
  test('draws no widget: its source text is all there is', () => {
    const state = EditorState.create({
      doc: 'see ![[a.png]] here',
      extensions: [markdown({ extensions: [wikilinkConfig] }), blockEmbedsExtension({ resolveImage: () => ({ url: 'moss-source://a.png' }) })],
    });
    const view = new EditorView({ state });
    expect(view.dom.querySelector('.cm-lp-image-row, img')).toBeNull();
    expect(view.dom.textContent).toContain('![[a.png]]');
    view.destroy();
  });
  test('an embed alone on its line is a block embed', () => {
    const state = EditorState.create({ doc: '![[a.png]]', extensions: [markdown({ extensions: [wikilinkConfig] })] });
    expect(blockEmbedsIn(state, 0, 10)).toHaveLength(1);
  });
});

describe('composition', () => {
  // `blockEmbedsExtension` hosts its decorations in a StateField (block decorations
  // forbid a ViewPlugin), which never sees a ViewUpdate, so its composition guard
  // reads the transaction tag CM6 sets on a composition-driven edit.
  test('no block widget appears on a composing transaction', () => {
    const state = EditorState.create({ doc: 'plain', extensions: [markdown({ extensions: [wikilinkConfig] }), blockEmbedsExtension({ resolveImage: () => ({ url: 'x' }) })] });
    const view = new EditorView({ state });
    // would normally draw a picture below its line — tagged as a composition edit.
    view.dispatch({ changes: { from: 0, to: 5, insert: '![[a.png]]' }, userEvent: 'input.type.compose' });
    expect(view.dom.querySelector('.cm-lp-image-row')).toBeNull(); // deferred — old (empty) set just mapped through
    // A later, ordinary (non-composing) doc change lets the field rebuild and catch up.
    view.dispatch({ changes: { from: view.state.doc.length, to: view.state.doc.length, insert: ' ' } });
    expect(view.dom.querySelector('.cm-lp-image-row')).not.toBeNull();
    view.destroy();
  });
});

describe('RULE 1: no decoration hides source text in the markdown editor', () => {
  // Every construct the editor knows, in one document, through the extensions the
  // app composes for them. A replace decoration is a point decoration over a
  // non-empty range; a block widget below a line (a point at one position) is the
  // only rendered addition allowed.
  const corpus = [
    '# Heading', '',
    'A [link](https://x.example/very/long/url) and [[Page]], ![[a.png]] inline, a footnote.[^1]',
    'Also `code`, $x$, **bold**, ~~gone~~ and {==marked==}{>>a note<<} then {>>lone<<} {++add++} {--del--}.', '',
    '- [ ] open', '- [x] done', '', '> quote', '', '![[b.png]]', '', '---', '',
    ':::grid', '![[c.png]]', '+++', '![[d.png]]', ':::', '',
    '```js', 'const a = 1;', '```', '', '$$', 'E = mc^2', '$$', '', '| a | b |', '|---|---|', '| 1 | 2 |', '',
    '[^1]: note',
  ].join('\n');

  test('every decoration the composed extensions produce is a mark, a line class or a block widget below a line', () => {
    const view = new EditorView({
      state: EditorState.create({
        doc: corpus,
        extensions: [
          markdown({ extensions: [GFM, wikilinkConfig, mathConfig, footnoteConfig, shortcodeBlockConfig] }),
          markdownStyleExtension(),
          blockEmbedsExtension({ resolveImage: () => ({ url: 'x' }) }),
          commentExtension(),
          criticmarkupExtension(),
        ],
      }),
    });
    ensureSyntaxTree(view.state, view.state.doc.length, 1e9);
    view.dispatch({ changes: { from: view.state.doc.length, insert: '\n' } }); // let every field rebuild on the full tree
    const replaces: string[] = [];
    let blocks = 0;
    for (const provider of view.state.facet(EditorView.decorations)) {
      const set = typeof provider === 'function' ? provider(view) : provider;
      for (const cur = set.iter(); cur.value; cur.next()) {
        if (cur.value.point && cur.to > cur.from) replaces.push(view.state.sliceDoc(cur.from, cur.to));
        if (cur.value.point && cur.to === cur.from) blocks++;
      }
    }
    expect(replaces).toEqual([]);
    expect(blocks, 'the pictures below their source lines are still drawn').toBeGreaterThan(0);
    view.destroy();
  });
});

/** Every decoration of a live view's FULL set (each extension's contribution): its range, class and whether it carries a widget. */
function flattenViewDecorations(
  view: EditorView,
): { from: number; to: number; cls?: string; widget: boolean }[] {
  const out: { from: number; to: number; cls?: string; widget: boolean }[] = [];
  for (const provider of view.state.facet(EditorView.decorations)) {
    const set = typeof provider === 'function' ? provider(view) : provider;
    const cur = set.iter();
    while (cur.value) {
      const spec = cur.value.spec as { class?: string; widget?: unknown };
      out.push({ from: cur.from, to: cur.to, cls: spec.class, widget: spec.widget != null });
      cur.next();
    }
  }
  return out;
}

describe('block embed widget: below the source line, replacing nothing', () => {
  const imageView = (doc: string) => new EditorView({
    state: EditorState.create({
      doc,
      extensions: [markdown({ extensions: [wikilinkConfig] }), blockEmbedsExtension({ resolveImage: () => ({ url: 'x' }) })],
    }),
  });

  test('an image alone on its line keeps its source line as text and draws the picture after it', () => {
    const doc = '![[a.png]]\nnext';
    const view = imageView(doc);
    const flat = flattenViewDecorations(view);
    const block = flat.find((d) => d.widget);
    expect(block).toMatchObject({ from: 10, to: 10 }); // zero-width at the line end
    expect(flat.some((d) => d.widget && d.to > d.from)).toBe(false); // no replace over any source character
    expect(view.dom.querySelector('.cm-lp-image-block')).not.toBeNull();
    // The source line is on screen, characters intact.
    expect(view.dom.querySelector('.cm-line')!.textContent).toBe('![[a.png]]');
    // Order in the DOM: the line, then its picture, then the next line.
    const kids = [...view.contentDOM.children].map((c) => c.className.includes('cm-lp-image-row') ? 'row' : c.textContent);
    expect(kids).toEqual(['![[a.png]]', 'row', 'next']);
    view.destroy();
  });
  test('an unresolved image draws nothing below; its source line is all there is', () => {
    const view = new EditorView({
      state: EditorState.create({ doc: '![[a.png]]', extensions: [markdown({ extensions: [wikilinkConfig] }), blockEmbedsExtension({})] }),
    });
    expect(view.dom.querySelector('.cm-lp-image-row')).toBeNull();
    expect(view.dom.querySelector('.cm-line')!.textContent).toBe('![[a.png]]');
    view.destroy();
  });
  test('a rule --- draws no widget at all', () => {
    const state = EditorState.create({ doc: '---', extensions: [markdown(), blockEmbedsExtension({})] });
    const view = new EditorView({ state });
    expect(view.dom.querySelector('hr')).toBeNull();
    expect(flattenViewDecorations(view).filter((d) => d.widget)).toEqual([]);
    view.destroy();
  });
});

// ── MediaEmbedBlockWidget: the native player of a resolved video or audio file ──
// Constructed directly, `.toDOM()` asserted on in jsdom.

function mediaWidget(over: Partial<{
  kind: 'video' | 'audio';
  target: string;
  intraLineOffset: number;
  onSetWidth: (from: number, to: number, w: string | null) => void;
  width: string;
  src: string;
}> = {}) {
  return new MediaEmbedBlockWidget({
    kind: over.kind ?? 'video',
    target: over.target ?? 'clip.mp4',
    intraLineOffset: over.intraLineOffset ?? 0,
    onSetWidth: over.onSetWidth ?? (() => {}),
    width: over.width,
    src: over.src ?? 'moss-source://localhost/clip.mp4',
  });
}

describe('MediaEmbedBlockWidget structure', () => {
  test('the player sits directly in the .cm-lp-image-row inset wrapper', () => {
    const dom = mediaWidget().toDOM();
    expect(dom.classList.contains('cm-lp-image-row')).toBe(true);
    expect(dom.querySelector(':scope > .cm-media-embed-player > video[controls]')).toBeTruthy();
  });

  test('an audio file gets an audio element', () => {
    expect(mediaWidget({ kind: 'audio' }).toDOM().querySelector('audio[controls]')).toBeTruthy();
  });
});

describe('MediaEmbedBlockWidget — resize handle', () => {
  test('the player has a .cm-lp-image-handle (reused image CSS)', () => {
    const dom = mediaWidget().toDOM();
    const handle = dom.querySelector('.cm-lp-image-handle');
    expect(handle).toBeTruthy();
    expect(handle!.querySelector('svg')).toBeTruthy();
    expect(handle!.getAttribute('aria-label')).toBe('Resize embed');
  });

  test('drag commits a percent width with coords resolved at gesture time', () => {
    // Commit coords come from the live syntax tree at gesture time (see
    // cm-image-resize-gesture-pos.test.ts for the stale-position regression).
    const embed = '![[demo.mp4]]';
    const state = EditorState.create({
      doc: embed,
      extensions: [markdown({ extensions: [wikilinkConfig] })],
    });
    const fakeView = {
      state,
      posAtDOM: () => state.doc.line(1).to,
      requestMeasure: () => {},
    } as any;
    const onSetWidth = vi.fn();
    const dom = mediaWidget({ onSetWidth }).toDOM(fakeView);
    const player = dom.querySelector('.cm-media-embed-player') as HTMLElement;
    // content basis 600px; drag the handle right by 60px from a 300px start.
    (dom as any).getBoundingClientRect = () => mediaRect(600);
    player.getBoundingClientRect = () => mediaRect(300);
    const handle = dom.querySelector('.cm-lp-image-handle') as HTMLElement;
    handle.dispatchEvent(new MouseEvent('pointerdown', { clientX: 0, bubbles: true, cancelable: true }));
    window.dispatchEvent(new MouseEvent('pointermove', { clientX: 60 }));
    window.dispatchEvent(new MouseEvent('pointerup', { clientX: 60 }));
    // (300 + 60) / 600 = 60%
    expect(onSetWidth).toHaveBeenCalledWith(0, embed.length, '60%');
  });
});

describe('MediaEmbedBlockWidget — width', () => {
  test('explicit width applies to the player', () => {
    const player = mediaWidget({ width: '55%' }).toDOM()
      .querySelector('.cm-media-embed-player') as HTMLElement;
    expect(player.style.width).toBe('55%');
  });

  test('no explicit width leaves inline width unset', () => {
    const player = mediaWidget().toDOM().querySelector('.cm-media-embed-player') as HTMLElement;
    expect(player.style.width).toBe('');
  });
});

describe('MediaEmbedBlockWidget — eq()', () => {
  test('width difference makes widgets unequal (resize repaints)', () => {
    expect(mediaWidget({ width: '50%' }).eq(mediaWidget({ width: '60%' }))).toBe(false);
  });

  test('kind / target differences flip eq()', () => {
    const base = mediaWidget();
    expect(base.eq(mediaWidget({ kind: 'audio' }))).toBe(false);
    expect(base.eq(mediaWidget({ target: 'other.mp4' }))).toBe(false);
  });

  test('identical config is equal', () => {
    expect(mediaWidget().eq(mediaWidget())).toBe(true);
  });
});

function mediaRect(width: number): DOMRect {
  return { width, height: 40, left: 0, top: 0, right: width, bottom: 40, x: 0, y: 0, toJSON() {} } as DOMRect;
}

describe('the picture below an embed line is wired to the editor callbacks', () => {
  // The widget's own behaviour is tested in cm-image-block.test.ts against a
  // hand-built widget; these go through the decoration builder, so a dropped
  // option in `blockEmbedDecoration` would show.
  function mount(doc: string, opts: Parameters<typeof blockEmbedsExtension>[0]) {
    const state = EditorState.create({
      doc,
      extensions: [markdown({ extensions: [wikilinkConfig] }), blockEmbedsExtension({ resolveImage: () => ({ url: 'x.png', width: 40, height: 30 }), ...opts })],
    });
    return new EditorView({ state, parent: document.body });
  }

  test('the resize handle commits through onSetWidth, with the embed\'s own range', () => {
    const onSetWidth = vi.fn();
    const doc = '![a](p.png)';
    const view = mount(doc, { onSetWidth });
    const handle = view.dom.querySelector('.cm-lp-image-block .cm-lp-image-handle') as HTMLElement;
    expect(handle).not.toBeNull();
    const cycle = () => {
      handle.dispatchEvent(new MouseEvent('pointerdown', { clientX: 5, bubbles: true, cancelable: true }));
      window.dispatchEvent(new MouseEvent('pointerup', { clientX: 5 }));
    };
    cycle(); cycle(); // a double-click resets the width
    expect(onSetWidth).toHaveBeenCalledWith(0, doc.length, null);
    view.destroy();
  });

  test('no onSetWidth, no handle', () => {
    const view = mount('![a](p.png)', {});
    expect(view.dom.querySelector('.cm-lp-image-block')).not.toBeNull();
    expect(view.dom.querySelector('.cm-lp-image-handle')).toBeNull();
    view.destroy();
  });

  test('Cmd+click on a linked picture follows its link; an unlinked picture follows nothing', () => {
    const navigateLink = vi.fn();
    const linked = mount('[![a](p.png)](/u/)', { navigateLink, canFollowLink: () => true });
    const block = linked.dom.querySelector('.cm-lp-image-block') as HTMLElement;
    block.dispatchEvent(new MouseEvent('click', { bubbles: true, metaKey: true }));
    expect(navigateLink).toHaveBeenCalledWith('/u/');
    linked.destroy();

    const plain = mount('![a](p.png)', { navigateLink, canFollowLink: () => true });
    expect(plain.dom.querySelector('.cm-link-clickable')).toBeNull();
    navigateLink.mockClear();
    plain.dom.querySelector('.cm-lp-image-block')!.dispatchEvent(new MouseEvent('click', { bubbles: true, metaKey: true }));
    expect(navigateLink).not.toHaveBeenCalled();
    plain.destroy();
  });

  test('a link the app cannot follow leaves the picture a plain one', () => {
    const view = mount('[![a](p.png)](/gone/)', { navigateLink: vi.fn(), canFollowLink: () => false });
    expect(view.dom.querySelector('.cm-link-clickable')).toBeNull();
    view.destroy();
  });
});
