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
const early = () => [...document.querySelectorAll<HTMLIFrameElement>('body > div > iframe')];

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
    expect(frame.src).toBe(`${CAPTCHA}?quiet=1&early=1`);
    expect(frame.parentElement!.style.visibility).toBe('hidden');
    expect(frame.tabIndex).toBe(-1);
    expect(frame.parentElement!.getAttribute('aria-hidden')).toBe('true');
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

describe('a press while the early check runs', () => {
  let posts: number[];
  let reports: number;
  /** The service: refuses a post until something clears the visitor. */
  let cleared: boolean;
  let page: string;
  beforeEach(() => {
    vi.useFakeTimers();
    stubDialog();
    [posts, reports, cleared, page] = [[], 0, false, CAPTCHA];
    vi.spyOn(globalThis, 'fetch').mockImplementation(async (url) => {
      if (String(url).endsWith('report')) {
        reports++;
        cleared = true;
        return new Response(null, { status: 204 });
      }
      posts.push(cleared ? 200 : 403);
      return cleared
        ? new Response(JSON.stringify({ subscribed: true, confirmationSent: true }))
        : new Response(JSON.stringify({ need_captcha: true, captcha_url: page }), { status: 403 });
    });
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  const form = () => document.querySelector('form')!;
  const state = () => form().dataset.state ?? 'idle';
  const own = () => document.querySelector<HTMLIFrameElement>('dialog iframe');
  const after = (seconds: number) => vi.advanceTimersByTimeAsync(seconds * 1000);
  const says = (frame: HTMLIFrameElement, word: string) =>
    window.dispatchEvent(new MessageEvent('message', { data: { moss_captcha: word }, source: frame.contentWindow }));
  /** The service took a pass, or a report made after the press asked, and its page says so with the one word. */
  const clears = (frame: HTMLIFrameElement) => {
    cleared = true;
    says(frame, 'passed');
  };
  const enter = () => {
    document.body.innerHTML = formHtml();
    arrive();
    fields()[0].focus();
  };
  const press = async () => {
    fields()[0].value = 'reader@example.org';
    form().requestSubmit();
    await after(0);
    expect(posts).toEqual([403]);
  };

  test("both checks silent and a press at 22 s: over when the second gives up, not 15 s after the press", async () => {
    enter();
    await after(15);
    says(early()[0], 'passed'); // the first check's stall, which nothing had asked for
    await after(7);
    await press();
    expect(own()).toBeNull();
    await after(1);
    clears(early()[1]);
    await after(0);
    expect(state()).toBe('success');
    expect(posts).toEqual([403, 200]);
  });

  test('silent for 8 s it starts a second beside the first, and never a third', async () => {
    enter();
    await after(7.9);
    expect(early()).toHaveLength(1);
    await after(0.2);
    expect(early().map((f) => f.src)).toEqual([`${CAPTCHA}?quiet=1&early=1`, `${CAPTCHA}?quiet=1&early=2`]);
    await after(60);
    expect(early()).toHaveLength(2);
  });

  test.each(['passed', 'failed', 'interactive'])('no second one after the first says %s', async (word) => {
    enter();
    await after(2);
    says(early()[0], word);
    await after(30);
    expect(early()).toHaveLength(0);
  });

  test('a pass ends the wait, with no check of its own and one more post', async () => {
    enter();
    await after(1);
    await press();
    clears(early()[0]);
    await after(0);
    expect(state()).toBe('success');
    expect(own()).toBeNull();
    await after(60);
    expect(posts).toEqual([403, 200]);
    expect(reports).toBe(0);
  });

  test("a press before the 8 s makes the second check its own, and either's pass counts", async () => {
    for (const passes of [() => early()[0], () => own()!]) {
      [posts, cleared] = [[], false];
      enter();
      await after(3);
      await press();
      await after(4.9);
      expect(own()).toBeNull();
      await after(0.2);
      expect(own()).not.toBeNull();
      expect(early()).toHaveLength(1);
      clears(passes());
      await after(0);
      expect(state()).toBe('success');
      expect(document.querySelector('dialog')).toBeNull();
      expect(posts).toEqual([403, 200]);
    }
  });

  test('sent to the lighter page, which gives up sooner, the press asks there at once and an early pass still counts', async () => {
    page = `${CAPTCHA}watch/`;
    enter();
    await after(1);
    await press();
    expect(own()!.src).toContain('/captcha/watch/?quiet=1');
    clears(early()[0]);
    await after(0);
    expect(state()).toBe('success');
    expect(posts).toEqual([403, 200]);
  });

  test('once the press has its answer no early check is left to report', async () => {
    enter();
    await after(3);
    await press();
    await after(6);
    clears(own()!);
    await after(0);
    expect(state()).toBe('success');
    expect(early()).toHaveLength(0);
  });

  test("the first check's stall does not end the wait while another runs", async () => {
    enter();
    await after(3);
    await press();
    await after(12);
    clears(early()[0]);
    await after(0);
    expect(state()).toBe('loading');
    clears(own()!);
    await after(0);
    expect(posts).toEqual([403, 200]);
  });

  test('a stalled check that says passed again has passed', async () => {
    enter();
    await after(15);
    says(early()[0], 'passed');
    await after(3);
    await press();
    clears(early()[0]);
    await after(0);
    expect(state()).toBe('success');
  });

  test('a pass still counts when every early check had stalled before the press', async () => {
    enter();
    await after(23);
    early().forEach((frame) => says(frame, 'passed'));
    await after(1);
    await press();
    expect(own()).not.toBeNull();
    clears(early()[1]);
    await after(0);
    expect(state()).toBe('success');
  });

  test('an answer in the last second before the service gives up is not taken for a pass while another check runs', async () => {
    enter();
    await after(9);
    await press();
    await after(5.5);
    clears(early()[0]);
    await after(0);
    expect(state()).toBe('loading');
  });

  test('sent to the lighter page, the press has the second check, and no third begins', async () => {
    page = `${CAPTCHA}watch/`;
    enter();
    await after(1);
    await press();
    await after(10);
    expect([early().length, own() !== null]).toEqual([1, true]);
  });

  test('nothing ever answers: reported, then posted, 15 s after the press', async () => {
    enter();
    await after(3);
    await press();
    await after(14.9);
    expect([state(), reports]).toEqual(['loading', 0]);
    await after(0.2);
    expect([state(), reports]).toEqual(['success', 1]);
    expect(posts).toEqual([403, 200]);
  });

  test.each([['before the press', true], ['after it', false]])('a puzzle wanted %s shows in a check of its own, and no other check ends it', async (_, before) => {
    enter();
    await after(9);
    const [first, second] = early();
    if (before) says(second, 'interactive');
    await press();
    if (!before) says(second, 'interactive');
    await after(before ? 0 : 0.1);
    if (before) {
      says(first, 'interactive');
      await after(0);
    }
    says(own()!, 'interactive');
    expect(document.querySelector('dialog')!.open).toBe(true);
    says(first, 'passed');
    await after(40);
    expect(state()).toBe('loading');
    expect(document.querySelector('dialog')!.open).toBe(true);
    clears(own()!);
    await after(0);
    expect(posts).toEqual([403, 200]);
  });

  // Seconds: the press after entering, the wait before any check wants the reader, and the latest its box may show after the press.
  test.each([
    [1, 8, 15],
    [1, 10, 17],
    [9, 8.5, 8.5],
    [11, 10, 10],
    [13, 12, 12],
  ])('pressed at %s s and wanted after %s s, the reader gets the box', async (pressAt, wantedAfter, shownBy) => {
    enter();
    const wants = new Map<HTMLIFrameElement, number>();
    const pass = async (seconds: number) => {
      for (let t = 0; t < seconds * 2; t++) {
        for (const frame of [...early(), own()]) {
          if (!frame) continue;
          const age = (wants.get(frame) ?? 0) + 0.5;
          wants.set(frame, age);
          if (age === wantedAfter + 0.5) says(frame, 'interactive');
        }
        await after(0.5);
      }
    };
    await pass(pressAt);
    await press();
    await pass(shownBy + 1);
    expect(document.querySelector('dialog')?.open).toBe(true);
    await after(44);
    expect([state(), reports]).toEqual(['loading', 0]);
  });

  test('a second address after a pass gets a check of its own', async () => {
    enter();
    await after(1);
    clears(early()[0]);
    fields()[0].value = 'reader@example.org';
    form().requestSubmit();
    await after(0);
    expect(posts).toEqual([200]);
    [posts, cleared] = [[], false];
    form().dataset.state = 'idle';
    await press();
    expect(own()).not.toBeNull();
  });

  test("a pass said by any other window is not the check's", async () => {
    enter();
    await press();
    window.dispatchEvent(new MessageEvent('message', { data: { moss_captcha: 'passed' }, source: window }));
    await after(1);
    expect(posts).toEqual([403]);
  });
});
