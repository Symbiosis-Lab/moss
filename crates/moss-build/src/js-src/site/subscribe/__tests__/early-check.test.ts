/** The bot check begins when the reader enters the email field, so a pass is there before the press. */
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import '../../forms/forms.js';
import { stubDialog } from '../../__tests__/dialog-stub.js';

const HOSTED = 'https://api.example.com/api/sites/my-site/subscribe';
const CAPTCHA = 'https://api.example.com/captcha/';

const formHtml = (action = HOSTED, attrs = 'data-moss-hosted="true"') => `
  <form class="moss-subscribe-form" ${attrs} method="post" action="${action}">
    <input type="email" name="email" class="moss-input" required />
    <span class="moss-btn-slot"><button type="submit" class="moss-btn"><span class="moss-btn__label"></span></button></span>
    <div class="moss-subscribe-status"><span data-copy="check-email" hidden></span><span data-copy="error" hidden></span></div>
  </form>`;

/** The form script finds its forms on a page, as it does when it arrives. */
const arrive = () => document.dispatchEvent(new Event('moss-morph-patched'));
const fields = () => [...document.querySelectorAll<HTMLInputElement>('input[type="email"]')];
const early = () => [...document.querySelectorAll<HTMLIFrameElement>('body > iframe')];

afterEach(() => {
  document.body.innerHTML = '';
  document.body.removeAttribute('data-moss-preview');
});

describe('the early bot check', () => {
  test.each([HOSTED, 'https://api.example.com/sites/my-site/subscribe'])('waits for the reader to enter the field, then loads out of sight and out of reach (%s)', (action) => {
    document.body.innerHTML = formHtml(action);
    arrive();
    expect(early()).toHaveLength(0);
    fields()[0].focus();
    const [frame] = early();
    expect(frame.src).toBe(`${CAPTCHA}watch/?quiet=1`);
    expect(frame.style.visibility).toBe('hidden');
    expect(frame.tabIndex).toBe(-1);
    expect(frame.getAttribute('aria-hidden')).toBe('true');
    expect(document.activeElement).toBe(fields()[0]);
  });

  test('loads once a page, however often and in whichever form the reader enters', () => {
    document.body.innerHTML = formHtml() + formHtml();
    arrive();
    for (const field of [...fields(), ...fields()]) field.focus();
    expect(early()).toHaveLength(1);
  });

  test('a field that had focus before the script arrived counts as entered', () => {
    document.body.innerHTML = formHtml();
    fields()[0].focus();
    arrive();
    expect(early()).toHaveLength(1);
  });

  test.each([
    ["a list page's sign-in box", '/_moss/account/start', 'data-moss-hosted="true" data-door="list"'],
    ["a subscribers' page box", HOSTED, 'data-moss-hosted="true" data-door="members"'],
    ['a form on a site not published yet', '#', 'data-moss-hosted="true" data-moss-pending="true"'],
    ["another provider's form", 'https://lists.example.org/join', ''],
    ["a site's own endpoint under moss's markup", 'https://lists.example.org/join', 'data-moss-hosted="true"'],
  ])('never loads for %s', (_, action, attrs) => {
    document.body.innerHTML = formHtml(action, attrs);
    fields()[0].focus();
    arrive();
    fields()[0].blur();
    fields()[0].focus();
    expect(early()).toHaveLength(0);
  });

  test('never loads in the preview', () => {
    document.body.setAttribute('data-moss-preview', '');
    document.body.innerHTML = formHtml();
    fields()[0].focus();
    arrive();
    fields()[0].blur();
    fields()[0].focus();
    expect(early()).toHaveLength(0);
  });
});

describe('a press before the early check has passed', () => {
  let page: string;
  beforeEach(() => {
    stubDialog();
    let posts = 0;
    vi.spyOn(globalThis, 'fetch').mockImplementation(async () => (posts++ === 0
      ? new Response(JSON.stringify({ need_captcha: true, captcha_url: page }), { status: 403 })
      : new Response(JSON.stringify({ subscribed: true, confirmationSent: true }))));
  });
  afterEach(() => vi.restoreAllMocks());

  const says = (source: Window | null, state: string) =>
    window.dispatchEvent(new MessageEvent('message', { data: { moss_captcha: state }, source }));
  const own = () => document.querySelector<HTMLIFrameElement>('dialog iframe');
  const settle = () => new Promise((done) => setTimeout(done));

  /** The reader enters the field, the early check says `states`, and the press is refused with `captchaUrl`. */
  async function refused(captchaUrl: string, states: string[] = []): Promise<[HTMLFormElement, HTMLIFrameElement]> {
    page = captchaUrl;
    document.body.innerHTML = formHtml();
    arrive();
    const form = document.querySelector('form')!;
    fields()[0].focus();
    const [frame] = early();
    expect(frame).toBeDefined();
    states.forEach((state) => says(frame.contentWindow, state));
    expect(form.dataset.state ?? 'idle').toBe('idle');
    fields()[0].value = 'reader@example.org';
    form.requestSubmit();
    await vi.waitFor(() => expect(own()).not.toBeNull());
    return [form, frame];
  }

  /** The press's own check still runs, unseen, and is what lets the post through. */
  async function ownCheckDecides(form: HTMLFormElement): Promise<void> {
    await settle();
    expect(form.dataset.state).toBe('loading');
    expect(document.querySelector('dialog')!.open).toBe(false);
    expect(fetch).toHaveBeenCalledTimes(1);
    says(own()!.contentWindow, 'passed');
    await vi.waitFor(() => expect(form.dataset.state).toBe('success'));
    expect(fetch).toHaveBeenCalledTimes(2);
  }

  test('a pass from the early check on the page the press was sent to ends the press\'s own, with one more post', async () => {
    const [form, frame] = await refused(`${CAPTCHA}watch/`);
    const ownWindow = own()!.contentWindow;
    says(frame.contentWindow, 'passed');
    await vi.waitFor(() => expect(form.dataset.state).toBe('success'));
    expect(document.querySelector('dialog')).toBeNull();
    says(ownWindow, 'failed');
    says(frame.contentWindow, 'passed');
    await settle();
    expect(fetch).toHaveBeenCalledTimes(2);
  });

  test('a pass from the early check is no answer when the press was sent to another page', async () => {
    const [form, frame] = await refused(CAPTCHA);
    says(frame.contentWindow, 'passed');
    await ownCheckDecides(form);
  });

  test("a pass said by any other window is not the check's", async () => {
    const [form] = await refused(`${CAPTCHA}watch/`);
    says(window, 'passed');
    says(null, 'passed');
    await ownCheckDecides(form);
  });

  test.each([['says nothing', []], ['fails', ['failed']], ['wants the reader', ['interactive', 'cancelled']]])('an early check that %s changes nothing, before the press or during it', async (_, states) => {
    const [form, frame] = await refused(`${CAPTCHA}watch/`, states);
    states.forEach((state) => says(frame.contentWindow, state));
    await ownCheckDecides(form);
  });
});
