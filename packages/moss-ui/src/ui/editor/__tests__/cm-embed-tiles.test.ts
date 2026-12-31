// The margin tile of an embed alone on its line: what it shows for each kind, that a photograph is only ever asked for as a small built rung and only once its tile is on screen, and that a failed one says so.
import { describe, test, expect, afterEach, beforeAll, vi } from 'vitest';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { forceParsing } from '@codemirror/language';
import { wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { MARKDOWN_EXTENSIONS } from '../cm-editor';
import { markdownStyleExtension } from '../cm-markdown-style';
import { embedTilesExtension, tileFor } from '../cm/embed/embed-tiles';
import { beginPending, commitPending, pendingInsertExtension } from '../cm/pending-insert';
import type { ResolveEmbedFn, ResolveImageFn } from '../cm/embed/embed-lines';

beforeAll(() => {
  const emptyRect = { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) } as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => emptyRect;
});

const SRCSET = '/a.jpg?w=24 24w, /a.jpg?w=320 320w, /a.jpg?w=1280 1280w, /a.jpg?original 4000w';
const photo = (over: Partial<NonNullable<ReturnType<ResolveImageFn>>> = {}): ReturnType<ResolveImageFn> => ({ url: '/a.jpg', srcset: SRCSET, width: 4000, height: 3000, ...over });

describe('what a tile shows', () => {
  test('a photograph asks for the smallest built rung of 48 px or more, never the original', () => {
    expect(tileFor('a.jpg', () => photo(), undefined)).toEqual({ kind: 'picture', thumb: '/a.jpg?w=320' });
  });
  test('a photograph with no rung built yet has no thumbnail, but a small original is its own', () => {
    expect(tileFor('a.jpg', () => photo({ srcset: undefined }), undefined)).toEqual({ kind: 'picture', thumb: undefined });
    expect(tileFor('a.jpg', () => photo({ srcset: undefined, width: 120 }), undefined)).toEqual({ kind: 'picture', thumb: '/a.jpg' });
  });
  test('a picture of up to 1.5 megapixels is its own thumbnail whether or not a rung is built yet, so the tile never swaps', () => {
    const none = { srcset: undefined }, rung = { srcset: '/a.jpg?w=800 800w' };
    for (const [width, height] of [[700, 1000], [600, 400], [900, 1200], [1200, 800]]) {
      expect(tileFor('a.jpg', () => photo({ ...none, width, height }), undefined).thumb, `${width}x${height}`).toBe('/a.jpg');
      expect(tileFor('a.jpg', () => photo({ ...rung, width, height }), undefined).thumb, `${width}x${height} with a rung`).toBe('/a.jpg');
    }
  });
  test('a GIF is never its own thumbnail, which would play in the margin: a built still, or an icon', () => {
    expect(tileFor('a.gif', () => photo({ url: '/a.gif', srcset: undefined, width: 600, height: 400 }), undefined).thumb).toBeUndefined();
    expect(tileFor('a.gif', () => photo({ url: '/a.gif?_t=3', srcset: undefined, width: 600, height: 400 }), undefined).thumb).toBeUndefined();
    expect(tileFor('a.gif', () => photo({ url: '/a.gif', srcset: '/a.gif?w=800 800w', width: 600, height: 400 }), undefined).thumb).toBe('/a.gif?w=800');
  });
  test('a very tall strip or a large photograph with no rung has an icon until its rung is built', () => {
    expect(tileFor('a.jpg', () => photo({ srcset: undefined, width: 700, height: 20000 }), undefined)).toEqual({ kind: 'picture', thumb: undefined });
    expect(tileFor('a.jpg', () => photo({ srcset: undefined, width: 4000, height: 3000 }), undefined).thumb).toBeUndefined();
  });
  test.each([
    ['video', 'video'], ['audio', 'audio'], ['pdf', 'pdf'], ['iframe', 'app'], ['model', 'model'],
    ['folder-listing', 'folder'], ['folder-index-iframe', 'folder'], ['external', 'external'], ['link', 'page'],
    ['not-found', 'missing'], ['moved', 'missing'],
  ] as const)('%s is the %s icon', (kind, icon) => {
    const resolveEmbed: ResolveEmbedFn = () => ({ kind });
    expect(tileFor('x', undefined, resolveEmbed)).toEqual({ kind: icon });
  });
  test('a target not yet resolved is a page icon', () => {
    expect(tileFor('x', undefined, () => undefined)).toEqual({ kind: 'page' });
  });
});

describe('the tile on the line', () => {
  let view: EditorView;
  afterEach(() => { view?.destroy(); document.body.innerHTML = ''; vi.unstubAllGlobals(); });

  function mount(src: string, resolveImage?: ResolveImageFn, resolveEmbed?: ResolveEmbedFn) {
    const parent = document.createElement('div');
    document.body.appendChild(parent);
    view = new EditorView({
      parent,
      state: EditorState.create({ doc: src, extensions: [markdown({ extensions: [...MARKDOWN_EXTENSIONS, wikilinkConfig] }), markdownStyleExtension(), pendingInsertExtension, embedTilesExtension({ resolveImage, resolveEmbed })] }),
    });
    forceParsing(view, src.length, 1e9);
  }
  const tiles = () => [...view.dom.querySelectorAll<HTMLElement>('.cm-tile')];

  test('a note with several matches keeps a document icon beside its warning', () => {
    mount('![[notes/news.md]]\n![[absent.md]]', undefined, (target) => ({ kind: target === 'absent.md' ? 'not-found' : 'ambiguous' }));
    expect(tiles().map((t) => t.dataset.tile)).toEqual(['page', 'missing']);
  });

  test('every embed alone on its line is a named button and the line\'s grip; an embed inside a paragraph or a list has none', () => {
    mount('![[a.jpg]]\n\nsee ![[b.jpg]] here\n\n- ![[c.jpg]]\n\n![[d.pdf]]', () => photo(), (t) => ({ kind: t.endsWith('pdf') ? 'pdf' : 'image' }));
    expect(tiles().map((t) => [t.getAttribute('role'), t.getAttribute('aria-label'), t.getAttribute('data-tile'), t.hasAttribute('data-grip')])).toEqual([
      ['button', 'Show a.jpg', 'picture', true],
      ['button', 'Show d.pdf', 'pdf', true],
    ]);
  });

  test('a thumbnail is asked for once its tile is on screen, and shows when it has loaded; a refusal is its own icon', () => {
    const seen: ((e: IntersectionObserverEntry[]) => void)[] = [];
    class FakeObserver { constructor(cb: (e: IntersectionObserverEntry[]) => void) { seen.push(cb); } observe = vi.fn(); unobserve = vi.fn(); disconnect = vi.fn(); }
    const requested: string[] = [];
    class FakeImage { onload: (() => void) | null = null; onerror: (() => void) | null = null; decoding = ''; set src(url: string) { requested.push(url); queueMicrotask(() => (url.includes('bad') ? this.onerror : this.onload)?.()); } }
    vi.stubGlobal('IntersectionObserver', FakeObserver);
    vi.stubGlobal('Image', FakeImage);
    mount('![[ok.jpg]]\n![[bad.jpg]]', (t) => photo({ srcset: `/${t}?w=320 320w`, url: `/${t}` }), () => ({ kind: 'image' }));
    expect(requested, 'nothing is requested before a tile is on screen').toEqual([]);
    expect(tiles().map((t) => t.dataset.thumb)).toEqual(['/ok.jpg?w=320', '/bad.jpg?w=320']);
    seen[0](tiles().map((target) => ({ isIntersecting: false, target }) as unknown as IntersectionObserverEntry));
    expect(requested, 'nor for one reported off screen').toEqual([]);
    return (async () => {
      seen[0](tiles().map((target) => ({ isIntersecting: true, target }) as unknown as IntersectionObserverEntry));
      await new Promise((r) => setTimeout(r, 20));
      expect(requested).toEqual(['/ok.jpg?w=320', '/bad.jpg?w=320']);
      expect(tiles().map((t) => [t.dataset.tile, t.hasAttribute('data-tile-img'), t.style.getPropertyValue('--tile-img')])).toEqual([
        ['picture', true, 'url("/ok.jpg?w=320")'],
        ['unreadable', false, ''],
      ]);
    })();
  });

  test('a name still being typed has no missing mark; the finished one has its tile', () => {
    mount('', undefined, () => ({ kind: 'not-found' }));
    beginPending(view, 0, 0, '![[', ']]');
    view.dispatch({ changes: { from: 3, insert: 'New' }, selection: { anchor: 6 }, userEvent: 'input.type' });
    forceParsing(view, view.state.doc.length, 1e9);
    expect(view.state.doc.toString()).toBe('![[New]]');
    expect(tiles()).toEqual([]);
    commitPending(view, '![[Newton.jpg]]');
    forceParsing(view, view.state.doc.length, 1e9);
    expect(tiles().map((t) => t.dataset.tile)).toEqual(['missing']);
  });

  test('the tile distinguishes wiki from Markdown for identical targets', () => {
    mount('![[note]]\n\n![](note)', undefined, (_, wiki) => ({ kind: wiki ? 'transclusion' : 'not-found' }));
    expect(tiles().map((t) => t.dataset.tile)).toEqual(['page', 'missing']);
  });
});
