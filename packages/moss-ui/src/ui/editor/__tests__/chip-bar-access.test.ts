import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ContentSchema } from '@symbiosis-lab/moss-ui';
import { ChipBar } from '../chip-bar';
import { FrontmatterStore } from '../frontmatter-store';

vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });

const SCHEMA = {
  frontmatter: {
    fields: {
      access: { widget: 'select', type: 'string', enum_values: ['everyone', 'subscribers', 'friends'] },
      members: { widget: 'select', type: 'string', enum_values: ['public', 'subscribers', 'paid'] },
    },
  },
} as unknown as ContentSchema;

const bars: ChipBar[] = [];
afterEach(() => {
  bars.splice(0).forEach((b) => b.destroy());
  document.body.innerHTML = '';
});

function choose(initial: Record<string, unknown>, value: string): FrontmatterStore {
  const store = new FrontmatterStore({ initial, requestSave: async () => {} });
  const bar = new ChipBar(SCHEMA, store);
  bars.push(bar);
  const container = document.body.appendChild(document.createElement('div'));
  bar.render(container);
  container.querySelector<HTMLElement>('.chip[data-key="access"]')!.click();
  const menu = document.querySelector<HTMLSelectElement>('.pop select')!;
  menu.value = value;
  menu.dispatchEvent(new Event('change'));
  return store;
}

describe('the Who can read chip', () => {
  it('writes access and drops a members key that would disagree with it', () => {
    const store = choose({ access: 'subscribers', members: 'paid' }, 'friends');
    expect(store.getValues()).toEqual({ access: 'friends' });
  });

  it('writes everyone, so a folder rule for subscribers does not come back, and drops members', () => {
    const store = choose({ access: 'subscribers', members: 'subscribers' }, 'everyone');
    expect(store.getValues()).toEqual({ access: 'everyone' });
  });
});
