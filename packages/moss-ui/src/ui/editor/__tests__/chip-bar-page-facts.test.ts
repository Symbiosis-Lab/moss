import { describe, it, expect, afterEach } from 'vitest';
import type { PageFacts } from '@symbiosis-lab/moss-ui';
import { ChipBar } from '../chip-bar';
import { FrontmatterStore } from '../frontmatter-store';
import type { FieldDefinition, PagePosition } from '@symbiosis-lab/moss-ui';
import { appliesHere } from '../field-applies';
import CASES from '../../../../../../crates/moss-core/tests/fixtures/applies-when.vectors.json';

class StubResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}
(globalThis as any).ResizeObserver = StubResizeObserver;

const SCHEMA: any = {
  generator: 'test',
  version: '1',
  shortcodes: {},
  frontmatter: {
    fields: {
      title: { widget: 'text-input', type: 'string', group: 'Common' },
      layout: { widget: 'select', type: 'string', enum_values: ['page', 'article'], group: 'Common' },
      sort: { widget: 'select', type: 'string', enum_values: ['date', 'title'], group: 'Common', applies_when: [{ position: 'folder' }, { position: 'home' }] },
      start: { widget: 'text-input', type: 'string', group: 'Common' },
      end: { widget: 'text-input', type: 'string', group: 'Common', applies_when: [{ set: 'start' }] },
      listed: { widget: 'checkbox', type: 'boolean', group: 'Common' },
      階段: { widget: 'select', type: 'string', enum_values: ['徵件預告', '開放徵件'], group: 'Common', applies_when: [{ in: '獎項' }, { in: '社群/活動' }] },
    },
  },
};

const mounted: ChipBar[] = [];
afterEach(() => { mounted.splice(0).forEach((b) => b.destroy()); });

function mount(initial: Record<string, unknown>, facts: PageFacts, suggestions?: Record<string, string>): ChipBar {
  document.body.innerHTML = '';
  const store = new FrontmatterStore({ initial, requestSave: async () => {} });
  const bar = new ChipBar(SCHEMA, store, {});
  bar.setPageFacts(facts);
  if (suggestions) bar.setSuggestions(suggestions);
  const container = document.createElement('div');
  document.body.appendChild(container);
  bar.render(container);
  mounted.push(bar);
  return bar;
}

function addRows(initial: Record<string, unknown>, position?: PagePosition, auto?: PageFacts['auto'], suggestions?: Record<string, string>, folders: string[] = [], unread: string[] = []): Map<string, HTMLElement> {
  mount(initial, { position: position ?? null, auto: auto ?? {}, unread, folders, pictures: [] }, suggestions);
  (document.querySelector('.chip-unified-btn') as HTMLElement).click();
  const rows = new Map<string, HTMLElement>();
  for (const r of document.querySelectorAll<HTMLElement>('.omenu .orow-add')) {
    rows.set(r.querySelector('.orow-add-label')!.textContent!, r);
  }
  return rows;
}

describe('add list with page facts', () => {
  it('offers every field when the page facts are unknown', () => {
    expect([...addRows({}).keys()]).toEqual(['Title', 'Layout', 'Sort', 'Start', 'End', 'Listed', '階段']);
  });

  it('leaves out a field that cannot change a page in this position', () => {
    expect(addRows({}, 'page', {}).has('Sort')).toBe(false);
    expect(addRows({}, 'folder', {}).has('Sort')).toBe(true);
  });

  it('offers a field that depends on another once that one is in the file', () => {
    expect(addRows({}, 'page', {}).has('End')).toBe(false);
    expect(addRows({ start: '2026-11-01' }, 'page', {}).has('End')).toBe(true);
    expect(addRows({ start: '' }, 'page', {}).has('End')).toBe(false);
  });

  it('offers a field declared in a folder only on the pages in it, a new page too', () => {
    const offered = (...folders: string[]) => addRows({}, undefined, {}, undefined, folders).has('階段');
    expect(offered('獎項', '獎項/漫畫獎', '獎項/漫畫獎/漫畫獎.md')).toBe(true);
    expect(offered('社群', '社群/活動', '社群/活動/真實電影院.md')).toBe(true);
    expect(offered('社群', '社群/社群.md')).toBe(false);
  });

  it('keeps a field declared in a folder on a page outside it that already has it', () => {
    addRows({ 階段: '開放徵件' }, 'page', {}, undefined, ['社群', '社群/社群.md']);
    document.querySelector<HTMLElement>('.chip[data-key="階段"]')!.click();
    expect(document.querySelector<HTMLSelectElement>('.pop select')!.value).toBe('開放徵件');
  });

  it('shows the automatic value on its row, and only there', () => {
    const rows = addRows({}, 'page', { layout: 'article' });
    expect(rows.get('Layout')!.querySelector('.orow-add-auto')?.textContent).toBe('auto: article');
    expect(document.querySelectorAll('.orow-add-auto').length).toBe(1);
  });

  it('reads an automatic on/off value as words', () => {
    const rows = addRows({}, 'page', { listed: true });
    expect(rows.get('Listed')!.querySelector('.orow-add-auto')?.textContent).toBe('auto: On');
  });

  it('never shows an automatic value for a field the document already suggests', () => {
    const rows = addRows({ inferred: ['title'] }, 'page', { title: 'From the file name' }, { title: 'From the heading' });
    expect(rows.has('Title')).toBe(false);
    expect(addRows({}, 'page', { title: 'From the file name' }).get('Title')!.querySelector('.orow-add-auto')).not.toBeNull();
  });
});

describe('fields the last build did not read', () => {
  it('does not offer an unset field the build would not read here', () => {
    expect(addRows({}, 'folder', {}, undefined, [], ['sort']).has('Sort')).toBe(false);
    expect(addRows({}, 'folder', {}, undefined, [], []).has('Sort')).toBe(true);
  });

  it('dims a set field the build did not read, and only that one', () => {
    mount({ title: 'A', sort: 'date' }, { position: 'folder', auto: {}, unread: ['sort'], folders: [], pictures: [] });
    expect(document.querySelector('.chip[data-key="sort"]')!.classList.contains('chip--unread')).toBe(true);
    expect(document.querySelector('.chip[data-key="title"]')!.classList.contains('chip--unread')).toBe(false);
  });

  it('dims and undims a chip already drawn when a build says what it read, and waits for an open popover', () => {
    const dimmed = () => document.querySelector('.chip[data-key="sort"]')!.classList.contains('chip--unread');
    const facts = (unread: string[]): PageFacts => ({ position: 'folder', auto: {}, unread, folders: [], pictures: [] });
    const bar = mount({ title: 'A', sort: 'date' }, facts([]));
    bar.setPageFacts(facts(['sort']));
    expect(dimmed()).toBe(true);
    (document.querySelector('.chip-unified-btn') as HTMLElement).click();
    bar.setPageFacts(facts([]));
    expect(document.querySelector('.omenu')).not.toBeNull();
    expect(dimmed()).toBe(true);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(dimmed()).toBe(false);
  });
});

describe('appliesHere', () => {
  it('holds as the build\'s shared cases say', () => {
    for (const [i, c] of (CASES as Array<{ when: FieldDefinition['applies_when']; position: PagePosition; folders?: string[]; values: Record<string, unknown>; holds: boolean }>).entries()) {
      expect(appliesHere({ applies_when: c.when }, { position: c.position, folders: c.folders ?? [], auto: {}, unread: [], pictures: [] }, c.values), `case ${i}`).toBe(c.holds);
    }
  });
});
