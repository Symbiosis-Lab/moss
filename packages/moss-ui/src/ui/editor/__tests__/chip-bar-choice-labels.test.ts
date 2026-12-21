import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ContentSchema } from '@symbiosis-lab/moss-ui';
import { ChipBar } from '../chip-bar';
import { FrontmatterStore } from '../frontmatter-store';
import { setLocale } from '../../i18n/index';

vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });

const SCHEMA = {
  frontmatter: {
    fields: {
      kind: {
        widget: 'select',
        type: 'string',
        labels: { 'zh-hant': '類型' },
        enum_values: ['report', 'essay', 'memo', 'note'],
        enum_labels: {
          report: { en: 'Field report', 'zh-hant': '現場報導' },
          essay: { en: 'Long essay' },
          memo: { de: 'Notiz' },
        },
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

function open(kind: string): { chip: HTMLElement; store: FrontmatterStore; menu: HTMLSelectElement } {
  const store = new FrontmatterStore({ initial: { kind }, requestSave: async () => {} });
  const bar = new ChipBar(SCHEMA, store);
  bars.push(bar);
  const container = document.body.appendChild(document.createElement('div'));
  bar.render(container);
  const chip = container.querySelector<HTMLElement>('.chip[data-key="kind"]')!;
  chip.click();
  return { chip, store, menu: document.querySelector<HTMLSelectElement>('.pop select')! };
}

/** What the + list calls `key` on a page without it. */
function offeredAs(labels: Record<string, string> | undefined): string {
  const schema = { frontmatter: { fields: { medium: { widget: 'text-input', type: 'string', labels } } } } as unknown as ContentSchema;
  const bar = new ChipBar(schema, new FrontmatterStore({ initial: {}, requestSave: async () => {} }));
  bars.push(bar);
  bar.render(document.body.appendChild(document.createElement('div')));
  document.querySelector<HTMLElement>('.chip-unified-btn')!.click();
  const name = document.querySelector('.omenu .orow-add-label')!.textContent!;
  bar.destroy();
  document.body.innerHTML = '';
  return name;
}

const texts = (menu: HTMLSelectElement) => [...menu.options].slice(1).map((o) => o.textContent);

describe('a choice with labels', () => {
  it('lists the labels and writes the stored value', () => {
    const { store, menu } = open('report');
    expect(texts(menu)).toEqual(['Field report', 'Long essay', 'Notiz', 'note']);
    expect(menu.value).toBe('report');
    menu.value = 'essay';
    menu.dispatchEvent(new Event('change'));
    expect(store.getValues().kind).toBe('essay');
  });

  it('shows a value that is not in the list as itself', () => {
    const { store, menu } = open('亂寫');
    expect(menu.value).toBe('亂寫');
    expect(menu.selectedOptions[0].textContent).toBe('亂寫');
    expect(texts(menu)).toEqual(['亂寫', 'Field report', 'Long essay', 'Notiz', 'note']);
    expect(store.getValues().kind).toBe('亂寫');
  });

  it('reads in the interface language, then English, then any label', () => {
    setLocale('zh-hant');
    expect(texts(open('report').menu)).toEqual(['現場報導', 'Long essay', 'Notiz', 'note']);
  });

  it('shows the label on the chip, and a value the site does not list as it is', () => {
    expect(open('report').chip.querySelector('.chip-value')!.textContent).toBe('Field report');
    expect(open('unlisted').chip.querySelector('.chip-value')!.textContent).toBe('unlisted');
  });
});

describe("a declared field's name", () => {
  it('shows the only label there is, on the chip and over its menu', () => {
    const { chip } = open('report');
    expect(chip.querySelector('.chip-key')!.textContent).toBe('類型');
    expect(document.querySelector('.pop-title')!.textContent).toBe('類型');
  });

  it('reads in the interface language, then its other script, then English, then any label, then the key', () => {
    setLocale('zh-hans');
    expect(offeredAs({ en: 'Medium', 'zh-hans': '媒介', 'zh-hant': '媒材' })).toBe('媒介');
    expect(offeredAs({ en: 'Medium', 'zh-hant': '媒材' })).toBe('媒材');
    expect(offeredAs({ de: 'Technik', en: 'Medium' })).toBe('Medium');
    expect(offeredAs({ de: 'Technik' })).toBe('Technik');
    expect(offeredAs(undefined)).toBe('medium');
  });
});
