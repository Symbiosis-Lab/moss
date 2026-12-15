import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ContentSchema } from '@symbiosis-lab/moss-ui';
import type { AccessLists } from '../../csv/lists/access-editor';
import { ChipBar } from '../chip-bar';
import { FrontmatterStore } from '../frontmatter-store';

vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });

const SCHEMA = {
  frontmatter: {
    fields: {
      access: {
        widget: 'select', type: 'string', enum_values: ['everyone', 'subscribers', 'applicants', '评审'],
        enum_labels: { everyone: { en: 'Everyone' }, subscribers: { en: 'Subscribers' } },
      },
    },
  },
} as unknown as ContentSchema;

const bars: ChipBar[] = [];
let lists: { [K in keyof AccessLists]: ReturnType<typeof vi.fn> };
beforeEach(() => {
  lists = {
    read: vi.fn(async () => ({
      lists: [{ name: '评审', key: '评审', people: 5, pages: [] }, { name: 'applicants', key: 'applicants', people: 1200, pages: [] }],
      refused: [],
    })),
    create: vi.fn(async () => null),
    open: vi.fn(),
  };
});
afterEach(() => {
  bars.splice(0).forEach((b) => b.destroy());
  document.body.innerHTML = '';
});

async function open(access: string): Promise<{ store: FrontmatterStore; pop: HTMLElement }> {
  const store = new FrontmatterStore({ initial: { access }, requestSave: async () => {} });
  const bar = new ChipBar(SCHEMA, store, { lists: lists as unknown as AccessLists });
  bars.push(bar);
  const container = document.body.appendChild(document.createElement('div'));
  bar.render(container);
  container.querySelector<HTMLElement>('.chip[data-key="access"]')!.click();
  await settle();
  return { store, pop: document.querySelector<HTMLElement>('.pop')! };
}
const settle = () => new Promise((r) => setTimeout(r, 0));
const rows = (pop: HTMLElement) => [...pop.querySelectorAll('.pop-who-row')].map((r) => r.textContent);
const button = (pop: HTMLElement, label: string) =>
  [...pop.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent) === label)!;

async function nameList(pop: HTMLElement, name: string, init: KeyboardEventInit = {}): Promise<HTMLInputElement> {
  button(pop, 'New list…')?.click();
  const input = pop.querySelector<HTMLInputElement>('input[type="text"]')!;
  input.value = name;
  input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, ...init }));
  await settle();
  return input;
}

describe('the lists in Who can read', () => {
  it('offers Everyone, Subscribers and each list with its count', async () => {
    const { pop } = await open('评审');
    expect(rows(pop)).toEqual(['Everyone', 'Subscribers', 'applicants1,200', '评审5']);
    expect(pop.querySelector('[aria-label="1,200 people"]')).not.toBeNull();
    expect(pop.querySelector<HTMLInputElement>('input:checked')!.value).toBe('评审');
  });

  it('checks the list a page names in another case', async () => {
    const { pop } = await open('Applicants');
    expect(rows(pop)).toHaveLength(4);
    expect(pop.querySelector<HTMLInputElement>('input:checked')!.value).toBe('applicants');
  });

  it('writes the list that is chosen', async () => {
    const { store, pop } = await open('everyone');
    pop.querySelector<HTMLInputElement>('input[value="applicants"]')!.click();
    expect(store.getValues().access).toBe('applicants');
  });

  it('opens a list without changing the page', async () => {
    const { store, pop } = await open('everyone');
    button(pop, 'Edit 评审').click();
    expect(lists.open).toHaveBeenCalledWith('评审', false);
    expect(store.getValues().access).toBe('everyone');
    expect(document.querySelector('.pop')).toBeNull();
  });

  it('makes 申请人, sets the page to it and opens it', async () => {
    const { store, pop } = await open('everyone');
    await nameList(pop, ' 申请人 ');
    expect(lists.create).toHaveBeenCalledWith('申请人');
    expect(store.getValues().access).toBe('申请人');
    expect(lists.open).toHaveBeenCalledWith('申请人', true);
  });

  it('leaves the Enter that ends an input method composition alone', async () => {
    const { pop } = await open('everyone');
    await nameList(pop, '申请人', { isComposing: true });
    expect(lists.create).not.toHaveBeenCalled();
  });

  it('says why a name was refused, under the field, and changes nothing', async () => {
    lists.create.mockResolvedValue('There is already a list named “applicants”.');
    const { store, pop } = await open('everyone');
    const input = await nameList(pop, 'applicants');
    const error = pop.querySelector('[role="alert"]')!;
    expect(error.textContent).toBe('There is already a list named “applicants”.');
    expect(input.getAttribute('aria-describedby')).toBe(error.id);
    expect(store.getValues().access).toBe('everyone');
    expect(lists.open).not.toHaveBeenCalled();
  });

  it('keeps a list whose file is gone in view, marked missing', async () => {
    const { pop } = await open('gone');
    expect(rows(pop)).toContain('gone (missing)');
    expect(pop.querySelector<HTMLInputElement>('input:checked')!.value).toBe('gone');
    expect(button(pop, 'Edit gone')).toBeUndefined();
  });

  it('lets a list that cannot be used be opened, not chosen, and says why', async () => {
    lists.read.mockResolvedValue({ lists: [], refused: [{ file: 'board.csv', reason: 'file', detail: ['No column is named email.'] }] });
    const { pop } = await open('everyone');
    expect(rows(pop)).toContain('boardNo column is named email.');
    expect(pop.querySelector<HTMLInputElement>('input[value="board"]')!.disabled).toBe(true);
    button(pop, 'Edit board').click();
    expect(lists.open).toHaveBeenCalledWith('board', false);
  });

  it('still offers the choices that need no list when the lists cannot be read', async () => {
    lists.read.mockRejectedValue(new Error('offline'));
    const { pop } = await open('everyone');
    expect(rows(pop)).toEqual(['Everyone', 'Subscribers']);
  });
});
