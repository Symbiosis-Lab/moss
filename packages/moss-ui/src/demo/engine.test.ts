import { afterEach, describe, expect, test, vi } from 'vitest';
import { demoTransport } from './engine';
import { Vault } from './vault';
import type { JsonValue } from '@symbiosis-lab/moss-ui';

const call = demoTransport(new Vault('/site', 'site', 'en'));

afterEach(() => vi.restoreAllMocks());

test('a command reaches the folder with its arguments in order', async () => {
  expect(await call('create_folder', { name: 'Poems', parentDir: '/site' })).toBe('/site/Poems');
});

test("a page's address is the one its build gave it, where the framing page has a build", async () => {
  const built = demoTransport(new Vault('/site', 'site', 'en'), undefined, (file) => file === 'My Page.md' ? '/my-page/' : null);
  expect(await built('resolve_url_for_file', { filePath: '/site/My Page.md' })).toBe('/my-page/');
  expect(await built('resolve_url_for_file', { filePath: '/site/new.md' })).toBeNull();
  expect(await built('resolve_expected_url_for_file', { filePath: '/site/new.md' })).toBeNull();
});

test("the folder's error is what the caller gets", async () => {
  await expect(call('get_file_info', { filePath: '/site/gone.md' })).rejects.toBe('No such file: /site/gone.md');
});

test('a command the demo does not answer fails with a warning, which check-docs-demo.mjs turns red on', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  await expect(call('get_all_pages', {})).rejects.toBe('Not available in this demo');
  expect(warn).toHaveBeenCalledWith('[demo] get_all_pages has no answer');
});

test('inside the docs window, a command the demo does not answer tells the window it needs the app', async () => {
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  const postMessage = vi.fn();
  vi.stubGlobal('window', { parent: { postMessage } });
  vi.stubGlobal('location', { origin: 'https://docs.example' });
  try {
    await expect(call('get_all_pages', {})).rejects.toBe('Not available in this demo');
  } finally {
    vi.unstubAllGlobals();
  }
  expect(postMessage).toHaveBeenCalledWith({ mossRefusal: { cmd: 'get_all_pages', kind: 'in-app' } }, 'https://docs.example');
});

// The cases and answers of crates/moss-build/src/editor/rename_plan/create_for_page_tests.rs, which
// the vault's pageDestination and createForPage follow.
describe('a new page or folder for a page lands where the app puts it', () => {
  const vault = (...files: [string, Record<string, JsonValue>?][]) => {
    const v = new Vault('/site', 'site', 'en');
    for (const [path, frontmatter] of files) v.seedFile(path, frontmatter ?? {}, 'x');
    return { v, send: demoTransport(v) };
  };
  const create = (send: ReturnType<typeof demoTransport>, page: string, kind: 'page' | 'folder', name: string) =>
    send('create_for_page', { page: `/site/${page}`, kind, name, frontmatter: {}, slot: null }) as Promise<{ path: string; reference: string }>;

  test("a folder's own page gets the new page in its folder", async () => {
    const { v, send } = vault(['notes/notes.md'], ['notes/Other.md']);
    expect(await create(send, 'notes/notes.md', 'page', 'Idea')).toMatchObject({ path: 'notes/Idea.md', reference: '[[Idea]]' });
    expect(Object.keys(v.texts()).sort()).toEqual(['notes/Idea.md', 'notes/Other.md', 'notes/notes.md']);
  });

  test("an index and a marked page are their folder's own page", async () => {
    const { send } = vault(['index.md'], ['docs/start.md', { home: true }]);
    expect(await send('page_destination', { page: '/site/index.md' })).toMatchObject({ becomes_folder: false });
    expect(await send('page_destination', { page: '/site/docs/start.md' })).toEqual({ dir: 'docs', becomes_folder: false });
  });

  test('a plain page becomes a folder, and the new page lands inside it', async () => {
    const { v, send } = vault(['index.md'], ['About.md']);
    expect(await create(send, 'About.md', 'page', 'Team')).toMatchObject({ path: 'About/Team.md' });
    expect(Object.keys(v.texts()).sort()).toEqual(['About/About.md', 'About/Team.md', 'index.md']);
  });

  test.each(['Essays', 'Essays.draft'])('a folder row makes %s with its own page', async (name) => {
    const { send } = vault(['index.md']);
    expect(await create(send, 'index.md', 'folder', name)).toMatchObject({ path: `${name}/${name}.md`, reference: `![[${name}/]]` });
  });
});

describe("the folder's pictures", () => {
  const v = new Vault('/site', 'site', 'en');
  v.seedFile('index.md', {}, 'x');
  v.seedPictures([{ name: 'Newton.jpg', width: 640, height: 490, size: 9 }, { name: 'The Tyger.jpg', width: 475, height: 640, size: 9 }]);
  const send = demoTransport(v);
  const offered = async (syntax: string, kinds: string[] | null, prefix = '') =>
    (await send('wikilink_completions', { prefix, fromFile: '/site/index.md', syntax, page: null, allowedKinds: kinds }) as { insert: string }[]).map((row) => row.insert);

  test('`![[` offers them, narrowed by what is typed, and a link does not', async () => {
    expect(await offered('embed', null)).toEqual(['Newton.jpg', 'The Tyger.jpg']);
    expect(await offered('embed', null, 'new')).toEqual(['Newton.jpg']);
    expect(await offered('embed', null, 'ind')).toEqual(['index']); // a page can be shown inside another
    expect(await offered('wikilink', null)).not.toContain('Newton.jpg');
    expect(await offered('inline', ['Image'])).toEqual(['Newton.jpg', 'The Tyger.jpg']);
  });

  test('one that is there resolves to its file and size, and another name does not', async () => {
    expect(await send('editor_resolve_asset', { target: 'Newton.jpg', fromFile: '/site/index.md' })).toMatchObject({ request_url: '/Newton.jpg', width: 640, height: 490 });
    expect(await send('editor_resolve_asset', { target: 'Absent.jpg', fromFile: '/site/index.md' })).toBeNull();
    const [found, absent] = await send('editor_resolve_references', { targets: [{ text: 'Newton.jpg', is_embed: true }, { text: 'Absent.jpg', is_embed: true }] }) as { kind: { kind: string } }[];
    expect([found.kind.kind, absent.kind.kind === 'image']).toEqual(['image', false]);
  });
});
