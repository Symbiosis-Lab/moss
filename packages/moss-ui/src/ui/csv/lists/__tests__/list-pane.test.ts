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
  };
  pane = null;
});
afterEach(() => pane?.close());

async function open(): Promise<ListPane> {
  pane = await openListPane({
    host, name: '申请人', pageTitle: 'Apply', projectRoot: '/site', engine, openPage, onBack, stale: () => false,
  } as unknown as ListPaneOptions);
  return pane!;
}
const type = (p: ListPane, text: string) => p.view().dispatch({ changes: { from: p.view().state.doc.length, insert: text } });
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
    expect(saves()).toEqual([['/site/.moss/lists/申请人.csv', {}, 'email\nann@example.org\nbo@example.org\n', 'h1', false]]);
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
});
