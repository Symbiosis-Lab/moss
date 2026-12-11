import { describe, test, expect, vi } from 'vitest';
import { showAck } from '../../shared/ui/toast/toast-manager';
import { createForPage, type CreateForPageDeps, type CreatedForPage } from '../create-for-page';

const summary = { moved: [], edited_link_count: 0, edited_pages: [], skipped_pages: [], in_cloud_pages: [], undo_id: 'u1' };

function deps(over: Partial<CreateForPageDeps> & { becomes?: boolean; dir?: string; siblings?: string[] } = {}) {
  const calls: string[] = [];
  const created: CreatedForPage = { path: 'x', reference: '[[Idea]]', summary };
  const d: CreateForPageDeps = {
    projectRoot: () => '/site',
    destination: async () => ({ status: 'ok', data: { dir: over.dir ?? 'notes', becomes_folder: over.becomes ?? false } }),
    listDirectory: async () => ({ status: 'ok', data: (over.siblings ?? []).map((name) => ({ name })) }),
    create: vi.fn(async () => { calls.push('create'); return { status: 'ok' as const, data: created }; }),
    moveThroughTree: vi.fn(async (_f, _t, run, onDone) => { calls.push('move'); const r = await run(); if (r.status === 'ok') onDone(r.data); }),
    refreshTree: vi.fn(async () => { calls.push('refresh'); }),
    undo: vi.fn(async () => {}),
    ...over,
  };
  return { d, calls };
}

vi.mock('../../shared/ui/toast/toast-manager', () => ({ showAck: vi.fn() }));

describe('createForPage', () => {
  test('a page in its folder own page is created in that folder, without moving anything', async () => {
    const { d, calls } = deps();
    const out = await createForPage(d, 'notes/notes.md', 'page', 'Idea');
    expect(out.reference).toBe('[[Idea]]');
    expect(d.create).toHaveBeenCalledWith(expect.objectContaining({ page: '/site/notes/notes.md', kind: 'page', name: 'Idea.md', frontmatter: {} }));
    expect(calls).toEqual(['create', 'refresh']);
    expect(d.moveThroughTree).not.toHaveBeenCalled();
  });

  test('a plain page is moved into its new folder through the tree and says so with an Undo', async () => {
    const { d, calls } = deps({ becomes: true, dir: 'About' });
    await createForPage(d, 'About.md', 'page', 'Team');
    expect(d.moveThroughTree).toHaveBeenCalledWith('About.md', 'About/About.md', expect.any(Function), expect.any(Function));
    expect(calls).toEqual(['move', 'create']);
    expect(showAck).toHaveBeenCalledWith('About is now a folder', expect.objectContaining({ actions: [expect.objectContaining({ label: 'Undo' })] }));
  });

  test('a folder is named as typed', async () => {
    const { d } = deps();
    await createForPage(d, 'notes/notes.md', 'folder', ' Essays ');
    expect(d.create).toHaveBeenCalledWith(expect.objectContaining({ kind: 'folder', name: 'Essays' }));
  });

  test('a folder of dated pages gets a dated name and the title in frontmatter, unless the name is exact', async () => {
    const dated = ['2026-01-01-a.md', '2026-01-02-b.md'];
    const { d } = deps({ siblings: dated });
    await createForPage(d, 'notes/notes.md', 'page', 'Idea');
    expect(d.create).toHaveBeenCalledWith(expect.objectContaining({ name: expect.stringMatching(/^\d{4}-\d{2}-\d{2}-idea\.md$/), frontmatter: { title: 'Idea' } }));
    const exact = deps({ siblings: dated });
    await createForPage(exact.d, 'notes/notes.md', 'page', 'Idea', { exact: true });
    expect(exact.d.create).toHaveBeenCalledWith(expect.objectContaining({ name: 'Idea.md', frontmatter: {} }));
  });

  test('a move that never runs the create fails plainly instead of reading a page that was not made', async () => {
    const { d } = deps({ becomes: true, dir: 'About', moveThroughTree: async () => {} });
    await expect(createForPage(d, 'About.md', 'page', 'Team')).rejects.toThrow('The page was not created');
  });

  test('an engine refusal throws and leaves the tree alone', async () => {
    const { d } = deps({ create: async () => ({ status: 'error', error: 'nope' }) });
    await expect(createForPage(d, 'notes/notes.md', 'page', 'Idea')).rejects.toThrow('nope');
    expect(d.refreshTree).not.toHaveBeenCalled();
  });
});
