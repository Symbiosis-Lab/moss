import { describe, it, expect, afterEach, vi, beforeEach } from 'vitest';
import { ChipBar } from '../chip-bar';
import { FrontmatterStore } from '../frontmatter-store';

vi.mock('../../engine', () => ({ engine: { declareField: vi.fn() } }));
import { engine } from '../../engine';

class StubResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}
(globalThis as any).ResizeObserver = StubResizeObserver;

const schema = (extra: Record<string, unknown> = {}): any => ({
  generator: 'test',
  version: '1',
  shortcodes: {},
  frontmatter: { fields: { title: { widget: 'text-input', type: 'string', group: 'Common' }, ...extra } },
});

const mounted: ChipBar[] = [];
afterEach(() => { mounted.splice(0).forEach((b) => b.destroy()); });
beforeEach(() => vi.mocked(engine.declareField).mockReset());

function search(text: string, onSchema = vi.fn()): { container: HTMLElement; onSchema: typeof onSchema } {
  document.body.innerHTML = '';
  const bar = new ChipBar(schema(), new FrontmatterStore({ initial: {}, requestSave: async () => {} }), { onSchema });
  const container = document.createElement('div');
  document.body.appendChild(container);
  bar.render(container);
  mounted.push(bar);
  (container.querySelector('.chip-unified-btn') as HTMLElement).click();
  const input = document.querySelector('.omenu-search') as HTMLInputElement;
  input.value = text;
  input.dispatchEvent(new Event('input'));
  return { container, onSchema };
}

const newRow = () => [...document.querySelectorAll<HTMLElement>('.omenu .orow-add')].find((r) => r.textContent!.includes('New setting'));

describe('a setting of the writer\'s own', () => {
  it('is offered for a name no field matches, and not for one that does', () => {
    search('Catalogue Number');
    expect(newRow()?.textContent).toBe('New setting “Catalogue Number”');
    search('titl');
    expect(newRow()).toBeUndefined();
  });

  it('declares the chosen kind, takes the new schema and opens the field on this page', async () => {
    const declared = schema({ catalogue_number: { widget: 'wikilink-picker', type: 'string', label: 'Catalogue Number' } });
    vi.mocked(engine.declareField).mockResolvedValue({ status: 'ok', data: { key: 'catalogue_number', schema: declared } });
    const { container, onSchema } = search('Catalogue Number');
    newRow()!.click();
    const kind = document.querySelector('.omenu-new-setting select') as HTMLSelectElement;
    expect(document.activeElement).toBe(kind);
    kind.value = 'page';
    // The menu's Enter and arrows belong to the line now: Enter must not re-choose the row.
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    expect(document.querySelector('.omenu-new-setting')).toBeTruthy();
    (document.querySelector('.omenu-new-setting button') as HTMLButtonElement).click();
    await vi.waitFor(() => expect(container.querySelector('.chip--provisional[data-key="catalogue_number"]')).toBeTruthy());
    expect(engine.declareField).toHaveBeenCalledWith('Catalogue Number', 'page');
    expect(onSchema).toHaveBeenCalledWith(declared);
    // The bar keeps the schema that has it: dismissed, the field is offered under + like any other.
    await vi.waitFor(() => expect(document.querySelector('.pop-x')).toBeTruthy());
    (document.querySelector('.pop-x') as HTMLElement).click();
    await vi.waitFor(() => expect(container.querySelector('.chip--provisional')).toBeNull());
    (container.querySelector('.chip-unified-btn') as HTMLElement).click();
    const offered = [...document.querySelectorAll('.omenu .orow-add-label')].map((l) => l.textContent);
    expect(offered).toContain('catalogue_number');
  });

  it('shows the engine\'s refusal on the line', async () => {
    vi.mocked(engine.declareField).mockResolvedValue({ status: 'error', error: '"venue" is already one of this site\'s fields' });
    search('Venue');
    newRow()!.click();
    (document.querySelector('.omenu-new-setting button') as HTMLButtonElement).click();
    await vi.waitFor(() => expect(document.querySelector('.omenu-new-setting [role="alert"]')!.textContent).toContain('already'));
  });
});
