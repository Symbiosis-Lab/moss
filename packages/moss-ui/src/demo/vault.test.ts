import { beforeEach, describe, expect, test } from 'vitest';
import type { EngineResult, TreeNode } from '@symbiosis-lab/moss-ui';
import { parseFlatFrontmatter, Vault } from './vault';

const POST = '/site/posts/first.md';
let v: Vault;

const data = <T>(result: EngineResult<T>): T => {
  if (result.status === 'error') throw new Error(result.error);
  return result.data;
};

beforeEach(() => {
  v = new Vault('/site', 'site', 'en');
  v.seedFile('posts/first.md', { title: 'First', date: '2020-01-01', layout: 'article' }, 'hello');
});

describe("the demo's folder", () => {
  test('its texts are what the page preview reads, saves included', () => {
    v.saveEditorContent(POST, { title: 'First: "one"', date: '2020-01-01', nav: true }, 'hello\nA new line.');
    const text = v.texts()['posts/first.md'];
    expect(parseFlatFrontmatter(text)).toEqual({
      frontmatter: { title: 'First: "one"', date: '2020-01-01', nav: true },
      body: 'hello\nA new line.',
      has_frontmatter: true,
    });
  });

  test('a rename says what moved, and Undo puts it back', () => {
    const renamed = data(v.renameEntryWithRefs(POST, '/site/posts/second.md'));
    expect(renamed.moved).toEqual([{ old_path: POST, new_path: '/site/posts/second.md', is_dir: false }]);
    expect(v.getFileInfo(POST).status).toBe('error');

    expect(data(v.undoRename(renamed.undo_id!)).restored_files).toEqual([POST]);
    expect(v.getFileInfo(POST).status).toBe('ok');
    expect(v.undoRename('unknown').status).toBe('error');
  });

  test('a page moves into another folder', () => {
    v.createFolder('/site', 'archive');
    expect(data(v.moveEntries([POST], '/site/archive')).moved).toEqual([{ old_path: POST, new_path: '/site/archive/first.md', is_dir: false }]);
    expect(v.getFileInfo('/site/archive/first.md').status).toBe('ok');
  });

  test('a page dropped on the folder it is in keeps its name', () => {
    expect(data(v.moveEntries([POST], '/site/posts')).moved).toEqual([]);
    expect(v.getFileInfo(POST).status).toBe('ok');
  });

  test('a page selected with its folder travels inside it', () => {
    v.createFolder('/site', 'archive');
    expect(data(v.moveEntries([POST, '/site/posts'], '/site/archive')).moved).toEqual([{ old_path: '/site/posts', new_path: '/site/archive/posts', is_dir: true }]);
    expect(v.getFileInfo('/site/archive/posts/first.md').status).toBe('ok');
  });

  test('two pages of one name both move, the second with a number', () => {
    v.seedFile('notes/first.md', {}, 'other');
    v.createFolder('/site', 'archive');
    const moved = data(v.moveEntries([POST, '/site/notes/first.md'], '/site/archive')).moved.map((m) => m.new_path);
    expect(moved).toEqual(['/site/archive/first.md', '/site/archive/first-2.md']);
  });

  test.each([
    ['a folder dropped on itself', '/site/posts', '/site/posts'],
    ['a folder dropped inside itself', '/site/posts', '/site/posts/drafts'],
    ['a page that is gone', '/site/posts/gone.md', '/site/archive'],
  ])('%s is refused, and nothing of its batch moves', (_what, path, target) => {
    v.createFolder('/site', 'archive');
    v.createFolder('/site/posts', 'drafts');
    v.seedFile('loose.md', {}, '');
    expect(v.moveEntries(['/site/loose.md', path], target).status).toBe('error');
    expect(v.getFileInfo('/site/loose.md').status).toBe('ok');
    expect(v.getFileInfo(POST).status).toBe('ok');
  });

  test('a page made from a template keeps its settings and not its name', () => {
    const id = data(v.createTemplate(POST, 'Post', false));
    const made = data(v.instantiateTemplate(id, '/site/posts', 'Third'));
    const { frontmatter, body } = data(v.parseFrontmatter(made));
    expect(frontmatter).toMatchObject({ layout: 'article' });
    expect(frontmatter).not.toMatchObject({ title: 'First' });
    expect(frontmatter).not.toHaveProperty('date', '2020-01-01');
    expect(body).toContain('hello');
  });

  test("a folder's home is its index page before a page named as the folder, and the root takes no other page", () => {
    const homes = (folder: Vault) => {
      const at = (node: TreeNode): string[] => [...(node.is_home ? [node.path] : []), ...(node.children ?? []).flatMap(at)];
      return at(data(folder.listTree()));
    };
    expect(homes(v)).toEqual(['/site/posts/first.md']);
    v.seedFile('about.md', {}, '');
    expect(homes(v)).toEqual(['/site/posts/first.md']);
    v.seedFile('index.md', {}, '');
    v.seedFile('posts/posts.md', {}, '');
    v.seedFile('posts/readme.md', {}, '');
    expect(homes(v).sort()).toEqual(['/site/index.md', '/site/posts/readme.md']);
    expect(v.position('/site/index.md')).toBe('home');
    expect(v.urlOf('/site/index.md')).toBe('/');
  });

  test('an outside link resolves to its own address', () => {
    expect(v.resolveReference('https://example.com/a', false).kind).toEqual({ kind: 'external', data: { url: 'https://example.com/a' } });
  });

  test("a page named as its folder is its home however the name is cased or spaced", () => {
    v.seedFile('Old Roses/aaa.md', {}, '');
    v.seedFile('Old Roses/old-roses.md', {}, '');
    expect(v.position('/site/Old Roses/old-roses.md')).toBe('folder');
    expect(data(v.pageDestination('/site/Old Roses/old-roses.md')).becomes_folder).toBe(false);
  });

  test("the site's home shows no heading over its text; a folder's own page does, unless its text has one", () => {
    expect(v.headingState('/site/index.md', { title: 'Garden' })).toMatchObject({ visible: false, text: 'Garden' });
    expect(v.headingState('/site/posts/posts.md', {}).visible).toBe(true);
    v.seedFile('posts/posts.md', {}, 'Intro\n\n# Posts\n');
    expect(v.headingState('/site/posts/posts.md', {}).visible).toBe(false);
    expect(v.headingState('/site/posts/start.md', { home: true }).visible).toBe(false);
    expect(v.headingState(POST, { title: 'First' })).toMatchObject({ visible: true, text: 'First' });
  });

  test("the tree lists a folder in the site's order: home, then newest first, then by title", () => {
    for (const [path, frontmatter] of [['pages.md', { title: 'All Pages' }], ['about.md', { title: 'About' }], ['index.md', {}], ['posts/later.md', { date: '2021-01-01' }], ['posts/posts.md', {}]] as const) v.seedFile(path, frontmatter, '');
    const root = data(v.listTree());
    expect(root.children!.map((c) => c.name)).toEqual(['index.md', 'about.md', 'pages.md', 'posts']);
    expect(root.children![3].children!.map((c) => c.name)).toEqual(['posts.md', 'later.md', 'first.md']);
  });

  test.each(['Poems', 'Poems.draft', 'Poems.2'])('a home page keeps the whole folder name %s', (name) => {
    const dir = data(v.createFolder('/site', name));
    const url = v.urlOf(dir);
    const bare = v.pageSource(url);
    expect(bare.source_path).toBeNull();
    expect(bare.takeover?.files).toEqual([{ dir, name: `${name}.md`, frontmatter: { home: true } }]);
    data(v.createFiles(bare.takeover!.files));
    expect(v.pageSource(url).source_path).toBe(`${dir}/${name}.md`);
  });

  test('restoring a version brings its text back and keeps the present text as a version', () => {
    v.seedVersions('posts/first.md', [{ publishedAt: '2020-01-01T00:00:00Z', trigger: 'publish', label: null, body: 'draft' }]);
    const oldest = data(v.listVersions({ kind: 'site' }, null)).rows.at(-1)!;
    const { undo_id } = data(v.restoreVersion(oldest.id));
    expect(data(v.parseFrontmatter(POST)).body).toBe('draft');
    expect(data(v.readVersion(undo_id!, 'posts/first.md')).text).toBe('hello');
  });
});
