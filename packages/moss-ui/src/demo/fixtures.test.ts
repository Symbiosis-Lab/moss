import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from 'vitest';
import { folderOf, openProject, seedFrom } from './fixtures';

test.each(['en', 'zh-hant', 'zh-hans'])('%s opens a page with two older versions, each with its own text', (lang) => {
  const { vault, defaultOpenRel } = openProject(lang);
  const page = vault.parseFrontmatter(`${vault.root}/${defaultOpenRel}`);
  const list = vault.listVersions({ kind: 'site' }, null);
  if (page.status === 'error' || list.status === 'error') throw new Error('the project has no page to open');
  const texts = list.data.rows.map(({ id }) => {
    const version = vault.readVersion(id, defaultOpenRel);
    return version.status === 'ok' ? version.data.text : null;
  });
  expect(texts[0]).toBe(page.data.body);
  expect(new Set(texts).size).toBe(3);
});

test("each homepage's first page has a Description in its language that its text does not repeat", () => {
  const description = (lang: string, page: string) => {
    const text = openProject(lang).vault.texts()[page];
    const words = /^description: "(.+)"$/m.exec(text)![1];
    expect(text.split(words)).toHaveLength(2);
    return words;
  };
  expect(description('en', 'William Blake.md')).toBe('Poet and printmaker');
  expect(description('de', 'William Blake.md')).toBe('Dichter und Maler');
  expect(description('zh-hant', '八大山人.md')).toBe('明末清初的畫家、書法家');
  expect(description('zh-hans', '八大山人.md')).toBe('明末清初的画家、书法家');
});

test('a folder given as texts gives the same texts back, for the engine beside it to build', () => {
  const pages = { 'index.md': '---\ntitle: "Garden Journal"\n---\n\n# Garden Journal\n', 'posts/a.md': 'Just a body.\n' };
  expect(folderOf('Garden', pages, 'en').texts()).toEqual(pages);
});

test('a framing page\'s folder opens when it names a page it holds', () => {
  const seed = { name: 'site', pages: { 'index.md': '# Home\n' }, open: 'index.md' };
  expect(seedFrom({ __mossSeed: seed })).toEqual(seed);
  const withMenu = { ...seed, menu: [{ id: 'reset', label: 'Reset', run: () => {} }] };
  expect(seedFrom({ __mossSeed: withMenu })).toEqual(withMenu);
});

test.each([
  ['no seed', {}],
  ['a seed that is not a folder', { __mossSeed: 'site' }],
  ['a name that is a path', { __mossSeed: { name: '../x', pages: { 'a.md': '' }, open: 'a.md' } }],
  ['a page that is not text', { __mossSeed: { name: 'site', pages: { 'a.md': 1 }, open: 'a.md' } }],
  ['an open page it does not hold', { __mossSeed: { name: 'site', pages: { 'a.md': '' }, open: 'b.md' } }],
  ['an address book that is no function', { __mossSeed: { name: 'site', pages: { 'a.md': '' }, open: 'a.md', urlOf: {} } }],
  ['a menu row with nothing to run', { __mossSeed: { name: 'site', pages: { 'a.md': '' }, open: 'a.md', menu: [{ id: 'x', label: 'X' }] } }],
])('%s leaves the editor on its own project', (_, parent) => {
  expect(seedFrom(parent)).toBeUndefined();
});

test('a framing page on another origin leaves the editor on its own project', () => {
  const crossOrigin = new Proxy({}, { get() { throw new DOMException('Blocked a frame', 'SecurityError'); } });
  expect(seedFrom(crossOrigin)).toBeUndefined();
});

/** Width and height from a JPEG's frame header. */
function jpegSize(file: Buffer): [number, number] {
  for (let at = 2; ; at += 2 + file.readUInt16BE(at + 2)) if (file[at + 1] >= 0xc0 && file[at + 1] <= 0xc2) return [file.readUInt16BE(at + 7), file.readUInt16BE(at + 5)];
}

test.each([['en', 'blake'], ['de', 'blake'], ['zh-hant', 'zhuda'], ['zh-hans', 'zhuda']])('%s offers pictures that the homepage serves, at their real size', (lang, folder) => {
  const dir = join(import.meta.dirname, '../../../../site/home', folder, 'pictures');
  const { vault, pictureBase } = openProject(lang);
  expect(pictureBase).toBe(`/home/${folder}/pictures`);
  const names = vault.pictureTargets('').map((row) => row.insert);
  expect(names).toHaveLength(4);
  for (const name of names) {
    expect(existsSync(join(dir, name)), name).toBe(true);
    const file = readFileSync(join(dir, name)), asset = vault.resolveAsset(name)!;
    expect([name, asset.width, asset.height, asset.size_bytes]).toEqual([name, ...jpegSize(file), file.length]);
  }
  expect(readdirSync(dir).map((name) => name.normalize('NFC'))).toEqual(expect.arrayContaining(names));
});
