import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { openListPane, type ListPane, type ListPaneOptions } from '../list-pane';

const { showToast } = vi.hoisted(() => ({ showToast: vi.fn() }));
vi.mock('../../../shared/ui/toast/toast-manager', () => ({ showToast, removeToastById: vi.fn() }));
vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });

const ok = <T>(data: T) => ({ status: 'ok' as const, data });
const parsed = (body: string, hash: string) => ok({ frontmatter: {}, body, hash });

let engine: { [k: string]: ReturnType<typeof vi.fn> };
let host: HTMLElement;
let page: HTMLElement;
let pane: ListPane | null;
const openPage = vi.fn();
const onBack = vi.fn();
const onDeleted = vi.fn();
const savePage = vi.fn(async () => true);

beforeEach(() => {
  vi.clearAllMocks();
  document.body.innerHTML = '<div id="cm"><div class="page"><button>chip</button></div></div>';
  host = document.getElementById('cm')!;
  page = host.querySelector('.page')!;
  engine = {
    parseFrontmatter: vi.fn(async () => parsed('email\nann@example.org\n', 'h1')),
    saveEditorContent: vi.fn(async () => ok({ status: 'saved', hash: 'h2' })),
    checkList: vi.fn(async () => ok({ header: 'row', emailColumn: 0, people: 1, rows: [], unusable: null })),
    readLists: vi.fn(async () => ok({ lists: [{ name: '申请人', key: '申请人', people: 1, pages: ['apply.md'] }], refused: [] })),
    createList: vi.fn(async () => ok(null)),
    deleteList: vi.fn(async () => ok({ deleted: true, pages: [] })),
  };
  pane = null;
});
afterEach(() => {
  pane?.close();
  document.querySelectorAll('.moss-modal, .moss-modal-backdrop, .ctx-menu').forEach((n) => n.remove());
});

async function open(): Promise<ListPane> {
  pane = await openListPane({
    host, name: '申请人', pageTitle: 'Apply', projectRoot: '/site', engine, openPage, onBack, onDeleted, savePage, stale: () => false,
  } as unknown as ListPaneOptions);
  return pane!;
}
const type = (p: ListPane, text: string) => p.view().dispatch({ changes: { from: p.view().state.doc.length, insert: text } });
const notUsed = () => engine.readLists.mockResolvedValue(ok({ lists: [{ name: '申请人', key: '申请人', people: 1, pages: [] }], refused: [] }));
const settle = () => new Promise((r) => setTimeout(r, 0));
const dialog = () => document.querySelector<HTMLElement>('.moss-modal--delete-confirm');
const press = (action: string) => dialog()!.querySelector<HTMLElement>(`[data-action="${action}"]`)!.click();
/** Delete, from the list's "⋯" menu. */
async function askDelete(): Promise<void> {
  host.querySelector<HTMLElement>('.moss-list-more')!.click();
  document.querySelector<HTMLElement>('.ctx-menu [data-action="delete-list"]')!.click();
  await vi.waitFor(() => expect(dialog()).not.toBeNull());
}
const saves = () => engine.saveEditorContent.mock.calls;

describe('a list over its page', () => {
  it('is titled by its name, leads back to the page by its title, and leaves the page in place under it', async () => {
    const p = await open();
    expect(host.querySelector('.moss-list-pane h2')!.textContent).toBe('申请人');
    expect(host.querySelector('.moss-list-back')!.textContent).toContain('Apply');
    expect(page.isConnected).toBe(true);
    expect(page.inert).toBe(true);
    host.querySelector<HTMLElement>('.moss-list-back')!.click();
    expect(onBack).toHaveBeenCalledOnce();
    p.close();
    expect(page.inert).toBe(false);
    expect(host.querySelector('.moss-list-pane')).toBeNull();
  });

  it('does not open over a page the author has already left', async () => {
    pane = await openListPane({
      host, name: 'x', pageTitle: '', projectRoot: '/site', engine, openPage, onBack, stale: () => true,
    } as unknown as ListPaneOptions);
    expect(pane).toBeNull();
    expect(page.inert).toBeFalsy();
  });

  it('says so and stays on the page when the list cannot be read', async () => {
    engine.parseFrontmatter.mockResolvedValue({ status: 'error', error: 'boom' });
    expect(await open()).toBeNull();
    expect(showToast).toHaveBeenCalledOnce();
    expect(host.querySelector('.moss-list-pane')).toBeNull();
  });

  it('saves what was typed, once, on the text it was read from', async () => {
    const p = await open();
    expect(await p.save()).toBe(true);
    expect(saves()).toHaveLength(0);
    type(p, 'bo@example.org\n');
    expect(await p.save()).toBe(true);
    expect(saves()).toEqual([['/site/.moss/lists/申请人.csv', {}, 'email\nann@example.org\nbo@example.org\n', 'h1', false, []]]);
    expect(await p.save()).toBe(true);
    expect(saves()).toHaveLength(1);
  });

  it('keeps both sides when another program changed the file, and saves on the new text', async () => {
    const p = await open();
    engine.saveEditorContent.mockResolvedValueOnce(ok({
      status: 'conflict', disk: { frontmatter: {}, body: 'email\nzed@example.org\nann@example.org\n', hash: 'h9' },
    }));
    type(p, 'bo@example.org\n');
    expect(await p.save()).toBe(true);
    const last = saves().at(-1)!;
    expect(last[2]).toContain('zed@example.org');
    expect(last[2]).toContain('bo@example.org');
    expect(last[3]).toBe('h9');
  });

  it('makes the file again when it left while the list was open', async () => {
    const p = await open();
    engine.saveEditorContent.mockResolvedValueOnce(ok({ status: 'gone' }));
    engine.parseFrontmatter.mockResolvedValue(parsed('email\n', 'h5'));
    type(p, 'bo@example.org\n');
    expect(await p.save()).toBe(true);
    expect(engine.createList).toHaveBeenCalledWith('申请人');
    expect(saves().at(-1)!.slice(2, 4)).toEqual(['email\nann@example.org\nbo@example.org\n', 'h5']);
  });

  it('reports a save that failed, and tries again when asked', async () => {
    const p = await open();
    engine.saveEditorContent.mockResolvedValueOnce({ status: 'error', error: 'disk full' });
    type(p, 'bo@example.org\n');
    expect(await p.save()).toBe(false);
    expect(await p.save()).toBe(true);
  });

  const overlap = (body: string) => {
    engine.saveEditorContent
      .mockResolvedValueOnce(ok({ status: 'conflict', disk: { frontmatter: {}, body, hash: 'h9' } }))
      .mockResolvedValueOnce(ok({ status: 'saved', hash: 'h10', displaced: 'v1' }));
  };
  const bothAppend = (theirs: string) => overlap(`email\nann@example.org\n${theirs}`);

  it('names the rows of another program that gave way to hers, until she has read it', async () => {
    const p = await open();
    bothAppend('zed@example.org\n');
    type(p, 'bo@example.org\n');
    expect(await p.save()).toBe(true);
    expect(saves().at(-1)![2]).not.toContain('zed@example.org');
    expect(showToast).toHaveBeenCalledOnce();
    const [toast, options] = showToast.mock.calls[0];
    expect(toast.what).toContain('申请人');
    expect(toast.what).toContain('zed@example.org');
    expect(toast.what).not.toContain('ann@example.org');
    expect(options).toMatchObject({ persistent: true });
  });

  it('names an address another program removed that her edit below it put back', async () => {
    engine.parseFrontmatter.mockResolvedValue(parsed('email,note\nann@example.org,\nBob@example.org,\n', 'h1'));
    const p = await open();
    overlap('email,note\nann@example.org,asked by bob@example.org\n');
    type(p, 'cy@example.org,\n');
    expect(await p.save()).toBe(true);
    expect(saves().at(-1)![2]).toContain('Bob@example.org');
    const notice = showToast.mock.calls.find(([toast]) => toast.what.includes('removed'))!;
    expect(notice[0].what).toContain('申请人');
    expect(notice[0].what).toContain('bob@example.org');
    expect(notice[0].what).not.toMatch(/ann@|cy@/);
    expect(notice[1]).toMatchObject({ persistent: true });
  });

  it('does not call an address removed when only another cell of its row changed', async () => {
    engine.parseFrontmatter.mockResolvedValue(parsed('email,note\nbob@example.org,\n', 'h1'));
    const p = await open();
    overlap('email,note\nBOB@example.org,paid\n');
    type(p, 'cy@example.org,\n');
    expect(await p.save()).toBe(true);
    expect(showToast.mock.calls.filter(([toast]) => toast.what.includes('removed'))).toEqual([]);
  });

  it.each<[string, () => void]>([
    ['the save fails', () => engine.saveEditorContent.mockResolvedValue({ status: 'error', error: '/site/.moss/lists: denied' })],
    ['the save throws', () => engine.saveEditorContent.mockRejectedValue(new Error('gone away'))],
    ['the file is gone and cannot be made again', () => {
      engine.saveEditorContent.mockResolvedValue(ok({ status: 'gone' }));
      engine.createList.mockResolvedValue({ status: 'error', error: 'no' });
    }],
    ['another program never stops writing', () => engine.saveEditorContent.mockResolvedValue(ok({
      status: 'conflict', disk: { frontmatter: {}, body: 'email\nzed@example.org\nann@example.org\n', hash: 'h9' },
    }))],
  ])('says once that the list is not saved when %s', async (_, fail) => {
    const p = await open();
    fail();
    type(p, 'bo@example.org\n');
    expect(await p.leave()).toBe(false);
    expect(showToast).toHaveBeenCalledOnce();
    const { what } = showToast.mock.calls[0][0];
    expect(what).toContain('“申请人” could not be saved');
    expect(what).not.toContain('.moss');
  });

  it('adds no second notice when the engine would not write over another edit', async () => {
    const p = await open();
    engine.saveEditorContent.mockResolvedValue(ok({ status: 'not-kept' }));
    type(p, 'bo@example.org\n');
    expect(await p.leave()).toBe(false);
    expect(showToast).toHaveBeenCalledOnce();
  });

  it('saves the cell still being typed in when the list is left', async () => {
    const p = await open();
    const cell = [...host.querySelectorAll<HTMLElement>('.moss-list-pane td')].find((c) => c.textContent === 'ann@example.org')!;
    cell.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    const input = host.querySelector<HTMLInputElement>('.moss-list-pane td input, .moss-list-pane td textarea')!;
    input.value = 'ann@example.net';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    expect(await p.leave()).toBe(true);
    expect(saves().at(-1)![2]).toBe('email\nann@example.net\n');
  });

  it('undoes its own text, and leaves an open cell to its own undo', async () => {
    const p = await open();
    type(p, 'bo@example.org\n');
    expect(p.history('undo')).toBe(true);
    expect(p.view().state.doc.toString()).toBe('email\nann@example.org\n');
    p.history('redo');
    expect(p.view().state.doc.toString()).toContain('bo@example.org');
    const input = p.el.appendChild(document.createElement('input'));
    input.focus();
    expect(p.history('undo')).toBe(false);
  });

  it('refuses to delete a list a page is for, and names the page with a way to it', async () => {
    await open();
    await askDelete();
    expect(dialog()!.textContent).toContain('“申请人” is in use');
    expect(dialog()!.textContent).toContain('Change who can read this page first:');
    expect(dialog()!.querySelector('[data-action="trash"]')).toBeNull();
    const link = dialog()!.querySelector<HTMLAnchorElement>('a[data-page="apply.md"]')!;
    expect(link.textContent).toBe('apply');
    link.click();
    expect(openPage).toHaveBeenCalledWith('apply.md');
    expect(dialog()).toBeNull();
    expect(engine.deleteList).not.toHaveBeenCalled();
    expect(onDeleted).not.toHaveBeenCalled();
  });

  it('asks first, saves what is pending before it asks, and then deletes', async () => {
    notUsed();
    const p = await open();
    type(p, 'bo@example.org\n');
    await askDelete();
    expect(savePage).toHaveBeenCalledOnce();
    expect(saves()).toHaveLength(1);
    expect(engine.deleteList).not.toHaveBeenCalled();
    press('trash');
    await vi.waitFor(() => expect(onDeleted).toHaveBeenCalledOnce());
    expect(engine.deleteList).toHaveBeenCalledWith('申请人');
  });

  it('keeps the list when the question is cancelled', async () => {
    notUsed();
    await open();
    await askDelete();
    press('cancel');
    await settle();
    expect(engine.deleteList).not.toHaveBeenCalled();
    expect(host.querySelector('.moss-list-pane')).not.toBeNull();
  });

  it('never writes a deleted list again, which would bring it back', async () => {
    notUsed();
    const p = await open();
    let answer!: (r: unknown) => void;
    engine.deleteList.mockReturnValue(new Promise((r) => { answer = r; }));
    await askDelete();
    press('trash');
    type(p, 'late@example.org\n');
    expect(await p.save()).toBe(true);
    answer(ok({ deleted: true, pages: [] }));
    await vi.waitFor(() => expect(onDeleted).toHaveBeenCalledOnce());
    expect(await p.leave()).toBe(true);
    expect(saves()).toHaveLength(0);
  });

  it('says why a delete failed, and saves again what was typed meanwhile', async () => {
    notUsed();
    const p = await open();
    engine.deleteList.mockResolvedValue({ status: 'error', error: 'no Trash here' });
    await askDelete();
    press('trash');
    type(p, 'late@example.org\n');
    await vi.waitFor(() => expect(saves()).toHaveLength(1));
    expect(showToast).toHaveBeenCalledWith(expect.objectContaining({ what: 'no Trash here' }));
    expect(onDeleted).not.toHaveBeenCalled();
  });

  it('shows the refusal when a page took the list while the question was open', async () => {
    notUsed();
    await open();
    engine.deleteList.mockResolvedValue(ok({ deleted: false, pages: ['a.md', 'b.md'] }));
    await askDelete();
    press('trash');
    await vi.waitFor(() => expect(dialog()?.textContent).toContain('Change who can read these pages first:'));
    expect(onDeleted).not.toHaveBeenCalled();
  });

  it('says once that the list is not saved when that stops a delete', async () => {
    const p = await open();
    engine.saveEditorContent.mockResolvedValue({ status: 'error', error: 'disk full' });
    type(p, 'bo@example.org\n');
    host.querySelector<HTMLElement>('.moss-list-more')!.click();
    document.querySelector<HTMLElement>('.ctx-menu [data-action="delete-list"]')!.click();
    await vi.waitFor(() => expect(showToast).toHaveBeenCalled());
    await settle();
    expect(showToast).toHaveBeenCalledOnce();
    expect(dialog()).toBeNull();
  });

  it('does not ask while the open page cannot be saved, since its access is not known', async () => {
    await open();
    savePage.mockResolvedValueOnce(false);
    host.querySelector<HTMLElement>('.moss-list-more')!.click();
    document.querySelector<HTMLElement>('.ctx-menu [data-action="delete-list"]')!.click();
    await vi.waitFor(() => expect(showToast).toHaveBeenCalledOnce());
    expect(dialog()).toBeNull();
    expect(engine.readLists).toHaveBeenCalledTimes(1);
  });
});
