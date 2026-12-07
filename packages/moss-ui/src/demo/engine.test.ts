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
