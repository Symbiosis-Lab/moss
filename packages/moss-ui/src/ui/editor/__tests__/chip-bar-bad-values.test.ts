import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ContentSchema } from '@symbiosis-lab/moss-ui';
import { ChipBar } from '../chip-bar';
import { FrontmatterStore } from '../frontmatter-store';
import { setLocale } from '../../i18n/index';

vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });

const SCHEMA = {
  frontmatter: {
    fields: {
      報名連結: { widget: 'text-input', type: 'string', format: 'url' },
      截止日期: { widget: 'date-picker', type: 'string', format: 'date' },
    },
  },
} as unknown as ContentSchema;

const LINK = 'https://example.org/apply';
const DAY = '2027-02-01';
const bars: ChipBar[] = [];
beforeEach(() => setLocale('en'));
afterEach(() => {
  bars.splice(0).forEach((b) => b.destroy());
  document.body.innerHTML = '';
  setLocale('en');
});

function open(key: string, values: Record<string, unknown> = { 報名連結: LINK, 截止日期: DAY }) {
  const store = new FrontmatterStore({ initial: values, requestSave: async () => {} });
  const bar = new ChipBar(SCHEMA, store);
  bars.push(bar);
  const container = document.body.appendChild(document.createElement('div'));
  bar.render(container);
  container.querySelector<HTMLElement>(`.chip[data-key="${key}"]`)!.click();
  const input = document.querySelector<HTMLInputElement>('.pop .pop-input')!;
  return {
    store,
    input,
    type(text: string) { input.value = text; input.dispatchEvent(new Event('input')); },
    enter() { input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' })); },
    message: () => document.querySelector('.pop [role="alert"]')?.textContent ?? '',
    isOpen: () => document.querySelector('.pop') !== null,
  };
}

describe('a link that will not work', () => {
  it.each(['not a url', 'mailto:a@b.c', 'example.org/apply'])('%s is refused in the field, and the old link stays', (text) => {
    const field = open('報名連結');
    field.type(text);
    expect(field.message()).toContain('https://');
    expect(field.input.getAttribute('aria-invalid')).toBe('true');
    field.enter();
    expect(field.isOpen()).toBe(true);
    expect(field.store.getValues()['報名連結']).toBe(LINK);
  });

  it('says so in the interface language', () => {
    setLocale('zh-hant');
    const field = open('報名連結');
    field.type('example.org/apply');
    expect(field.message()).toBe('請輸入以 https://、http:// 或 / 開頭的網址');
  });

  it('names a space as the problem', () => {
    const field = open('報名連結');
    field.type('https://example.org/my form');
    expect(field.message()).toContain('spaces');
  });

  it('is named when the page already holds it', () => {
    expect(open('報名連結', { 報名連結: 'not a url' }).message()).toContain('https://');
  });

  it('is not called wrong while the start is still being typed, nor saved', () => {
    const field = open('報名連結');
    field.type('https:/');
    expect(field.message()).toBe('');
    expect(field.store.getValues()['報名連結']).toBe(LINK);
    field.enter();
    expect(field.message()).toContain('https://');
  });

  it('gives way to one that works', () => {
    const field = open('報名連結');
    field.type('example.org/new');
    field.type(' https://example.org/new ');
    expect(field.message()).toBe('');
    expect(field.input.hasAttribute('aria-invalid')).toBe(false);
    expect(field.store.getValues()['報名連結']).toBe('https://example.org/new');
    field.enter();
    expect(field.isOpen()).toBe(false);
  });
});

describe('a date the calendar does not have', () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  // What WebKit reports for 02/30/2026: no value, and badInput.
  const isBad = (input: HTMLInputElement) => Object.defineProperty(input, 'validity', { value: { badInput: true } });

  it('is refused in the field, and the old date stays', () => {
    const field = open('截止日期');
    isBad(field.input);
    field.type('');
    field.input.dispatchEvent(new Event('change'));
    field.enter();
    expect(field.message()).toBe('Not a valid date');
    expect(field.isOpen()).toBe(true);
    expect(field.store.getValues()['截止日期']).toBe(DAY);
  });

  // Typed into an empty field, it sends key events only; so does half a date.
  it('is named in an empty field once the typing pauses, and not before', () => {
    const field = open('截止日期', { 截止日期: '' });
    isBad(field.input);
    field.input.dispatchEvent(new KeyboardEvent('keyup', { key: '2' }));
    expect(field.message()).toBe('');
    vi.runOnlyPendingTimers();
    expect(field.message()).toBe('Not a valid date');
  });
});
