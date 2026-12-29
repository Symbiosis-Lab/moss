/**
 * The link between the preview and the editor, driven through its host
 * contract alone: what any host must supply, with no desktop app around it.
 */
import { describe, test, expect, vi, beforeEach, afterEach } from 'vitest';
import type { PreviewManager } from '../../preview/preview-manager';

const { mossEvents } = vi.hoisted(() => ({
  mossEvents: new Map<string, (event: { payload: unknown }) => void>(),
}));

vi.mock("../../utils/moss-events", () => ({
  onMossEvent: vi.fn((kind: string, cb: (event: { payload: unknown }) => void) => {
    mossEvents.set(kind, cb);
    return Promise.resolve(() => {});
  }),
}));
vi.mock('../../engine', () => ({ engine: { resolvePageSource: vi.fn(), describeSourceRole: vi.fn() } }));

import { EditorLink, type EditorLinkHost } from '../editor-link';
import type { PreviewSourceTarget } from '../../preview/preview-context-menu';
import { host, inPageBus } from "../../host";
import { eventBus, Events } from '../../context/event-bus';
import { engine } from '../../engine';
import { pageSource } from '../../preview/page-source';

const answer = (data: Record<string, unknown>) =>
  ({ status: 'ok', data: { is_dir: false, is_article: false, takeover: null, ...data } }) as never;

function deferred() {
  let resolve!: (value: unknown) => void;
  const promise = new Promise((r) => { resolve = r; });
  return { promise, resolve };
}

const flush = () => new Promise((r) => setTimeout(r, 0));
/** Bytes landed in the open folder. */
const arrived = () => mossEvents.get('SourceStructureSettled')!({ payload: { folder_path: '/site', outcome: 'Ready' } });

function fakePreview() {
  return {
    getActivePage: vi.fn(() => ({ url: 'http://x/a/', sourceFile: 'a.md' })),
    getCurrentUrl: vi.fn(() => 'http://x/a/'),
    navigateToPage: vi.fn(),
    markPendingEcho: vi.fn(),
    armNewPageWait: vi.fn(),
    claimScrollForEditor: vi.fn((_edited?: boolean) => true),
    holdScrollForUser: vi.fn(),
    scrollToSourceLine: vi.fn(),
    setLastEditorPosition: vi.fn(),
  };
}

function link(over: Partial<EditorLinkHost> = {}) {
  const preview = fakePreview();
  const host: EditorLinkHost = {
    preview: () => preview as unknown as PreviewManager,
    editorIsOpen: () => true,
    editorIsFullWidth: () => false,
    folderPath: () => '/site',
    openTarget: vi.fn(),
    openContextMenu: vi.fn(),
    ...over,
  };
  const l = new EditorLink(host);
  l.connect();
  links.push(l);
  return { l, host, preview };
}

// The page source is shared; a past test's link would otherwise forward into this test's bus.
const links: EditorLink[] = [];

const emitted: Array<[string, unknown]> = [];
const post = (data: unknown) => window.dispatchEvent(new MessageEvent('message', { data }));

// Each link's window listener would otherwise answer the next test's messages.
const windowListeners: Array<[string, EventListenerOrEventListenerObject]> = [];
const addWindowListener = window.addEventListener.bind(window);
beforeEach(() => {
  vi.spyOn(window, 'addEventListener').mockImplementation((type: string, cb: EventListenerOrEventListenerObject) => {
    windowListeners.push([type, cb]);
    addWindowListener(type, cb);
  });
  // A page's own bus, as a browser host has: what the link says, the test hears.
  host.bus = inPageBus();
  emitted.length = 0;
  for (const name of ['editor:load-source', 'editor:reveal-line', 'editor:select-text', 'editor:reveal-field']) {
    host.bus.on(name, (payload) => emitted.push([name, payload]));
  }
  mossEvents.clear();
  eventBus.clear();
  pageSource.invalidate();
  vi.mocked(engine.resolvePageSource).mockReset();
});
afterEach(() => {
  for (const l of links.splice(0)) l.disconnect();
  for (const [type, cb] of windowListeners.splice(0)) window.removeEventListener(type, cb);
  vi.restoreAllMocks();
});

describe('EditorLink', () => {
  test('only a settled answer reaches the editor, and only an open one', async () => {
    let open = false;
    const { preview } = link({ editorIsOpen: () => open });
    vi.mocked(engine.resolvePageSource).mockResolvedValueOnce(answer({ source_path: '/site/a.md', is_article: true }));
    await pageSource.navigate('/a/', false);
    expect(emitted).toEqual([]);

    open = true;
    preview.getCurrentUrl.mockReturnValue('http://x/');
    const lookup = deferred();
    vi.mocked(engine.resolvePageSource).mockReturnValueOnce(lookup.promise as never);
    const settled = pageSource.navigate('/', false);
    await Promise.resolve();
    // Retaining while the lookup is in flight means saying nothing at all.
    expect(emitted).toEqual([]);
    lookup.resolve(answer({ source_path: null, is_dir: true }));
    await settled;
    expect(emitted).toEqual([['editor:load-source', { sourcePath: null, isRoot: true, takeover: null, pending: null }]]);
  });

  test("an arrival re-ask of the page on screen reaches the editor, and the bus only when the answer changed", async () => {
    link();
    const heard = vi.fn();
    eventBus.on(Events.PREVIEW_URL_CHANGED, heard);
    vi.mocked(engine.resolvePageSource).mockResolvedValue(answer({ source_path: null, source_pending: true }));
    await pageSource.navigate('/a/', false);
    expect(heard).toHaveBeenCalledOnce();
    host.bus.emit('editor:source-pending', { pending: true, sourcePath: null });

    arrived();
    await vi.waitFor(() => expect(engine.resolvePageSource).toHaveBeenCalledTimes(2));
    await flush();
    expect(heard).toHaveBeenCalledOnce();

    vi.mocked(engine.resolvePageSource).mockResolvedValue(answer({ source_path: '/site/a.md', is_article: true }));
    arrived();
    await vi.waitFor(() => expect(emitted.at(-1)).toEqual(['editor:load-source', expect.objectContaining({ sourcePath: '/site/a.md', pending: null })]));
    expect(heard).toHaveBeenCalledTimes(2);
    expect(heard).toHaveBeenLastCalledWith(expect.objectContaining({ sourcePath: '/site/a.md', isArticle: true, isReload: true }));
    // Exactly one load per answer: the re-ask does not push its own copy.
    expect(emitted.filter(([, node]) => (node as { sourcePath?: string }).sourcePath === '/site/a.md')).toHaveLength(1);
  });

  test('a reload of the page on screen reaches the editor only while it waits on that page', async () => {
    link();
    vi.mocked(engine.resolvePageSource).mockResolvedValue(answer({ source_path: null, source_known: false }));
    await pageSource.navigate('/a/', false);
    expect(emitted.at(-1)).toEqual(['editor:load-source', expect.objectContaining({ pending: 'lookup' })]);

    vi.mocked(engine.resolvePageSource).mockResolvedValue(answer({ source_path: '/site/a.md' }));
    await pageSource.navigate('/a/', true);
    expect(emitted.at(-1)).toEqual(['editor:load-source', expect.objectContaining({ sourcePath: '/site/a.md', pending: null })]);

    // The user opened another file; a rebuild of the page must not take the editor back.
    host.bus.emit('editor:source-pending', { pending: false, sourcePath: null });
    emitted.length = 0;
    await pageSource.navigate('/a/', true);
    expect(emitted).toEqual([]);
  });

  test('opening the editor bakes the answer in hand, or a bare page whose answer follows on request', async () => {
    const { l } = link();
    const lookup = deferred();
    vi.mocked(engine.resolvePageSource).mockReturnValueOnce(lookup.promise as never);
    expect(l.openNode()).toEqual({ sourcePath: null, isRoot: false, takeover: null });
    expect(engine.resolvePageSource).toHaveBeenCalledWith('/a/');

    host.bus.emit('editor:request-page', {});
    lookup.resolve(answer({ source_path: '/site/a.md' }));
    await vi.waitFor(() => expect(emitted).toEqual([['editor:load-source', { sourcePath: '/site/a.md', isRoot: false, takeover: null, pending: null }]]));
    expect(l.openNode()).toEqual({ sourcePath: '/site/a.md', isRoot: false, takeover: null });
    expect(engine.resolvePageSource).toHaveBeenCalledOnce();
  });

  test('a double click on another file opens it even with the editor closed', () => {
    const { host } = link({ editorIsOpen: () => false });
    const target = { kind: 'body-line', path: 'b.md', line: 3 };
    post({ type: 'moss-source-target', target, interaction: 'click' });
    expect(host.openTarget).not.toHaveBeenCalled();
    post({ type: 'moss-source-target', target, interaction: 'dblclick' });
    expect(host.openTarget).toHaveBeenCalledWith(target);
  });

  test('a pick from pointing opens the editor on its line and leaves the keyboard in the preview', () => {
    const { host } = link({ editorIsOpen: () => false });
    post({ type: 'moss-point-pick', target: { kind: 'body-line', line: 4, element: 'h2' } });
    expect(host.openTarget).toHaveBeenCalledWith({ kind: 'body-line', line: 4, element: 'h2', focus: false, from: 'point' });
  });

  test('a plain pick opens the file the label names, even when the editor shows another', () => {
    const { host } = link();
    const target = { kind: 'body-line', line: 3, path: 'footer.md' };
    post({ type: 'moss-point-pick', target });
    expect(host.openTarget).toHaveBeenCalledWith({ ...target, focus: false, from: 'point' });
  });

  test('a click in the open file reveals its lines; a closed editor hears nothing', () => {
    let open = false;
    link({ editorIsOpen: () => open });
    post({ type: 'moss-source-target', target: { kind: 'body-range', startLine: 4, endLine: 6 }, interaction: 'click' });
    expect(emitted).toEqual([]);
    open = true;
    post({ type: 'moss-source-target', target: { kind: 'body-range', startLine: 4, endLine: 6 }, interaction: 'click' });
    expect(emitted).toEqual([['editor:reveal-line', { startLine: 4, endLine: 6 }]]);
  });

  test('a click on a block over several lines reveals all of them, and on a one-line block just its line', () => {
    link({ editorIsOpen: () => true });
    post({ type: 'moss-source-target', target: { kind: 'body-line', line: 5, endLine: 8 }, interaction: 'click' });
    post({ type: 'moss-source-target', target: { kind: 'body-line', line: 9 }, interaction: 'click' });
    expect(emitted).toEqual([['editor:reveal-line', { startLine: 5, endLine: 8 }], ['editor:reveal-line', { startLine: 9, endLine: 9 }]]);
  });

  test.each([
    ['click', { type: 'moss-source-target', interaction: 'click', target: { kind: 'body-line', line: 70 } }],
    ['select', { type: 'moss-source-target', interaction: 'select', target: { kind: 'body-range', startLine: 70, endLine: 71, text: 'Entry 70' } }],
    ['pick', { type: 'moss-point-pick', target: { kind: 'body-line', line: 70 } }],
  ])("a preview scroll report arriving just after a %s does not move the editor off the revealed line", (_gesture, message) => {
    link();
    const synced: unknown[] = [];
    host.bus.on('scroll-sync:preview-to-editor', (payload) => synced.push(payload));
    const now = Date.now();
    const clock = vi.spyOn(Date, 'now').mockReturnValue(now);
    post(message);
    clock.mockReturnValue(now + 90);
    post({ type: 'moss-scroll-position', line: 68 });
    expect(synced).toEqual([]);
    clock.mockReturnValue(now + 1000);
    post({ type: 'moss-scroll-position', line: 40 });
    expect(synced).toEqual([{ type: 'source-line', line: 40, atTop: false, atBottom: false }]);
  });

  test('the context menu goes to the host whether or not the editor is open', () => {
    const { host } = link({ editorIsOpen: () => false });
    const ctx = { type: 'moss-context-menu', x: 1, y: 2, page: '/a/', targets: [], styles: [], link: null, image: null, selection: null };
    post(ctx);
    expect(host.openContextMenu).toHaveBeenCalledWith(ctx);
  });

  test('a full-width editor does not scroll the preview', async () => {
    let full = true;
    const { preview } = link({ editorIsFullWidth: () => full });
    host.bus.emit('scroll-sync:editor-to-preview', { type: 'source-line', line: 9 });
    expect(preview.scrollToSourceLine).not.toHaveBeenCalled();
    full = false;
    host.bus.emit('scroll-sync:editor-to-preview', { type: 'source-line', line: 9 });
    expect(preview.scrollToSourceLine).toHaveBeenCalledWith(9, null, false, false, false);
  });

  test('an explicit editor click wins during preview scroll settling without admitting an echo', () => {
    const { preview } = link();
    post({ type: 'moss-scroll-position', line: 40, atBottom: true, hand: true });
    const sync = { type: 'source-line', line: 9, onlyIfOffscreen: true };
    host.bus.emit('scroll-sync:editor-to-preview', sync);
    expect(preview.scrollToSourceLine).not.toHaveBeenCalled();
    host.bus.emit('scroll-sync:editor-to-preview', { ...sync, deliberate: true });
    expect(preview.scrollToSourceLine).toHaveBeenCalledWith(9, null, false, false, true);
    host.bus.emit('scroll-sync:editor-to-preview', sync);
    expect(preview.scrollToSourceLine).toHaveBeenCalledOnce();
  });

  test('a keyboard jump immediately after a click reaches the end even during scroll settling', () => {
    const { preview } = link();
    const caret = { type: 'source-line', onlyIfOffscreen: true, deliberate: true };
    host.bus.emit('scroll-sync:editor-to-preview', { ...caret, line: 4 });
    host.bus.emit('scroll-sync:editor-to-preview', { ...caret, line: 30, atBottom: true });
    expect(preview.scrollToSourceLine).toHaveBeenLastCalledWith(30, null, false, true, true);
  });

  test("the editor's last scroll of a burst goes through though its previous one has just been sent", () => {
    const { preview } = link();
    host.bus.emit('scroll-sync:editor-to-preview', { type: 'source-line', line: 9 });
    host.bus.emit('scroll-sync:editor-to-preview', { type: 'source-line', line: 1, atTop: true });
    expect(preview.scrollToSourceLine).toHaveBeenLastCalledWith(1, null, true, false, false);
  });

  test('the edited flag goes to the claim, and a request that loses it moves nothing', () => {
    const { preview } = link();
    preview.claimScrollForEditor.mockReturnValueOnce(false);
    host.bus.emit('scroll-sync:editor-to-preview', { type: 'source-line', line: 9, edited: true });
    expect(preview.claimScrollForEditor).toHaveBeenLastCalledWith(true);
    expect(preview.scrollToSourceLine).not.toHaveBeenCalled();
    expect(preview.setLastEditorPosition).not.toHaveBeenCalled();
    host.bus.emit('scroll-sync:editor-to-preview', { type: 'source-line', line: 9 });
    expect(preview.claimScrollForEditor).toHaveBeenLastCalledWith(false);
    expect(preview.scrollToSourceLine).toHaveBeenCalledOnce();
  });

  test('only a preview scroll report that says it was the reader\'s hand holds the place', () => {
    const { preview } = link();
    post({ type: 'moss-scroll-position', line: 40, hand: false });
    expect(preview.holdScrollForUser).not.toHaveBeenCalled();
    post({ type: 'moss-scroll-position', line: 41 });
    expect(preview.holdScrollForUser).not.toHaveBeenCalled();
    const now = Date.now();
    vi.spyOn(Date, 'now').mockReturnValue(now + 1000);
    post({ type: 'moss-scroll-position', line: 42, hand: true });
    expect(preview.holdScrollForUser).toHaveBeenCalledOnce();
  });

  test('a hand scroll inside the hold after our own request holds the place but does not move the editor', () => {
    const { preview } = link();
    const synced: unknown[] = [];
    host.bus.on('scroll-sync:preview-to-editor', (payload) => synced.push(payload));
    const now = Date.now();
    const clock = vi.spyOn(Date, 'now').mockReturnValue(now);
    host.bus.emit('scroll-sync:editor-to-preview', { type: 'source-line', line: 9 });
    clock.mockReturnValue(now + 150);
    post({ type: 'moss-scroll-position', line: 30, hand: true });
    expect(preview.holdScrollForUser).toHaveBeenCalledOnce();
    expect(synced).toEqual([]);
    post({ type: 'moss-scroll-position', line: 31, hand: false });
    expect(preview.holdScrollForUser).toHaveBeenCalledOnce();
  });

  test("a folder's listing settling retries the pending pane only for the open folder", () => {
    const { l } = link();
    const retry = vi.spyOn(l.staleSource, 'onFilesArrived').mockResolvedValue(undefined);
    mossEvents.get('SourceStructureSettled')!({ payload: { folder_path: '/other', outcome: 'Ready' } });
    expect(retry).not.toHaveBeenCalled();
    mossEvents.get('SourceStructureSettled')!({ payload: { folder_path: '/site', outcome: 'Ready' } });
    expect(retry).toHaveBeenCalledOnce();
  });
});

describe('a page gesture while the editor shows another file', () => {
  const paragraph = { kind: 'body-line', line: 5 };
  /** What the host is asked to open when the shell opens `target`. */
  const openedBy = (l: EditorLink, h: EditorLinkHost) => (target: PreviewSourceTarget | null) => {
    l.open(target);
    return vi.mocked(h.openTarget).mock.lastCall?.[0];
  };
  const gesture = (interaction: string) => post({ type: 'moss-source-target', target: paragraph, interaction });
  const revealed = () => emitted.filter(([name]) => name === 'editor:reveal-line');

  async function onPageA() {
    const made = link();
    vi.mocked(engine.resolvePageSource).mockResolvedValueOnce(answer({ source_path: '/site/a.md', is_article: true }));
    await pageSource.navigate('/a/', false);
    // Past the settle after a page switch.
    const now = Date.now();
    vi.spyOn(Date, 'now').mockReturnValue(now + 1000);
    return made;
  }

  test('a click brings the page back at the place without the keyboard, and a double click opens it there', async () => {
    const { host: h } = await onPageA();
    host.bus.emit('editor:file-ready', { path: 'footer.md' });
    gesture('select');
    expect(h.openTarget).not.toHaveBeenCalled();
    gesture('click');
    expect(revealed()).toEqual([]);
    expect(h.openTarget).toHaveBeenCalledWith({ ...paragraph, path: 'a.md', focus: false });
    gesture('dblclick');
    expect(h.openTarget).toHaveBeenLastCalledWith({ ...paragraph, path: 'a.md' });

    host.bus.emit('editor:file-ready', { path: 'a.md' });
    gesture('click');
    expect(revealed()).toEqual([['editor:reveal-line', { startLine: 5, endLine: 5 }]]);
    gesture('dblclick');
    expect(h.openTarget).toHaveBeenLastCalledWith(paragraph);
  });

  test('a click just after a rebuild reloads the page still brings the page back', async () => {
    const { host: h } = await onPageA();
    host.bus.emit('editor:file-ready', { path: 'footer.md' });
    vi.mocked(engine.resolvePageSource).mockResolvedValueOnce(answer({ source_path: '/site/a.md', is_article: true }));
    await pageSource.navigate('/a/', true);
    gesture('click');
    expect(h.openTarget).toHaveBeenCalledWith({ ...paragraph, path: 'a.md', focus: false });
  });

  test("a rebuild reload's scroll restore does not move the editor, and the preview's scroll does once it settles", async () => {
    await onPageA();
    const synced: unknown[] = [];
    host.bus.on('scroll-sync:preview-to-editor', (payload) => synced.push(payload));
    host.bus.emit('editor:file-ready', { path: 'a.md' });
    vi.mocked(engine.resolvePageSource).mockResolvedValueOnce(answer({ source_path: '/site/a.md', is_article: true }));
    await pageSource.navigate('/a/', true);
    post({ type: 'moss-scroll-position', line: 12 });
    expect(synced).toEqual([]);
    vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 1000);
    post({ type: 'moss-scroll-position', line: 12 });
    expect(synced).toEqual([{ type: 'source-line', line: 12, atTop: false, atBottom: false }]);
  });

  describe('a block embedded in the page from another file', () => {
    const embedded = { kind: 'body-line', line: 3, path: 'notes/part.md', hostLine: 7 };
    const card = { kind: 'page', path: 'posts/one.md' };
    const on = (target: unknown, interaction: string) => post({ type: 'moss-source-target', target, interaction });

    test('a click while the editor shows the page reveals the line that embeds it, and opens nothing', async () => {
      const { host: h } = await onPageA();
      host.bus.emit('editor:file-ready', { path: 'a.md' });
      on(embedded, 'click');
      expect(revealed()).toEqual([['editor:reveal-line', { startLine: 7, endLine: 7 }]]);
      on(embedded, 'select');
      expect(h.openTarget).not.toHaveBeenCalled();
    });

    test('a double click and the menu open the file it was written in, at its own line', async () => {
      const { l, host: h } = await onPageA();
      host.bus.emit('editor:file-ready', { path: 'a.md' });
      on(embedded, 'dblclick');
      expect(h.openTarget).toHaveBeenCalledWith(embedded);
      expect(openedBy(l, h)(embedded)).toEqual(embedded);
    });

    test('a click while the editor shows that file reveals its own line there', async () => {
      await onPageA();
      host.bus.emit('editor:file-ready', { path: 'notes/part.md' });
      on(embedded, 'click');
      expect(revealed()).toEqual([['editor:reveal-line', { startLine: 3, endLine: 3 }]]);
    });

    test('a click while the editor shows a third file moves nothing', async () => {
      const { host: h } = await onPageA();
      host.bus.emit('editor:file-ready', { path: 'footer.md' });
      on(embedded, 'click');
      expect(revealed()).toEqual([]);
      expect(h.openTarget).not.toHaveBeenCalled();
    });

    test("a card's single click opens nothing; its double click opens its page", async () => {
      const { host: h } = await onPageA();
      host.bus.emit('editor:file-ready', { path: 'a.md' });
      on(card, 'click');
      expect(h.openTarget).not.toHaveBeenCalled();
      expect(revealed()).toEqual([]);
      on(card, 'dblclick');
      expect(h.openTarget).toHaveBeenCalledWith(card);
    });
  });

  test("the preview's scroll moves the editor only while it shows the page, whose lines the preview reports", async () => {
    await onPageA();
    const synced: unknown[] = [];
    host.bus.on('scroll-sync:preview-to-editor', (payload) => synced.push(payload));
    host.bus.emit('editor:file-ready', { path: 'notes/part.md' });
    post({ type: 'moss-scroll-position', line: 12 });
    expect(synced).toEqual([]);
    host.bus.emit('editor:file-ready', { path: 'a.md' });
    post({ type: 'moss-scroll-position', line: 12 });
    expect(synced).toEqual([{ type: 'source-line', line: 12, atTop: false, atBottom: false }]);
  });

  test('a menu row for the page names its file, and "edit this page" becomes that page', async () => {
    const { l, host: h } = await onPageA();
    const opened = openedBy(l, h);
    expect(opened(paragraph)).toEqual(paragraph);
    expect(opened(null)).toBeNull();
    host.bus.emit('editor:file-ready', { path: 'footer.md' });
    expect(opened(paragraph)).toEqual({ ...paragraph, path: 'a.md' });
    expect(opened(null)).toEqual({ kind: 'page', path: 'a.md' });
    expect(opened({ kind: 'page', path: 'b.md' })).toEqual({ kind: 'page', path: 'b.md' });
    // Template chrome has no source in any file.
    expect(opened({ kind: 'none' })).toEqual({ kind: 'none' });
  });

  test('the same file under another Unicode spelling, or a folder just switched to, is not another file', async () => {
    const made = link();
    const opened = openedBy(made.l, made.host);
    vi.mocked(engine.resolvePageSource).mockResolvedValueOnce(answer({ source_path: '/site/B\u00fcndnis.md', is_article: true }));
    await pageSource.navigate('/a/', false);
    host.bus.emit('editor:file-ready', { path: 'Bu\u0308ndnis.md' });
    expect(opened(paragraph)).toEqual(paragraph);
    host.bus.emit('editor:file-ready', { path: 'footer.md' });
    made.l.folderChanged();
    expect(opened(paragraph)).toEqual(paragraph);
  });

  test('a closed editor is on no file: the page opens as it always did', async () => {
    let open = true;
    const made = link({ editorIsOpen: () => open });
    const opened = openedBy(made.l, made.host);
    vi.mocked(engine.resolvePageSource).mockResolvedValueOnce(answer({ source_path: '/site/a.md', is_article: true }));
    await pageSource.navigate('/a/', false);
    host.bus.emit('editor:file-ready', { path: 'footer.md' });
    open = false;
    expect(opened(null)).toBeNull();
  });
});

describe('inPageBus', () => {
  test('a message reaches every listener on the same page until it unsubscribes', () => {
    const bus = inPageBus();
    const heard: unknown[] = [];
    const off = bus.on('instrument:hero-frame', (p) => heard.push(p));
    bus.on('instrument:hero-frame', (p) => heard.push(['second', p]));
    bus.emit('instrument:hero-frame', 1);
    off();
    bus.emit('instrument:hero-frame', 2);
    bus.emit('another', 3);
    expect(heard).toEqual([1, ['second', 1], ['second', 2]]);
  });
});

describe("the editor's side of the link, in one page", () => {
  test('the layout button asks the shell over the bus, and the shell answers it there', async () => {
    host.bus = inPageBus();
    document.body.innerHTML = '<button id="editor-layout-btn"></button>';
    const { wireLayoutButton } = await import('../../editor/editor-layout-btn');
    wireLayoutButton();
    const asked: string[] = [];
    host.bus.on('editor:request-full-width', () => asked.push('full'));
    host.bus.on('editor:request-split', () => asked.push('split'));

    document.getElementById('editor-layout-btn')!.click();
    host.bus.emit('editor:full-width-changed', { fullWidth: true });
    document.getElementById('editor-layout-btn')!.click();
    expect(asked).toEqual(['full', 'split']);
  });
});
