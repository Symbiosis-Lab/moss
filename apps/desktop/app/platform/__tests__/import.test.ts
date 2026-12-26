import { beforeEach, describe, expect, it, vi } from 'vitest';
import { commands } from '../../bindings';
import { inspectImportSource, startImport } from '../site-creation';

vi.mock('../../bindings', () => ({ commands: {
  recogniseImportSource: vi.fn(),
  startNativeImportTask: vi.fn(),
  prepareImportTarget: vi.fn(),
  openSiteIsEmpty: vi.fn(),
  startGhostImport: vi.fn(),
  pendingImportMembers: vi.fn(),
  discardImportMembers: vi.fn(),
  offerImport: vi.fn(),
} }));

beforeEach(() => vi.resetAllMocks());

describe('the desktop import entry', () => {

  it('never creates a destination or starts an import when recognition refuses the source', async () => {
    const refusal = { status: 'error' as const, error: { kind: 'failed' as const, message: 'Use an address without sign-in details.' } };
    vi.mocked(commands.recogniseImportSource).mockResolvedValue(refusal);
    expect(await startImport({
      source: 'https://user:password@example.com', typed: false, target: { kind: 'newFolder', path: '/sites/new' },
    })).toEqual({ status: 'error', error: { message: 'Use an address without sign-in details.', reported: false } });
    expect(commands.recogniseImportSource).toHaveBeenCalledWith('https://user:password@example.com', false);
    expect(commands.prepareImportTarget).not.toHaveBeenCalled();
    expect(commands.startNativeImportTask).not.toHaveBeenCalled();
  });

  it('words a private address a link filled in as the door, not the engine', async () => {
    vi.mocked(commands.recogniseImportSource).mockResolvedValue({ status: 'error', error: { kind: 'fromLink' } });
    await expect(inspectImportSource('http://192.168.1.5/', false)).rejects.toBe('This address came from a link. Type it to import it.');
  });

  it('preserves the native result and existing destination', async () => {
    vi.mocked(commands.recogniseImportSource).mockResolvedValue({
      status: 'ok', data: { kind: 'site', host: 'garden.example', title: null, admin: null, local: false },
    });
    const failure = { status: 'error' as const, error: { message: 'The site did not answer.', reported: true } };
    vi.mocked(commands.startNativeImportTask).mockResolvedValue(failure);
    const target = { kind: 'folder' as const, path: '/sites/garden' };
    expect(await startImport({ typed: true, source: 'https://garden.example', target })).toBe(failure);
    expect(commands.startNativeImportTask).toHaveBeenCalledWith('https://garden.example', target, false, true);
  });

  it('lets the door go once the folder is prepared, before the import ends', async () => {
    vi.mocked(commands.recogniseImportSource).mockResolvedValue({
      status: 'ok', data: { kind: 'site', host: 'garden.example', title: null, admin: null, local: false },
    });
    vi.mocked(commands.prepareImportTarget).mockResolvedValue({ status: 'ok', data: '/sites/new' });
    vi.mocked(commands.startNativeImportTask).mockReturnValue(new Promise(() => {}));
    const started = vi.fn();
    void startImport({ typed: true, source: 'https://garden.example', target: { kind: 'newFolder', path: '/sites/new' }, started });
    await vi.waitFor(() => expect(commands.startNativeImportTask).toHaveBeenCalled());
    expect(started).toHaveBeenCalledOnce();
    expect(vi.mocked(commands.prepareImportTarget).mock.invocationCallOrder[0]).toBeLessThan(started.mock.invocationCallOrder[0]);
  });

  it('takes the whole site into a new site folder and one page into an open folder', async () => {
    vi.mocked(commands.recogniseImportSource).mockResolvedValue({
      status: 'ok', data: { kind: 'site', host: 'garden.example', title: null, admin: null, local: false },
    });
    vi.mocked(commands.prepareImportTarget).mockResolvedValue({ status: 'ok', data: '/sites/new' });
    await startImport({ typed: true, source: 'https://garden.example', target: { kind: 'newFolder', path: '/sites/new' } });
    expect(vi.mocked(commands.startNativeImportTask).mock.calls[0][2]).toBe(true);
    await startImport({ typed: true, source: 'https://garden.example', target: { kind: 'folder', path: '/sites/garden' } });
    expect(vi.mocked(commands.startNativeImportTask).mock.calls[1][2]).toBe(false);
  });
});

it('waits for guarded creation AND window opening, then imports into the returned folder', async () => {
  vi.mocked(commands.recogniseImportSource).mockResolvedValue({ status: 'ok', data: { kind: 'site', host: 'example.com', title: null, admin: null, local: false } });
  let opened!: (value: Awaited<ReturnType<typeof commands.prepareImportTarget>>) => void;
  vi.mocked(commands.prepareImportTarget).mockReturnValue(new Promise((resolve) => { opened = resolve; }));
  const task = startImport({ typed: true, source: 'https://example.com', target: { kind: 'newFolder', path: '/sites/proposed' } });
  await vi.waitFor(() => expect(commands.prepareImportTarget).toHaveBeenCalledWith('https://example.com', { kind: 'newFolder', path: '/sites/proposed' }));
  expect(commands.startNativeImportTask).not.toHaveBeenCalled();
  opened({ status: 'ok', data: '/actual/opened/folder' });
  await task;
  expect(commands.startNativeImportTask).toHaveBeenCalledExactlyOnceWith('https://example.com', { kind: 'folder', path: '/actual/opened/folder' }, true, true);
});

it.each(['refused', 'window open failed'])('does not import after preparation %s', async (error) => {
  vi.mocked(commands.recogniseImportSource).mockResolvedValue({ status: 'ok', data: { kind: 'site', host: 'example.com', title: null, admin: null, local: false } });
  vi.mocked(commands.prepareImportTarget).mockResolvedValue({ status: 'error', error });
  expect(await startImport({ typed: true, source: 'https://example.com', target: { kind: 'newFolder', path: '/sites/new' } }))
    .toEqual({ status: 'error', error: { message: error, reported: false } });
  expect(commands.startNativeImportTask).not.toHaveBeenCalled();
});

it('propagates a preparation transport failure without importing', async () => {
  vi.mocked(commands.recogniseImportSource).mockResolvedValue({ status: 'ok', data: { kind: 'site', host: 'example.com', title: null, admin: null, local: false } });
  vi.mocked(commands.prepareImportTarget).mockRejectedValue(new Error('window unavailable'));
  await expect(startImport({ typed: true, source: 'https://example.com', target: { kind: 'newFolder', path: '/sites/new' } })).rejects.toThrow('window unavailable');
  expect(commands.startNativeImportTask).not.toHaveBeenCalled();
});

const ghost = { kind: 'ghost' as const, host: 'writer.example', title: null, admin: 'https://writer.ghost.io/ghost/', local: false };
const folder = { kind: 'folder' as const, path: '/actual/site' };

it('opens Ghost sign-in only after the new folder is ready, at the admin the door showed', async () => {
  vi.mocked(commands.prepareImportTarget).mockResolvedValue({ status: 'ok', data: '/actual/site' });
  vi.mocked(commands.pendingImportMembers).mockResolvedValue({ status: 'ok', data: null });
  const result = { status: 'error' as const, error: { message: 'Import cancelled because the folder changed.', reported: false } };
  vi.mocked(commands.startGhostImport).mockResolvedValue(result);
  expect(await startImport({ typed: true, source: 'https://writer.example', target: { kind: 'newFolder', path: '/suggested/site' }, recognised: ghost })).toBe(result);
  expect(commands.recogniseImportSource).not.toHaveBeenCalled();
  expect(commands.startGhostImport).toHaveBeenCalledExactlyOnceWith('https://writer.example', '/actual/site', 'https://writer.ghost.io/ghost/', true);
  expect(commands.startNativeImportTask).not.toHaveBeenCalled();
  expect(vi.mocked(commands.prepareImportTarget).mock.invocationCallOrder[0]).toBeLessThan(vi.mocked(commands.startGhostImport).mock.invocationCallOrder[0]);
});

it('takes the public page of a Ghost site into an open site, without a sign-in or readers', async () => {
  vi.mocked(commands.pendingImportMembers).mockResolvedValue({ status: 'ok', data: null });
  await startImport({ typed: true, source: 'https://writer.example', target: folder, recognised: ghost });
  expect(commands.startNativeImportTask).toHaveBeenCalledExactlyOnceWith('https://writer.example', folder, false, true);
  expect(commands.startGhostImport).not.toHaveBeenCalled();
  expect(commands.pendingImportMembers).not.toHaveBeenCalled();
});

it('signs in and takes the whole Ghost site, readers too, when it starts a still empty site', async () => {
  vi.mocked(commands.openSiteIsEmpty).mockResolvedValue(true);
  vi.mocked(commands.pendingImportMembers).mockResolvedValue({ status: 'ok', data: null });
  await startImport({ typed: true, source: 'https://writer.example', target: folder, startsSite: true, recognised: ghost });
  expect(commands.startGhostImport).toHaveBeenCalledExactlyOnceWith('https://writer.example', '/actual/site', 'https://writer.ghost.io/ghost/', true);
  expect(commands.startNativeImportTask).not.toHaveBeenCalled();
});

it('takes one page when the site it was to start has files by now', async () => {
  vi.mocked(commands.openSiteIsEmpty).mockResolvedValue(false);
  await startImport({ typed: true, source: 'https://writer.example', target: folder, startsSite: true, recognised: ghost });
  expect(commands.startNativeImportTask).toHaveBeenCalledExactlyOnceWith('https://writer.example', folder, false, true);
  expect(commands.startGhostImport).not.toHaveBeenCalled();
});

describe('readers an earlier import left waiting', () => {
  beforeEach(() => {
    vi.mocked(commands.pendingImportMembers).mockResolvedValue({ status: 'ok', data: { id: 'list-1', readers: 12, needs_sign_in: false, withdrawals: 0 } });
    vi.mocked(commands.prepareImportTarget).mockResolvedValue({ status: 'ok', data: '/actual/site' });
    vi.mocked(commands.discardImportMembers).mockResolvedValue({ status: 'ok', data: null });
  });

  it('are asked about before the folder is prepared, and Discard clears them then signs in', async () => {
    const waiting = vi.fn(async () => 'discard' as const);
    await startImport({ typed: true, source: 'https://writer.example', target: { kind: 'newFolder', path: '/chosen/site' }, recognised: ghost, waiting });
    expect(commands.pendingImportMembers).toHaveBeenCalledExactlyOnceWith('/chosen/site');
    expect(waiting).toHaveBeenCalledExactlyOnceWith(12);
    expect(vi.mocked(waiting).mock.invocationCallOrder[0]).toBeLessThan(vi.mocked(commands.prepareImportTarget).mock.invocationCallOrder[0]);
    expect(commands.discardImportMembers).toHaveBeenCalledExactlyOnceWith('/chosen/site', 'list-1');
    expect(commands.startGhostImport).toHaveBeenCalledExactlyOnceWith('https://writer.example', '/actual/site', ghost.admin, true);
    expect(vi.mocked(commands.discardImportMembers).mock.invocationCallOrder[0]).toBeLessThan(vi.mocked(commands.startGhostImport).mock.invocationCallOrder[0]);
  });

  it('stay when the public site is chosen', async () => {
    await startImport({ typed: true, source: 'https://writer.example', target: { kind: 'newFolder', path: '/chosen/site' }, recognised: ghost, waiting: async () => 'public' });
    expect(commands.startNativeImportTask).toHaveBeenCalledExactlyOnceWith('https://writer.example', { kind: 'folder', path: '/actual/site' }, true, true);
    expect(commands.discardImportMembers).not.toHaveBeenCalled();
    expect(commands.startGhostImport).not.toHaveBeenCalled();
  });

  it('send the import of a still empty site to the File menu, and nothing is imported without a word', async () => {
    vi.mocked(commands.openSiteIsEmpty).mockResolvedValue(true);
    const result = await startImport({ typed: true, source: 'https://writer.example', target: folder, startsSite: true, recognised: ghost });
    expect(commands.offerImport).toHaveBeenCalledExactlyOnceWith('https://writer.example', true);
    expect(result).toMatchObject({ status: 'error', error: { reported: true } });
    expect(commands.startNativeImportTask).not.toHaveBeenCalled();
    expect(commands.startGhostImport).not.toHaveBeenCalled();
    expect(commands.discardImportMembers).not.toHaveBeenCalled();
  });

  it('stop everything when the question is dismissed', async () => {
    const result = await startImport({ typed: true, source: 'https://writer.example', target: { kind: 'newFolder', path: '/chosen/site' }, recognised: ghost, waiting: async () => null });
    expect(result.status).toBe('error');
    expect(commands.discardImportMembers).not.toHaveBeenCalled();
    expect(commands.startGhostImport).not.toHaveBeenCalled();
    expect(commands.prepareImportTarget).not.toHaveBeenCalled();
    expect(commands.startNativeImportTask).not.toHaveBeenCalled();
  });
});
