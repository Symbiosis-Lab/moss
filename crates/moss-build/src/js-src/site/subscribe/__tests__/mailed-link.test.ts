/** The mailed subscribe link of a site on another host: it opens the page with the token after `#`, and that page's form confirms it. */
import { afterEach, beforeEach, describe, expect, test, vi, type MockInstance } from 'vitest';
import { hydrateSubscribeForm } from '../subscribe.js';
import { syncReader } from '../reader.js';
import { COPY } from '../i18n.js';

const ACTION = 'https://api.example.com/sites/notes/subscribe';
const FORM = `
  <form class="moss-subscribe-form" data-moss-hosted="true" data-state="idle" method="post" action="${ACTION}">
    <input type="email" name="email" class="moss-input" required />
    <span class="moss-btn-slot"><button type="submit" class="moss-btn"><span class="moss-btn__label"></span></button></span>
    <div class="moss-subscribe-status" aria-live="polite" tabindex="-1">
      <span data-copy="check-email" hidden></span><span data-copy="error" hidden></span>
    </div>
    <span class="moss-subscribe-subscribed"></span>
  </form>`;

const root = document.documentElement;
const line = (form: HTMLElement) => form.querySelector('[data-copy]:not([hidden])')?.textContent;
const press = async (form: HTMLFormElement) => {
  form.querySelector('button')!.click();
  await vi.waitFor(() => expect(form.dataset.state).not.toBe('loading'));
};

describe('a mailed link opened on the page', () => {
  let post: MockInstance<typeof fetch>;
  const scrolled = vi.fn();

  function open(url: string): HTMLFormElement[] {
    history.replaceState(null, '', url);
    root.lang = 'en';
    document.body.innerHTML = FORM + FORM;
    const forms = [...document.querySelectorAll('form')];
    forms.forEach(hydrateSubscribeForm);
    return forms;
  }
  beforeEach(() => {
    post = vi.spyOn(globalThis, 'fetch');
    Element.prototype.scrollIntoView = scrolled;
    scrolled.mockClear();
  });
  afterEach(() => {
    post.mockRestore();
    root.removeAttribute('data-moss-subscribed');
    history.replaceState(null, '', '/');
  });

  test('asks in the first form, takes the token out of the address, and sends nothing by itself', () => {
    const [first, second] = open('/post/?from=mail#moss-subscribe=tok_1-a');
    expect(location.pathname + location.search + location.hash).toBe('/post/?from=mail');
    expect(line(first)).toBe(COPY.en.confirm);
    expect(first.hasAttribute('data-confirm')).toBe(true);
    expect(second.hasAttribute('data-confirm')).toBe(false);
    expect(scrolled.mock.contexts).toEqual([first]);
    expect(post).not.toHaveBeenCalled();
  });

  test('a press confirms it, and the page says Subscribed, also after the tab comes back', async () => {
    const [form] = open('/post/#moss-subscribe=tok');
    post.mockResolvedValue(Response.json({ subscribed: true }));
    await press(form);
    const [url, init] = post.mock.calls[0];
    expect([url, JSON.parse(init!.body as string)]).toEqual([`${ACTION}/confirm`, { token: 'tok' }]);
    expect(root.hasAttribute('data-moss-subscribed')).toBe(true);
    expect(document.activeElement).toBe(form.querySelector('.moss-subscribe-subscribed'));
    await syncReader();
    expect(root.hasAttribute('data-moss-subscribed')).toBe(true);
  });

  test.each([410, 403])('a link that no longer works (%i) leaves the form ready for an address', async (status) => {
    const [form] = open('/post/#moss-subscribe=old');
    post.mockResolvedValueOnce(Response.json({ code: 'broken' }, { status }));
    await press(form);
    expect(line(form)).toBe(COPY.en.linkSpent);
    expect(form.hasAttribute('data-confirm')).toBe(false);
    expect(root.hasAttribute('data-moss-subscribed')).toBe(false);

    post.mockResolvedValueOnce(Response.json({ subscribed: true, confirmationSent: true }));
    form.querySelector('input')!.value = 'ann@example.com';
    await press(form);
    expect(post.mock.calls[1][0]).toBe(ACTION);
    expect(form.dataset.state).toBe('success');
  });

  test('a failure that is not the link keeps it, so a second press tries again', async () => {
    const [form] = open('/post/#moss-subscribe=tok');
    post.mockRejectedValueOnce(new TypeError('offline')).mockResolvedValueOnce(new Response('<html>', { status: 502 })).mockResolvedValueOnce(Response.json({ subscribed: true }));
    await press(form);
    expect([form.dataset.state, line(form), form.hasAttribute('data-confirm')]).toEqual(['error', COPY.en.error, true]);
    await press(form);
    expect(form.hasAttribute('data-confirm')).toBe(true);
    await press(form);
    expect(root.hasAttribute('data-moss-subscribed')).toBe(true);
  });

  test('leaves any other fragment alone, and tells the service this page can confirm', async () => {
    const [form] = open('/post/#notes');
    expect(location.hash).toBe('#notes');
    expect(scrolled).not.toHaveBeenCalled();
    post.mockResolvedValue(Response.json({ subscribed: true, confirmationSent: true }));
    form.querySelector('input')!.value = 'ann@example.com';
    await press(form);
    expect(JSON.parse(post.mock.calls[0][1]!.body as string)).toMatchObject({ confirm: 'page', return: '/post/#notes' });
  });
});
