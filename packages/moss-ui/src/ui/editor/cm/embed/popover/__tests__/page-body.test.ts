import { describe, test, expect, afterEach, vi } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { markdown } from '@codemirror/lang-markdown';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { wikilinkConfig } from '@symbiosis-lab/moss-syntax';
import { embedPopoverExtension, openEmbedPopover } from '../embed-popover';
import { builtPageSource, embeddedDocument } from '../page-body';
import { host } from '../../../../../host';
import { engine } from '../../../../../engine';

const DOC = 'Intro.\n\n![[note]]\n\n![[folder/]]\n';
const KINDS: Record<string, unknown> = { note: { kind: { kind: 'transclusion' } }, 'folder/': { kind: { kind: 'folder-listing' } } };
const page = (text: string) => `<html class="theme"><head><link rel="stylesheet" href="/a.css"></head><body><header>Site</header><main><p data-source-line="1">Intro.</p><section><blockquote data-source-host="3" data-source-file="note.md"><p data-source-line="2">${text}</p></blockquote></section><div data-source-host="5">Listing</div></main></body></html>`;
const URL_ = 'http://localhost:9/p/';

let view: EditorView;
let rebuilt: () => void;
const unlisten = vi.fn();
afterEach(() => { view?.destroy(); document.body.innerHTML = ''; unlisten.mockReset(); });

function open(load: () => Promise<{ url: string; html: string } | null>, on = 'note') {
  view = new EditorView({
    state: EditorState.create({
      doc: DOC,
      extensions: [markdown({ extensions: [wikilinkConfig] }), embedPopoverExtension({
        resolved: { get: (text) => KINDS[text] as never }, open: () => {}, setWidth: () => {},
        page: { load, onRebuilt: (run) => { rebuilt = run; return unlisten; } },
      })],
    }),
    parent: document.body,
  });
  forceParsing(view, view.state.doc.length, 5000);
  openEmbedPopover(view, DOC.indexOf(on), 'pinned');
}
const frame = () => document.querySelector<HTMLIFrameElement>('.moss-popover-page');
const settled = () => vi.waitFor(() => expect(document.querySelector('.moss-popover-body')!.childElementCount && document.querySelector('.moss-popover-body > div')!.childElementCount).toBeTruthy());

describe('what one line brings in', () => {
  const parse = (line: number) => new DOMParser().parseFromString(embeddedDocument(page('Note.'), URL_, line)!, 'text/html');
  test('its blocks whole, inside what they sit in, with the page styles and nothing else', () => {
    const doc = parse(3);
    expect(doc.body.textContent).toBe('Note.');
    expect(doc.querySelector('html.theme > body > main > section > blockquote > p')).not.toBeNull();
    expect(doc.querySelector('head link[rel=stylesheet]')).not.toBeNull();
    expect(parse(5).body.textContent).toBe('Listing');
  });
  test('its addresses resolve at the page', () => expect(parse(3).head.firstElementChild!.outerHTML).toBe(`<base href="${URL_}" target="_blank">`));
  test("a link's own target is dropped, so every link asks for the new window the sandbox refuses", () => {
    const doc = new DOMParser().parseFromString(embeddedDocument(page('<a href="/b/" target="_self">B</a>'), URL_, 3)!, 'text/html');
    expect([...doc.querySelectorAll('[target]')].map((el) => el.tagName)).toEqual(['BASE']);
  });
  test('a line that brings in nothing is null',() => expect(embeddedDocument(page(''), URL_, 4)).toBeNull());
});

describe('the page body', () => {
  test('the frame may not run scripts', async () => {
    open(async () => ({ url: URL_, html: page('Note.') }));
    await settled();
    expect(frame()!.getAttribute('sandbox')).toBe('allow-same-origin');
    expect(frame()!.srcdoc).toContain('Note.');
  });
  test('a folder embed has it too', async () => {
    open(async () => ({ url: URL_, html: page('Note.') }), 'folder/');
    await settled();
    expect(frame()!.srcdoc).toContain('Listing');
  });
  test.each([['no build', null], ['a build without this embed yet', { url: URL_, html: '<p>Old' }]])('%s shows the file', async (_, answer) => {
    open(async () => answer);
    await settled();
    expect(frame()).toBeNull();
    expect(document.querySelector('.asset-preview, .moss-popover-body > div > *')).not.toBeNull();
  });
  test('a rebuild redraws it in place, and one that changed nothing keeps the frame', async () => {
    let text = 'Old';
    open(async () => ({ url: URL_, html: page(text) }));
    await settled();
    const first = frame();
    rebuilt();
    await new Promise((r) => setTimeout(r));
    expect(frame()).toBe(first);
    text = 'New';
    rebuilt();
    await vi.waitFor(() => expect(frame()!.srcdoc).toContain('New'));
    expect(document.querySelectorAll('.moss-popover')).toHaveLength(1);
  });
  test('the build that follows a first one replaces the file', async () => {
    let built: { url: string; html: string } | null = null;
    open(async () => built);
    await settled();
    built = { url: URL_, html: page('Note.') };
    rebuilt();
    await vi.waitFor(() => expect(frame()).not.toBeNull());
  });
  test('closing it stops listening, and an answer that comes late draws nothing', async () => {
    let answer: (v: { url: string; html: string }) => void = () => {};
    open(() => new Promise((r) => { answer = r; }));
    const body = document.querySelector('.moss-popover-body > div')!;
    view.destroy();
    answer({ url: URL_, html: page('Note.') });
    await new Promise((r) => setTimeout(r));
    expect(unlisten).toHaveBeenCalledOnce();
    expect(body.childElementCount).toBe(0);
  });
});

describe('the built page', () => {
  const answer = { url: 'http://localhost:9/p/', html: 'h' };
  afterEach(() => { vi.restoreAllMocks(); delete host.previewUrl; });
  test('a waiting save is written before the page is asked for', async () => {
    const order: string[] = [];
    vi.spyOn(engine, 'builtPage').mockImplementation(async (file) => { order.push(`ask ${file}`); return { status: 'ok', data: answer }; });
    expect(await builtPageSource({ file: () => 'a.md', saveNow: async () => { order.push('save'); } }).load()).toEqual(answer);
    expect(order).toEqual(['save', 'ask a.md']);
  });
  test('its address is where this host reaches the preview', async () => {
    vi.spyOn(engine, 'builtPage').mockResolvedValue({ status: 'ok', data: answer });
    host.previewUrl = () => 'https://edit.example.test:444';
    expect((await builtPageSource({ file: () => 'a.md' }).load())!.url).toBe('https://edit.example.test:444/p/');
  });
  test('a refusal is no page', async () => {
    vi.spyOn(engine, 'builtPage').mockResolvedValue({ status: 'error', error: 'no project' });
    expect(await builtPageSource({ file: () => 'a.md' }).load()).toBeNull();
  });
});
