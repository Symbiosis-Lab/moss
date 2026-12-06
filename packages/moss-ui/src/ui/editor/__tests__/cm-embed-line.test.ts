import { describe, test, expect, afterEach, beforeAll, vi } from 'vitest';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView, type DecorationSet } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { history, undo, cursorCharRight, cursorCharLeft } from '@codemirror/commands';
import { moveBlock } from '../cm-format-keys';
import { forceParsing } from '@codemirror/language';
import type { EditorReferenceResolution } from '@symbiosis-lab/moss-ui';
import type { ReferenceCacheRead } from '@symbiosis-lab/moss-syntax/cm6';
import { MARKDOWN_EXTENSIONS } from '../cm-editor';
import { formatKeysExtension, lineIndicatorExtension } from '../cm-format-keys';
import { buildMarkdownStyleDecorations, markdownStyleExtension } from '../cm-markdown-style';
import { blockEmbedsExtension, type ResolveEmbedFn } from '../cm-block-embeds';
import { ImageBlockWidget } from '../cm-block-embed-widgets';
import { hangsOnLine } from '../cm-hangs';
import { linkNavExtension } from '../cm-link-nav';

// jsdom paints nothing: every line is given a 10px row so gaps have places.
beforeAll(() => {
  const emptyRect = { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) } as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => emptyRect;
});

let view: EditorView;
afterEach(() => { view?.destroy(); document.body.innerHTML = ''; vi.restoreAllMocks(); });

const KINDS: Record<string, string> = {
  'Annals': 'transclusion',
  'annals/': 'folder-listing',
  '/annals/': 'folder-listing',
  'paper.pdf': 'pdf',
  'clip.mp4': 'video',
  'data.ipynb': 'notebook',
  'data.csv': 'table',
  'page.html': 'iframe',
  'app/': 'folder-index-iframe',
  'model.glb': 'model',
  'https://example.com/x': 'external',
};
const resolveEmbed: ResolveEmbedFn = (target) => (KINDS[target] ? { kind: KINDS[target] as 'pdf', src: KINDS[target] === 'video' ? 'moss-source://localhost/clip.mp4' : undefined } : undefined);
const resolveImage = (target: string) => (target === 'pic.png' ? { url: 'pic.png', width: 400, height: 300 } : undefined);

function mount(src: string, extra: EditorState['facet'] extends never ? never : unknown[] = []): void {
  const parent = document.createElement('div');
  document.body.appendChild(parent);
  view = new EditorView({
    parent,
    state: EditorState.create({
      doc: src,
      extensions: [
        markdown({ extensions: MARKDOWN_EXTENSIONS }), history(), formatKeysExtension(), lineIndicatorExtension(), markdownStyleExtension(),
        blockEmbedsExtension({ resolveEmbed, resolveImage }),
        ...(extra as []),
      ],
    }),
  });
  forceParsing(view, src.length, 1e9);
  view.coordsAtPos = (pos) => ({ left: 0, right: 0, top: row(pos) - 10, bottom: row(pos) }) as DOMRect;
}
const row = (pos: number) => view.state.doc.lineAt(pos).number * 10;
const doc = (): string => view.state.doc.toString();

/** The block widgets every StateField gives the view. */
function blockWidgets(): unknown[] {
  const out: unknown[] = [];
  for (const provided of view.state.facet(EditorView.decorations)) {
    if (typeof provided === 'function') continue;
    for (const it = (provided as DecorationSet).iter(); it.value; it.next()) {
      const spec = it.value.spec as { block?: boolean; widget?: unknown };
      if (spec.block === true && spec.widget != null) out.push(spec.widget);
    }
  }
  return out;
}

describe('a page, folder, notebook, table, pdf, html, app, 3d or external embed is one line of text', () => {
  test.each([
    ['a page', '![[Annals]]\nafter'],
    ['a folder', '![[annals/|style:list,limit:12]]\nafter'],
    ['a folder as a markdown image', '![](annals/)\nafter'],
    ['a notebook', '![[data.ipynb]]\nafter'],
    ['a table', '![[data.csv]]\nafter'],
    ['a pdf', '![[paper.pdf]]\nafter'],
    ['an html file', '![[page.html]]\nafter'],
    ['an app folder', '![[app/]]\nafter'],
    ['a 3d model', '![[model.glb]]\nafter'],
    ['an external link', '![[https://example.com/x]]\nafter'],
  ])('%s has no widget under it, and the editor has the document\'s lines', (_n, src) => {
    mount(src);
    expect(blockWidgets()).toHaveLength(0);
    expect(view.dom.querySelectorAll('.cm-line')).toHaveLength(view.state.doc.lines);
    expect(view.dom.querySelector('.cm-lp-image-row')).toBeNull();
  });

  test('a video with a resolved source still has its player', () => {
    mount('![[clip.mp4]]\nafter');
    expect(blockWidgets()).toHaveLength(1);
  });

  test('a picture still has its thumbnail', () => {
    mount('![[pic.png]]\nafter');
    const widgets = blockWidgets();
    expect(widgets).toHaveLength(1);
    expect(widgets[0]).toBeInstanceOf(ImageBlockWidget);
    expect((widgets[0] as ImageBlockWidget).toDOM(view).querySelector('img.cm-lp-image')).toBeTruthy();
  });
});

describe('the caret on an embed line', () => {
  test('walks its characters one at a time, as on any text line, and on to the next line', () => {
    const src = '![[Annals|x]]\nafter';
    mount(src);
    view.dispatch({ selection: { anchor: 1 } }); // right of the hung `!`: the line's text start
    const stops = [view.state.selection.main.head];
    for (let i = 0; i < src.indexOf('\n'); i++) { cursorCharRight(view); stops.push(view.state.selection.main.head); }
    expect(stops).toEqual(Array.from({ length: src.indexOf('\n') + 1 }, (_, i) => i + 1));
    cursorCharLeft(view);
    expect(view.state.selection.main.head).toBe(src.indexOf('\n') - 1 + 1);
  });
});

describe('the line is styled as text', () => {
  const classesOf = (src: string) => {
    mount(src);
    const set = buildMarkdownStyleDecorations(view.state, [{ from: 0, to: src.length }]);
    const out: [string | undefined, string][] = [];
    for (const it = set.iter(); it.value; it.next()) out.push([(it.value.spec as { class?: string }).class, src.slice(it.from, it.to)]);
    return out;
  };

  test('brackets and `|options` are muted syntax, the target is the link colour', () => {
    const marks = classesOf('![[annals/|style:list,limit:12]]');
    expect(marks).toContainEqual(['cm-lp-delim', '![[']);
    expect(marks).toContainEqual(['cm-lp-link-dest', 'annals/']);
    expect(marks).toContainEqual(['cm-lp-delim', '|style:list,limit:12']);
    expect(marks).toContainEqual(['cm-lp-delim', ']]']);
  });
});

describe('the `!` hangs in the margin column', () => {
  const hangs = (needle: string) => hangsOnLine(view.state, doc().indexOf(needle)).map((h) => [h.kind, doc().slice(h.from, h.to)]);

  test('an embed alone on its line hangs its `!`, as the grip', () => {
    mount('text\n\n![[Annals]]');
    expect(hangs('![[')).toEqual([['embed', '!']]);
    const grip = view.dom.querySelector('.cm-line.cm-hung .cm-hang[data-grip]');
    expect(grip?.textContent).toBe('!');
    expect(grip?.hasAttribute('data-indicator')).toBe(false); // no line-type menu
  });

  test.each([
    ['a link around it', '[![[Annals]]](/x/)'],
    ['a list item', '- ![[Annals]]'],
    ['a quote', '> ![[Annals]]'],
    ['text before it', 'see ![[Annals]]'],
  ])('%s: nothing hangs', (_n, src) => {
    mount(src);
    expect(view.dom.querySelector('.cm-hang[data-grip]')).toBeNull();
  });
});

describe('dragging the `!`', () => {
  const pointer = (target: Element, type: string, y = 0) =>
    target.dispatchEvent(Object.assign(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: 0, clientY: y }), { isPrimary: true, pointerId: 1 }));
  /** Press the `n`th grip, travel past the threshold, release at `releaseY`. */
  function drag(n: number, releaseY: number): void {
    pointer(view.dom.querySelectorAll('.cm-hang[data-grip]')[n], 'pointerdown', 0);
    pointer(view.dom, 'pointermove', 20);
    pointer(view.dom, 'pointermove', releaseY);
    pointer(view.dom, 'pointerup', releaseY);
  }

  test('moves the line among the lines of its list, and one undo puts it back', () => {
    const src = '![[Annals]]\n![[annals/]]\n![[paper.pdf]]';
    mount(src);
    drag(0, 95);
    expect(doc()).toBe('![[annals/]]\n![[paper.pdf]]\n![[Annals]]');
    undo(view);
    expect(doc()).toBe(src);
  });

  test('moves a lone embed line past the blocks of its section', () => {
    mount('![[Annals]]\n\ntext\n\nmore');
    drag(0, 85);
    expect(doc()).toBe('text\n\nmore\n\n![[Annals]]');
  });
});

describe('an embed line leaves its paragraph as a block of its own', () => {
  const pointer = (target: Element, type: string, y = 0) =>
    target.dispatchEvent(Object.assign(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX: 0, clientY: y }), { isPrimary: true, pointerId: 1 }));
  function drag(n: number, releaseY: number): void {
    pointer(view.dom.querySelectorAll('.cm-hang[data-grip]')[n], 'pointerdown', 0);
    pointer(view.dom, 'pointermove', 20);
    pointer(view.dom, 'pointermove', releaseY);
    pointer(view.dom, 'pointerup', releaseY);
  }
  const caretOn = (text: string) => view.dispatch({ selection: { anchor: doc().indexOf(text) + 3 } });

  test('Alt-down from its last line puts it after the next block, a blank line on each side', () => {
    const src = '![[Annals]]\n![[annals/]]\n\nafter';
    mount(src);
    caretOn('![[annals/]]');
    moveBlock(view, 1);
    expect(doc()).toBe('![[Annals]]\n\nafter\n\n![[annals/]]');
    undo(view);
    expect(doc()).toBe(src);
  });

  test('Alt-up from its first line puts it before the previous block', () => {
    mount('before\n\n![[Annals]]\n![[annals/]]');
    caretOn('![[Annals]]');
    moveBlock(view, -1);
    expect(doc()).toBe('![[Annals]]\n\nbefore\n\n![[annals/]]');
  });

  test('dragging the ! past the paragraph does the same, one undo putting it back', () => {
    const src = '![[Annals]]\n![[annals/]]\n\nafter';
    mount(src);
    drag(1, 95);
    expect(doc()).toBe('![[Annals]]\n\nafter\n\n![[annals/]]');
    undo(view);
    expect(doc()).toBe(src);
  });

  test('the caret follows the line, so a second press moves it on', () => {
    mount('![[Annals]]\n![[annals/]]\n\nafter\n\nlast');
    caretOn('![[annals/]]');
    moveBlock(view, 1);
    expect(view.state.doc.lineAt(view.state.selection.main.head).text).toBe('![[annals/]]');
    moveBlock(view, 1);
    expect(doc()).toBe('![[Annals]]\n\nafter\n\nlast\n\n![[annals/]]');
    moveBlock(view, -1);
    expect(doc()).toBe('![[Annals]]\n\nafter\n\n![[annals/]]\n\nlast');
  });

  test('a selection across two paragraphs moves nothing and throws nothing', () => {
    const src = '![[Annals]]\n![[annals/]]\n\n![[Annals]]\n![[annals/]]\n\nafter';
    mount(src);
    view.dispatch({ selection: { anchor: src.indexOf('![[annals/]]') + 3, head: src.lastIndexOf('![[Annals]]') + 5 } });
    expect(() => { moveBlock(view, -1); moveBlock(view, 1); }).not.toThrow();
    expect(doc()).toBe(src);
  });

  test('a selection of several lines does not leave its paragraph', () => {
    const src = '![[Annals]]\n![[annals/]]\n![[paper.pdf]]\n\nafter';
    mount(src);
    view.dispatch({ selection: { anchor: src.indexOf('![[annals/]]') + 3, head: src.indexOf('![[paper.pdf]]') + 3 } });
    moveBlock(view, 1);
    expect(doc()).toBe(src);
  });

  test('inside its paragraph a line still only swaps with its neighbour', () => {
    mount('![[Annals]]\n![[annals/]]\n\nafter');
    caretOn('![[Annals]]');
    moveBlock(view, 1);
    expect(doc()).toBe('![[annals/]]\n![[Annals]]\n\nafter');
  });
});

describe('Cmd-click on the embed', () => {
  test('opens the original', () => {
    const src = '![[/annals/|style:list]]';
    const env = { target: '/annals/', is_embed: true, kind: { kind: 'folder-listing' }, resolved: null, url: null, anchor: null, resolved_path: '/project/annals/index.md', message: null, candidates: [], folder: null } as unknown as EditorReferenceResolution;
    const cache: ReferenceCacheRead = { get: (text, isEmbed) => (text === '/annals/' && isEmbed ? env : undefined) };
    mount(src, [linkNavExtension(cache)]);
    const opened: string[] = [];
    const onOpen = ((e: CustomEvent) => { opened.push(e.detail.filePath); }) as unknown as EventListener;
    document.addEventListener('editor:file-selected', onOpen);
    delete (view as { coordsAtPos?: unknown }).coordsAtPos; // the pointer's character is read from real geometry
    view.posAtCoords = () => src.indexOf('annals') + 2;
    view.contentDOM.dispatchEvent(new MouseEvent('mousedown', { metaKey: true, bubbles: true }));
    document.removeEventListener('editor:file-selected', onOpen);
    expect(opened).toEqual(['/project/annals/index.md']);
  });
});
