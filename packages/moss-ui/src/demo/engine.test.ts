import { afterEach, expect, test, vi } from 'vitest';
import { demoTransport } from './engine';
import { Vault } from './vault';

const call = demoTransport(new Vault('/site', 'site', 'en'));

afterEach(() => vi.restoreAllMocks());

test('a command reaches the folder with its arguments in order', async () => {
  expect(await call('create_folder', { name: 'Poems', parentDir: '/site' })).toBe('/site/Poems');
});

test("the folder's error is what the caller gets", async () => {
  await expect(call('get_file_info', { filePath: '/site/gone.md' })).rejects.toBe('No such file: /site/gone.md');
});

test('a command the demo does not answer fails with a warning, which check-docs-demo.mjs turns red on', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  await expect(call('get_all_pages', {})).rejects.toBe('Not available in this demo');
  expect(warn).toHaveBeenCalledWith('[demo] get_all_pages has no answer');
});

test('a page that is not its folder\'s own page becomes a folder, and the new page lands inside it', async () => {
  const vault = new Vault('/site', 'site', 'en');
  vault.seedFile('About.md', { title: 'About' }, 'hi');
  const send = demoTransport(vault);
  expect(await send('page_destination', { page: '/site/About.md' })).toEqual({ dir: 'About', becomes_folder: true });
  const made = await send('create_for_page', { page: '/site/About.md', kind: 'page', name: 'The Lamb', frontmatter: {}, slot: null }) as { path: string; reference: string };
  expect(made).toMatchObject({ path: 'About/The Lamb.md', reference: '[[The Lamb]]' });
  expect(Object.keys(vault.texts()).sort()).toEqual(['About/About.md', 'About/The Lamb.md']);
});

test("a page that is its folder's own page gets the new page beside it, and a folder gets its own page", async () => {
  const vault = new Vault('/site', 'site', 'en');
  vault.seedFile('Poems/Poems.md', { title: 'Poems' }, 'hi');
  const send = demoTransport(vault);
  expect(await send('page_destination', { page: '/site/Poems/Poems.md' })).toEqual({ dir: 'Poems', becomes_folder: false });
  const made = await send('create_for_page', { page: '/site/Poems/Poems.md', kind: 'folder', name: 'Odes', frontmatter: {}, slot: null }) as { path: string; reference: string };
  expect(made).toMatchObject({ path: 'Poems/Odes/Odes.md', reference: '![[Odes/]]' });
});
