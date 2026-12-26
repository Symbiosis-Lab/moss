/** The box on a subscribers' page asks the site's own host first, which mails the link to sign in or subscribe. */
import { afterEach, beforeEach, describe, expect, test, vi, type MockInstance } from 'vitest';
import { hydrateSubscribeForm } from '../subscribe.js';
import { waitForLink } from '../reader.js';

vi.mock('../reader.js', () => ({ waitForLink: vi.fn(), subscribedHere: vi.fn() }));

const ELSEWHERE = 'https://api.example.com/sites/my-site/subscribe';
const START = '/_moss/account/start';

function mount(wrap = ''): HTMLFormElement {
  document.documentElement.lang = 'en';
  document.body.innerHTML = `
    <div class="moss-subscribe ${wrap}">
    <form class="moss-subscribe-form" data-moss-hosted="true" data-door="members" data-button-override="true" method="post" action="${ELSEWHERE}">
      <input type="hidden" name="scope" value="en">
      <input type="email" name="email" class="moss-input" required />
      <span class="moss-btn-slot"><button type="submit" class="moss-btn"><span class="moss-btn__label">Continue</span></button></span>
      <div class="moss-subscribe-status"><span data-copy="check-email" hidden></span><span data-copy="error" hidden></span></div>
    </form></div>`;
  return document.querySelector('form')!;
}

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status });
const subscribed = () => json(200, { subscribed: true, confirmationSent: true });

async function press(form: HTMLFormElement): Promise<void> {
  hydrateSubscribeForm(form);
  form.querySelector<HTMLInputElement>('input[type="email"]')!.value = 'reader@example.com';
  form.requestSubmit();
  await vi.waitFor(() => expect(form.dataset.state).toBe('success'));
}

const shown = (form: HTMLFormElement) => form.querySelector('[data-copy="check-email"]')!.textContent;
const sentTo = (spy: MockInstance<typeof fetch>) => spy.mock.calls.map(([url]) => url);

describe("a subscribers' page box", () => {
  let fetchSpy: MockInstance<typeof fetch>;
  beforeEach(() => {
    vi.mocked(waitForLink).mockClear();
    fetchSpy = vi.spyOn(globalThis, 'fetch');
  });
  afterEach(() => {
    fetchSpy.mockRestore();
    document.body.innerHTML = '';
  });

  test("posts to the site's own door, names no list, shows the number and waits", async () => {
    fetchSpy.mockResolvedValueOnce(json(202, { sent: true, match: 42 }));
    const form = mount();
    await press(form);
    expect(sentTo(fetchSpy)).toEqual([START]);
    const body = JSON.parse(fetchSpy.mock.calls[0][1]!.body as string);
    expect(body).toMatchObject({ email: 'reader@example.com', scope: 'en', lang: 'en' });
    expect(body).not.toHaveProperty('door');
    expect(shown(form)).toBe('Check your email. If asked, tap 42.');
    expect(waitForLink).toHaveBeenCalledOnce();
  });

  test('while new sign-ups are paused it promises a link only to a reader on the list, and still waits', async () => {
    fetchSpy.mockResolvedValueOnce(json(202, { sent: true, match: 42, held: true }));
    const form = mount();
    await press(form);
    expect(shown(form)).toBe('New sign-ups are paused right now. If you’re on the list, a link is on its way. If asked, tap 42.');
    expect(sentTo(fetchSpy)).toEqual([START]);
  });

  test('with no number to wait on, nothing asks further', async () => {
    fetchSpy.mockResolvedValueOnce(json(202, { sent: true }));
    await press(mount());
    expect(waitForLink).not.toHaveBeenCalled();
  });

  test.each([
    ['has no such address', () => new Response('<h1>Not found</h1>', { status: 404 })],
    ['takes no posts', () => new Response('', { status: 405 })],
    ['answers any address with a page', () => new Response('<h1>Home</h1>', { status: 200 })],
  ])('a host that %s is left for the form\'s own door', async (_, answer) => {
    fetchSpy.mockResolvedValueOnce(answer()).mockResolvedValueOnce(subscribed());
    const form = mount();
    await press(form);
    expect(sentTo(fetchSpy)).toEqual([START, ELSEWHERE]);
    expect(shown(form)).toBe('Check your email.');
  });

  test('a form that asks questions sends its answers to the same door', async () => {
    fetchSpy.mockResolvedValueOnce(json(202, { sent: true, match: 42 }));
    const form = mount('moss-form');
    form.insertAdjacentHTML('afterbegin', '<div class="moss-form__field" data-field="town"><input name="town" value="Harbor"></div>');
    await press(form);
    expect(sentTo(fetchSpy)).toEqual([START]);
    expect(JSON.parse(fetchSpy.mock.calls[0][1]!.body as string).answers).toEqual({ town: 'Harbor' });
  });
});
