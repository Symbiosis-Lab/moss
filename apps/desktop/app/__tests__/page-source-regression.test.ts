import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { engine } from '@symbiosis-lab/moss-ui/ui/engine';
import { pageSource } from '@symbiosis-lab/moss-ui/ui/preview/page-source';
import { EditorLink } from '@symbiosis-lab/moss-ui/ui/shell/editor-link';
import { decideEditorSurface, editorNodeFromQuery, editorQueryFromNode, readEditorNode } from '@symbiosis-lab/moss-ui/ui/editor/session/node-class';
import { eventBus, Events } from '@symbiosis-lab/moss-ui/ui/context/event-bus';
import { host, inPageBus } from '@symbiosis-lab/moss-ui/ui/host';

vi.mock('@symbiosis-lab/moss-ui/ui/engine', () => ({ engine: { resolvePageSource: vi.fn() } }));
vi.mock('@symbiosis-lab/moss-ui/ui/utils/moss-events', () => ({ onMossEvent: vi.fn() }));

let url: string;
let open: boolean;
let link: EditorLink;
const nodes: any[] = [];
const events: any[] = [];
const source = (path: string | null, extra: Record<string, unknown> = {}) => ({ status: 'ok', data: {
  source_path: path, takeover: null, is_article: false, syndicated: [], ...extra,
} }) as any;
function deferred() {
  let resolve!: (value: unknown) => void;
  const promise = new Promise((r) => { resolve = r; });
  return { promise, resolve };
}
/** What the editor pane shows for a node it is handed. */
const surface = (node: any) => decideEditorSurface(readEditorNode(node).node);
const loading = { kind: 'pending', reason: 'lookup', sourcePath: null };

beforeEach(() => {
  vi.mocked(engine.resolvePageSource).mockReset();
  pageSource.invalidate();
  eventBus.clear();
  host.bus = inPageBus();
  url = 'http://localhost/';
  open = true;
  nodes.length = events.length = 0;
  link = new EditorLink({
    preview: () => ({ getCurrentUrl: () => url }) as any,
    editorIsOpen: () => open, editorIsFullWidth: () => false, folderPath: () => '/site',
    openTarget: vi.fn(), openContextMenu: vi.fn(),
  });
  link.connect();
  host.bus.on('editor:load-source', node => nodes.push(node));
  eventBus.on(Events.PREVIEW_URL_CHANGED, event => events.push(event));
});
afterEach(() => { link.disconnect(); pageSource.invalidate(); eventBus.clear(); });

test('the home page opens loading while its lookup is in flight, then on its source', async () => {
  url = 'http://localhost/feed/';
  vi.mocked(engine.resolvePageSource).mockResolvedValueOnce(source(null));
  await pageSource.navigate('/feed/', false);
  expect(surface(nodes.at(-1))).toEqual({ kind: 'generated' });

  url = 'http://localhost/';
  const lookup = deferred();
  vi.mocked(engine.resolvePageSource).mockReturnValueOnce(lookup.promise as never);
  const navigation = pageSource.navigate('/', false);
  // The open bakes no claim from the page it left, and the editor finds the root's home on disk.
  const opened = link.openNode();
  expect(opened).toEqual({ sourcePath: null, isRoot: true, takeover: null });
  expect(readEditorNode(opened)).toEqual({ node: expect.objectContaining({ pending: 'lookup' }), homeFromDisk: true });
  expect(surface(opened)).toEqual(loading);
  expect(nodes).toHaveLength(1);

  lookup.resolve(source('/site/Mira Vale.md'));
  await navigation;
  expect(surface(nodes.at(-1))).toEqual({ kind: 'content', sourcePath: '/site/Mira Vale.md' });
  expect(engine.resolvePageSource).toHaveBeenCalledTimes(2);
});

test('a page whose source moss does not know yet is loading, never generated', async () => {
  vi.mocked(engine.resolvePageSource).mockResolvedValue(source(null, { source_known: false }));
  url = 'http://localhost/posts/new/';
  await pageSource.navigate('/posts/new/', false);
  expect(events.at(-1)).toEqual(expect.objectContaining({ pending: 'lookup', sourcePath: null }));
  expect(nodes.at(-1)).toEqual(expect.objectContaining({ pending: 'lookup' }));
  expect(surface(nodes.at(-1))).toEqual(loading);
});

test('a failed lookup is loading, never generated', async () => {
  vi.mocked(engine.resolvePageSource).mockRejectedValue(new Error('map unavailable'));
  await pageSource.navigate('/', false);
  expect(events.at(-1).pending).toBe('lookup');
  expect(surface(nodes.at(-1))).toEqual(loading);
});

test('a source still coming down from the cloud says so', async () => {
  vi.mocked(engine.resolvePageSource).mockResolvedValue(source(null, { source_pending: true }));
  await pageSource.navigate('/', false);
  expect(events.at(-1).pending).toBe('download');
  expect(surface(nodes.at(-1))).toEqual({ kind: 'pending', reason: 'download', sourcePath: null });
});

test('a confirmed generated page reaches the pane as generated', async () => {
  url = 'http://localhost/feed/';
  vi.mocked(engine.resolvePageSource).mockResolvedValue(source(null));
  await pageSource.navigate('/feed/', false);
  expect(nodes.at(-1)).toEqual({ sourcePath: null, isRoot: false, takeover: null, pending: null });
  expect(surface(nodes.at(-1))).toEqual({ kind: 'generated' });
});

test('an answer that lands while the editor is closed is baked into the next open, with one lookup', async () => {
  open = false;
  const lookup = deferred();
  vi.mocked(engine.resolvePageSource).mockReturnValueOnce(lookup.promise as never);
  const navigation = pageSource.navigate('/', false);
  lookup.resolve(source('/site/home.md'));
  await navigation;
  expect(nodes).toEqual([]);

  open = true;
  expect(link.openNode()).toEqual({ sourcePath: '/site/home.md', isRoot: true, takeover: null });
  expect(await pageSource.ensure('/')).toEqual(expect.objectContaining({ sourcePath: '/site/home.md' }));
  expect(engine.resolvePageSource).toHaveBeenCalledTimes(1);
});

test('a rebuild answers a pane waiting on the page, and leaves a file the user opened alone', async () => {
  vi.mocked(engine.resolvePageSource).mockResolvedValueOnce(source(null, { source_known: false }));
  await pageSource.navigate('/', false);
  expect(surface(nodes.at(-1))).toEqual(loading);

  vi.mocked(engine.resolvePageSource).mockResolvedValue(source('/site/home.md'));
  await pageSource.navigate('/', true);
  expect(surface(nodes.at(-1))).toEqual({ kind: 'content', sourcePath: '/site/home.md' });

  host.bus.emit('editor:source-pending', { pending: false, sourcePath: null });
  nodes.length = 0;
  await pageSource.navigate('/', true);
  expect(nodes).toEqual([]);
});

test('the native open bake reads as loading when bare, and as the answer it carried otherwise', () => {
  expect(surface(editorNodeFromQuery(new URLSearchParams()))).toEqual(loading);
  const generated = editorQueryFromNode({ sourcePath: null, isRoot: false, takeover: null });
  expect(surface(editorNodeFromQuery(new URLSearchParams(generated)))).toEqual(loading);
  expect(surface(editorNodeFromQuery(new URLSearchParams('source=Mira%20Vale.md&is_root=1'))))
    .toEqual({ kind: 'content', sourcePath: 'Mira Vale.md' });
});
