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
beforeEach(() => {
  setLocale('en');
  document.body.innerHTML = '<div id="moss-toast-container"></div>';
});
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
    bar,
    link: () => store.getValues()['報名連結'],
    toast: () => document.querySelector('.moss-toast')?.textContent ?? '',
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
    field.enter();
    expect(field.isOpen()).toBe(false);
    expect(field.link()).toBe('https://example.org/new');
  });
});

describe('a link is saved when its edit ends, never while it is typed', () => {
  const TYPED = 'https://example.org/my form';
  const typeOut = (field: ReturnType<typeof open>, text: string) => {
    for (let n = 1; n <= text.length; n++) field.type(text.slice(0, n));
  };
  const clickAway = async () => {
    await new Promise((armed) => setTimeout(armed));
    document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
  };

  it('keeps the earlier address under a typed space, and saves the corrected one', () => {
    const field = open('報名連結');
    const saved: unknown[] = [];
    field.store.subscribe((values) => saved.push(values['報名連結']));
    typeOut(field, TYPED);
    expect(field.message()).toContain('spaces');
    field.enter();
    expect(field.isOpen()).toBe(true);
    expect(field.link()).toBe(LINK);
    field.type('https://example.org/my-form');
    expect(field.message()).toBe('');
    field.enter();
    expect(saved).toEqual(['https://example.org/my-form']);
  });

  it('keeps the earlier address under a pasted one with a space', () => {
    const field = open('報名連結');
    field.type(TYPED);
    field.bar.closeEditOverlay();
    expect(field.link()).toBe(LINK);
  });

  const loseFocus = async () => {
    await new Promise((armed) => setTimeout(armed));
    window.dispatchEvent(new Event('blur'));
  };

  it.each([
    ['a click elsewhere', clickAway],
    ['the window losing focus', loseFocus],
  ])('%s saves a good address', async (_how, leave) => {
    const good = open('報名連結');
    typeOut(good, 'https://example.org/new');
    await leave();
    expect(good.isOpen()).toBe(false);
    expect(good.link()).toBe('https://example.org/new');
    expect(good.toast()).toBe('');
  });

  it('a click elsewhere names a bad address it drops, until a good one is saved', async () => {
    const bad = open('報名連結');
    typeOut(bad, TYPED);
    await clickAway();
    expect(bad.isOpen()).toBe(false);
    expect(bad.link()).toBe(LINK);
    expect(bad.toast()).toContain(TYPED);

    const corrected = open('報名連結');
    typeOut(corrected, 'https://example.org/my-form');
    await clickAway();
    expect(document.querySelector('.moss-toast:not(.fade-out)')).toBeNull();
  });

  it('the window losing focus keeps a bad address in its field, to be corrected on return', async () => {
    const field = open('報名連結');
    typeOut(field, TYPED);
    await loseFocus();
    expect(field.isOpen()).toBe(true);
    expect(field.input.value).toBe(TYPED);
    expect(field.message()).toContain('spaces');
    expect(field.link()).toBe(LINK);
    field.type('https://example.org/my-form');
    await loseFocus();
    expect(field.isOpen()).toBe(false);
    expect(field.link()).toBe('https://example.org/my-form');
  });

  it('tells whoever closes it whether the typed address was kept', () => {
    const field = open('報名連結');
    typeOut(field, TYPED);
    expect(field.bar.closeEditOverlay()).toBe(false);
    expect(field.bar.closeEditOverlay()).toBe(true);
  });

  it('says nothing of a bad address the page already held and nobody touched', () => {
    const field = open('報名連結', { 報名連結: 'not a url' });
    expect(field.bar.closeEditOverlay()).toBe(true);
    expect(field.toast()).toBe('');
    expect(field.link()).toBe('not a url');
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
