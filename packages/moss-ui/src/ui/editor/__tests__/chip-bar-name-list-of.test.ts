import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ContentSchema } from '@symbiosis-lab/moss-ui';
import { ChipBar } from '../chip-bar';
import { FrontmatterStore } from '../frontmatter-store';
import { setLocale } from '../../i18n/index';

// A name list whose values the site publishes with `of` is picked from a
// menu of those values, each shown by its label, as a choice is.

vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });

const SCHEMA = {
  frontmatter: {
    fields: {
      stage: {
        type: 'oneof',
        widget: 'tag-input',
        enum_values: ['Open', 'Announced', 'Judging'],
        enum_labels: { Open: { en: 'Open for entries', de: 'Offen' }, Announced: { en: 'Announced' }, Judging: { en: 'Judging' } },
      },
    },
  },
} as unknown as ContentSchema;

const bars: ChipBar[] = [];
beforeEach(() => setLocale('en'));
afterEach(() => {
  bars.splice(0).forEach((b) => b.destroy());
  document.body.innerHTML = '';
  setLocale('en');
});

function open(stage: unknown): { chip: HTMLElement; store: FrontmatterStore; menu: HTMLSelectElement | null } {
  const store = new FrontmatterStore({ initial: { stage }, requestSave: async () => {} });
  const bar = new ChipBar(SCHEMA, store);
  bars.push(bar);
  const container = document.body.appendChild(document.createElement('div'));
  bar.render(container);
  const chip = container.querySelector<HTMLElement>('.chip[data-key="stage"]')!;
  chip.click();
  return { chip, store, menu: document.querySelector<HTMLSelectElement>('.pop select') };
}

const offered = (menu: HTMLSelectElement) => [...menu.options].slice(1).map((o) => o.textContent);

describe('a name list with published values', () => {
  it('offers the values not yet given, by their labels, and adds the stored value', () => {
    const { store, menu } = open('Judging');
    expect(menu, 'a menu, not free text').not.toBeNull();
    expect(document.querySelector('.pop .pop-input')).toBeNull();
    expect(offered(menu!)).toEqual(['Open for entries', 'Announced']);
    menu!.value = 'Open';
    menu!.dispatchEvent(new Event('change'));
    expect(store.getValues().stage).toEqual(['Judging', 'Open']);
    expect(offered(document.querySelector<HTMLSelectElement>('.pop select')!)).toEqual(['Announced']);
  });

  it('names each given value by its label in the interface language', () => {
    setLocale('de');
    open('Open');
    expect(document.querySelector('.pop .pop-tag')!.firstChild!.textContent).toBe('Offen');
  });

  it('shows the labels on the chip', () => {
    expect(open(['Open', 'Judging']).chip.querySelector('.chip-value')!.textContent).toBe('Open for entries, Judging');
  });
});
