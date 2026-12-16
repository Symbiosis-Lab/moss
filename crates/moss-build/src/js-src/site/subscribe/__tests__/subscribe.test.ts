import { beforeEach, afterEach, describe, expect, test, vi, type MockInstance } from 'vitest';
import { hydrateSubscribeForm } from '../subscribe.js';
import '../../forms/forms.js';
import { COPY, langBucket } from '../i18n.js';
import { stubDialog } from '../../__tests__/dialog-stub.js';
import { OPEN_MS, QUIET_MS, VERIFYING } from '../captcha.js';

function mount(lang = 'en'): HTMLFormElement {
  document.documentElement.lang = lang;
  document.body.innerHTML = `
    <form class="moss-subscribe-form" data-position="inline" data-moss-hosted="true" data-state="idle"
          method="post" action="https://api.example.com/api/sites/my-site/subscribe">
      <input type="email" name="email" class="moss-input" required />
      <span class="moss-btn-slot">
        <button type="submit" class="moss-btn">
          <span class="moss-btn__label"></span>
          <span class="moss-btn__spinner"></span>
          <span class="moss-btn__check"><svg viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7"/></svg></span>
        </button>
      </span>
      <div class="moss-subscribe-status" aria-live="polite">
        <span data-copy="check-email" hidden></span>
        <span data-copy="error" hidden></span>
      </div>
      <span class="moss-subscribe-subscribed"></span>
    </form>`;
  return document.querySelector('form')!;
}

describe('langBucket', () => {
  test('routes zh-Hant, zh-TW, zh-HK to zh-hant', () => {
    expect(langBucket('zh-Hant')).toBe('zh-hant');
    expect(langBucket('zh-TW')).toBe('zh-hant');
    expect(langBucket('zh-HK')).toBe('zh-hant');
  });
  test('routes zh-Hans, zh-CN, bare zh to zh-hans', () => {
    expect(langBucket('zh-Hans')).toBe('zh-hans');
    expect(langBucket('zh-CN')).toBe('zh-hans');
    expect(langBucket('zh')).toBe('zh-hans');
  });
  test('routes German tags to de', () => {
    for (const tag of ['de', 'de-DE', 'de-AT', 'de_CH', 'deu']) {
      expect(langBucket(tag)).toBe('de');
    }
  });
  test('routes unknown/empty to en', () => {
    expect(langBucket('')).toBe('en');
    expect(langBucket(null)).toBe('en');
    expect(langBucket('fr')).toBe('en');
  });
  // Kept in sync with Rust `from_bcp47_lenient` (crates/moss-build/src/i18n.rs).
  test('underscore forms bucket by region, not collapse to Simplified', () => {
    expect(langBucket('zh_TW')).toBe('zh-hant');
    expect(langBucket('zh_HK')).toBe('zh-hant');
    expect(langBucket('zh_CN')).toBe('zh-hans');
  });
  test('Sinitic codes and bare scripts are Chinese, not en', () => {
    expect(langBucket('cmn')).toBe('zh-hans');
    expect(langBucket('zho')).toBe('zh-hans');
    expect(langBucket('yue-HK')).toBe('zh-hant');
    expect(langBucket('Hans')).toBe('zh-hans');
    expect(langBucket('Hant')).toBe('zh-hant');
    expect(langBucket('zh-Hans-HK')).toBe('zh-hans');
  });
});

describe('hydrateSubscribeForm', () => {
  let fetchSpy: MockInstance<typeof fetch>;
  beforeEach(() => {
    fetchSpy = vi.spyOn(globalThis, 'fetch');
  });
  afterEach(() => {
    fetchSpy.mockRestore();
    document.body.innerHTML = '';
  });

  test('seeds the button label and placeholder from the active lang', () => {
    const form = mount('zh-Hant');
    hydrateSubscribeForm(form);
    const input = form.querySelector('input')!;
    const label = form.querySelector('.moss-btn__label')!;
    expect(input.placeholder).toBe(COPY['zh-hant'].placeholder);
    expect(label.textContent).toBe(COPY['zh-hant'].label);
  });

  test('the override markers leave the author label and placeholder untouched', () => {
    const form = mount('zh-Hant');
    // As rendered for :::subscribe{button="申請" placeholder="您的邮箱"}
    form.dataset.buttonOverride = 'true';
    form.dataset.placeholderOverride = 'true';
    const input = form.querySelector('input')!;
    const label = form.querySelector('.moss-btn__label')!;
    input.placeholder = '您的邮箱';
    label.textContent = '申請';
    hydrateSubscribeForm(form);
    expect(input.placeholder).toBe('您的邮箱');
    expect(label.textContent).toBe('申請');
  });

  test('an authored placeholder survives without an authored button label', () => {
    const form = mount('zh-Hant');
    form.dataset.placeholderOverride = 'true';
    const input = form.querySelector('input')!;
    input.placeholder = 'Your email address';
    hydrateSubscribeForm(form);
    expect(input.placeholder).toBe('Your email address');
    expect(form.querySelector('.moss-btn__label')!.textContent).toBe(COPY['zh-hant'].label);
  });

  test('is idempotent — hydrating twice binds one submit handler', async () => {
    const form = mount('en');
    hydrateSubscribeForm(form);
    hydrateSubscribeForm(form);
    const input = form.querySelector('input')!;
    input.value = 'test@example.com';
    fetchSpy.mockResolvedValue(new Response(JSON.stringify({ subscribed: true, confirmationSent: true }), { status: 200 }));
    form.requestSubmit();
    await vi.waitFor(() => expect(form.dataset.state).toBe('success'));
    expect(fetchSpy).toHaveBeenCalledTimes(1);
  });

  test('re-hydrating after the runtime marker is stripped (idiomorph behavior) does not bind a second submit listener', () => {
    // Regression guard for the double-POST bug: idiomorph strips any
    // attribute the runtime added that isn't present in the freshly
    // rendered HTML — including a `data-moss-hydrated` guard flag, on the
    // very node whose listener it's supposed to protect. Simulate that by
    // clearing the (now-vestigial) dataset attribute directly, on the SAME
    // form element idiomorph would have preserved, and re-hydrating it the
    // way a post-morph `autoHydrate()` sweep does. Assert on listener
    // REGISTRATION count directly — asserting on fetch-call count would
    // pass even with two bound listeners, because the handler's own
    // `state === 'loading'` check makes the second (synchronously
    // re-entrant) invocation within the same submit a no-op regardless of
    // whether the identity guard worked.
    const form = mount('en');
    const addSpy = vi.spyOn(form, 'addEventListener');
    hydrateSubscribeForm(form);
    delete form.dataset.mossHydrated; // what idiomorph would do to the old attribute guard
    hydrateSubscribeForm(form);

    const submitBindCount = addSpy.mock.calls.filter(([type]) => type === 'submit').length;
    expect(submitBindCount).toBe(1);
  });

  test('moss-morph-patched hydrates a form that appears for the first time after a morph', () => {
    // The morph listener must also cover the "never hydrated yet" case —
    // e.g. a `:::subscribe` block that only exists in the post-morph DOM
    // (conditionally rendered, or added by a later edit) — not just the
    // re-bind-guard case above.
    document.body.innerHTML = '';
    const form = mount('en');
    // Not hydrated yet — no explicit hydrateSubscribeForm(form) call.
    document.dispatchEvent(new CustomEvent('moss-morph-patched'));

    const label = form.querySelector('.moss-btn__label')!;
    expect(label.textContent).toBe(COPY.en.label);
  });

  test('happy path: state goes idle → loading → success, check-email copy visible', async () => {
    const form = mount('en');
    hydrateSubscribeForm(form);
    const input = form.querySelector('input')!;
    input.value = 'test@example.com';

    let resolve!: (r: Response) => void;
    fetchSpy.mockReturnValue(new Promise<Response>((r) => { resolve = r; }));

    form.requestSubmit();
    await vi.waitFor(() => expect(form.dataset.state).toBe('loading'));

    resolve(new Response(JSON.stringify({ subscribed: true, confirmationSent: true }), { status: 200 }));
    await vi.waitFor(() => expect(form.dataset.state).toBe('success'));

    const checkEmail = form.querySelector<HTMLElement>('[data-copy="check-email"]')!;
    expect(checkEmail.hidden).toBe(false);
    expect(checkEmail.textContent).toBe(COPY.en.checkEmail);
  });

  test('a form written without field markup never sends an address that is not one', async () => {
    const form = mount('en');
    hydrateSubscribeForm(form);
    const input = form.querySelector('input')!;
    input.scrollIntoView = vi.fn(); // jsdom has none
    input.value = 'invalid';

    form.requestSubmit();
    await Promise.resolve();

    expect(fetchSpy).not.toHaveBeenCalled();
    expect(form.dataset.state).toBe('idle');
    expect(document.activeElement).toBe(input);
  });

  test('sends the page it is on, so the mailed link brings the reader back here', async () => {
    window.history.replaceState(null, '', '/notes/first/?ref=x#comments');
    const form = mount('en');
    hydrateSubscribeForm(form);
    form.querySelector('input')!.value = 'reader@example.com';
    fetchSpy.mockResolvedValue(new Response(JSON.stringify({ subscribed: true, confirmationSent: true }), { status: 200 }));
    form.requestSubmit();
    await vi.waitFor(() => expect(fetchSpy).toHaveBeenCalledTimes(1));
    expect(JSON.parse(fetchSpy.mock.calls[0][1]!.body as string).return).toBe('/notes/first/?ref=x#comments');
    window.history.replaceState(null, '', '/');
  });

  test.each(['en', 'de', 'zh-Hans', 'zh-Hant'])('words the subscribed line in the page language (%s)', (lang) => {
    const form = mount(lang);
    hydrateSubscribeForm(form);
    expect(form.querySelector('.moss-subscribe-subscribed')!.textContent).toBe(COPY[langBucket(lang)].subscribed);
  });

  test('a 2xx that does not say the address is subscribed is an error', async () => {
    for (const body of ['{}', 'not json', JSON.stringify({ subscribed: true }), JSON.stringify({ confirmationSent: true })]) {
      const form = mount('en');
      hydrateSubscribeForm(form);
      form.querySelector('input')!.value = 'odd@example.com';
      fetchSpy.mockResolvedValue(new Response(body, { status: 200 }));
      form.requestSubmit();
      await vi.waitFor(() => expect(form.dataset.state, body).toBe('error'));
      expect(form.querySelector<HTMLElement>('[data-copy="error"]')!.hidden, body).toBe(false);
      form.remove();
    }
  });

  test('error path: state = error, error copy visible', async () => {
    const form = mount('en');
    hydrateSubscribeForm(form);
    form.querySelector('input')!.value = 'bad@example.com';
    fetchSpy.mockResolvedValue(new Response(JSON.stringify({ error: 'Invalid email' }), { status: 400 }));

    form.requestSubmit();
    await vi.waitFor(() => expect(form.dataset.state).toBe('error'));

    const err = form.querySelector<HTMLElement>('[data-copy="error"]')!;
    expect(err.hidden).toBe(false);
    expect(err.textContent).toBe(COPY.en.error);
  });

  test('a service that takes no sign-ups for now says to try again later, in the page\'s language', async () => {
    for (const lang of ['en', 'de', 'zh-hans', 'zh-hant'] as const) {
      const form = mount(lang);
      hydrateSubscribeForm(form);
      form.querySelector('input')!.value = 'later@example.com';
      fetchSpy.mockResolvedValue(new Response(JSON.stringify({ error: 'Too many sign-ups' }), { status: 429 }));
      form.requestSubmit();
      await vi.waitFor(() => expect(form.dataset.state, lang).toBe('error'));
      expect(form.querySelector<HTMLElement>('[data-copy="error"]')!.textContent, lang).toBe(COPY[lang].tryLater);
      form.remove();
    }
  });

  test('empty input: goes to the field, fetch not called, state stays idle', () => {
    const form = mount('en');
    hydrateSubscribeForm(form);
    const input = form.querySelector('input')!;
    input.value = '   ';
    input.scrollIntoView = vi.fn(); // jsdom has none
    form.requestSubmit();
    expect(document.activeElement).toBe(input);
    expect(input.scrollIntoView).toHaveBeenCalled();
    expect(fetchSpy).not.toHaveBeenCalled();
    expect(form.dataset.state).toBe('idle');
  });

  test('success stays well past 4s: the confirm instruction is not timed out', async () => {
    vi.useFakeTimers();
    try {
      const form = mount('en');
      hydrateSubscribeForm(form);
      const input = form.querySelector<HTMLInputElement>('input')!;
      input.value = 'test@example.com';
      fetchSpy.mockResolvedValue(new Response(JSON.stringify({ subscribed: true, confirmationSent: true }), { status: 200 }));

      form.requestSubmit();
      await vi.waitFor(() => expect(form.dataset.state).toBe('success'));

      vi.advanceTimersByTime(60_000);
      expect(form.dataset.state).toBe('success');
      expect(input.value).toBe('test@example.com');
      const span = form.querySelector<HTMLElement>('[data-copy="check-email"]')!;
      expect(span.hidden).toBe(false);
      expect(span.textContent).toBe(COPY.en.checkEmail);
    } finally {
      vi.useRealTimers();
    }
  });

  test('typing in the field after success returns the form to idle and keeps what was typed', async () => {
    const form = mount('en');
    hydrateSubscribeForm(form);
    const input = form.querySelector<HTMLInputElement>('input')!;
    input.value = 'test@example.com';
    fetchSpy.mockResolvedValue(new Response(JSON.stringify({ subscribed: true, confirmationSent: true }), { status: 200 }));

    form.requestSubmit();
    await vi.waitFor(() => expect(form.dataset.state).toBe('success'));

    input.value = 'test@example.co';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    expect(form.dataset.state).toBe('idle');
    expect(input.value).toBe('test@example.co');
    expect(form.querySelector('button')!.hasAttribute('aria-disabled')).toBe(false);
  });

  test('typing while idle or after an error changes nothing', async () => {
    const form = mount('en');
    hydrateSubscribeForm(form);
    const input = form.querySelector<HTMLInputElement>('input')!;
    input.dispatchEvent(new Event('input', { bubbles: true }));
    expect(form.dataset.state).toBe('idle');

    input.value = 'x@example.com';
    fetchSpy.mockResolvedValue(new Response('{}', { status: 500 }));
    form.requestSubmit();
    await vi.waitFor(() => expect(form.dataset.state).toBe('error'));
    input.dispatchEvent(new Event('input', { bubbles: true }));
    expect(form.dataset.state).toBe('error');
  });

  test('tap-to-revert: clicking the circle in success state returns to idle', async () => {
    const form = mount('en');
    hydrateSubscribeForm(form);
    const input = form.querySelector<HTMLInputElement>('input')!;
    input.value = 'test@example.com';
    fetchSpy.mockResolvedValue(new Response(JSON.stringify({ subscribed: true, confirmationSent: true }), { status: 200 }));

    form.requestSubmit();
    await vi.waitFor(() => expect(form.dataset.state).toBe('success'));

    form.querySelector<HTMLButtonElement>('button')!.click();
    expect(form.dataset.state).toBe('idle');
    expect(input.value).toBe('');
  });

});

function makePreviewForm(): HTMLFormElement {
  document.body.innerHTML = `
    <form class="moss-subscribe-form" data-moss-hosted="true" data-position="inline" data-button-override="true"
          method="post" action="https://api.mosspub.com/api/sites/x/subscribe">
      <input type="email" />
      <span class="moss-btn-slot">
        <button type="submit"><span class="moss-btn__label">Request access</span></button>
      </span>
      <div class="moss-subscribe-status" aria-live="polite">
        <span data-copy="check-email" hidden></span>
        <span data-copy="error" hidden></span>
      </div>
    </form>`;
  return document.querySelector('form')!;
}

describe('subscribe preview mode', () => {
  let fetchSpy: MockInstance<typeof fetch>;
  beforeEach(() => {
    fetchSpy = vi.spyOn(globalThis, 'fetch');
    vi.useFakeTimers();
  });
  afterEach(() => {
    fetchSpy.mockRestore();
    vi.useRealTimers();
    document.body.removeAttribute('data-moss-preview');
  });

  test('runs success animation without fetching or inline hint in preview', async () => {
    document.body.setAttribute('data-moss-preview', '');
    const form = makePreviewForm();
    hydrateSubscribeForm(form);
    (form.querySelector('input')!).value = 'a@b.com';

    form.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    expect(form.dataset.state).toBe('loading');

    await vi.advanceTimersByTimeAsync(700);

    expect(fetchSpy).not.toHaveBeenCalled();
    expect(form.dataset.state).toBe('success');
    // The "local preview" hint is now a CSS hover tooltip on the button —
    // it must NOT be rendered inline in the status area anymore.
    expect(form.querySelector('[data-copy="preview-hint"]')).toBeNull();
  });

  test('preview success reveals the check-email status copy like a real submit', async () => {
    document.body.setAttribute('data-moss-preview', '');
    const form = makePreviewForm();
    hydrateSubscribeForm(form);
    (form.querySelector('input')!).value = 'a@b.com';

    form.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    await vi.advanceTimersByTimeAsync(700);

    expect(form.dataset.state).toBe('success');
    const span = form.querySelector<HTMLElement>('[data-copy="check-email"]')!;
    expect(span.hidden).toBe(false);
    expect(span.textContent).toBe(COPY.en.checkEmail);
    expect(form.querySelector<HTMLElement>('.moss-subscribe-status')!.dataset.state).toBe('check-email');
  });
});

describe('the service asks for its bot check', () => {
  const CAPTCHA = 'https://api.example.com/captcha/';
  let posts: number;
  let reports: RequestInit[];
  let fetchSpy: MockInstance<typeof fetch>;
  beforeEach(() => {
    stubDialog();
    vi.useFakeTimers();
    posts = 0;
    reports = [];
    fetchSpy = vi.spyOn(globalThis, 'fetch').mockImplementation(async (url, init) => {
      if (url === CAPTCHA + 'report') { reports.push(init!); return new Response(null, { status: 204 }); }
      posts += 1;
      return posts === 1
        ? new Response(JSON.stringify({ need_captcha: true, captcha_url: CAPTCHA }), { status: 403 })
        : new Response(JSON.stringify({ subscribed: true, confirmationSent: true }));
    });
  });
  afterEach(() => {
    fetchSpy.mockRestore();
    vi.useRealTimers();
    document.body.innerHTML = '';
  });

  const dialog = () => document.querySelector('dialog');
  const tell = (state: string) =>
    window.dispatchEvent(new MessageEvent('message', { data: { moss_captcha: state }, source: dialog()!.querySelector('iframe')!.contentWindow }));
  const submit = async (): Promise<HTMLFormElement> => {
    const form = mount('en');
    hydrateSubscribeForm(form);
    form.querySelector('input')!.value = 'reader@example.org';
    form.requestSubmit();
    await vi.advanceTimersByTimeAsync(0);
    return form;
  };

  test('loads the captcha page out of sight and subscribes once it passes', async () => {
    const form = await submit();
    const frame = dialog()!.querySelector('iframe')!;
    expect(frame.src).toContain(CAPTCHA + '?quiet=1&t=');
    expect(frame.title).toBe(VERIFYING.en);
    expect(dialog()!.style.visibility).toBe('hidden');
    expect(form.dataset.state).toBe('loading');

    tell('passed');
    await vi.advanceTimersByTimeAsync(0);
    expect(posts).toBe(2);
    expect(form.dataset.state).toBe('success');
    expect(dialog()).toBeNull();
  });

  test('shows the check only when Turnstile needs the reader, and takes focus then', async () => {
    await submit();
    tell('interactive');
    expect(dialog()!.style.visibility).toBe('');
    expect(dialog()!.open).toBe(true);
    expect(dialog()!.contains(document.activeElement)).toBe(true);
  });

  test('every send gives up after thirty seconds, so a stalled request ends in the error', async () => {
    const timeout = vi.spyOn(AbortSignal, 'timeout');
    await submit();
    expect(timeout).toHaveBeenCalledWith(30000);
    expect((fetchSpy.mock.calls[0][1] as RequestInit).signal).toBeInstanceOf(AbortSignal);
    timeout.mockRestore();
  });

  const reported = () => reports.map((init) => [init.mode, String(init.body)]);

  test('a check that cannot finish is reported, and the same request sent again', async () => {
    const form = await submit();
    tell('failed');
    await vi.advanceTimersByTimeAsync(0);
    expect(reported()).toEqual([['no-cors', 'reason=frame']]);
    expect(posts).toBe(2);
    expect(fetchSpy.mock.calls.filter(([url]) => url === form.action).map(([, init]) => init?.body))
      .toEqual(Array(2).fill(fetchSpy.mock.calls[0][1]?.body));
    expect(form.dataset.state).toBe('success');
    expect(dialog()).toBeNull();
  });

  test('a check page that never answers lets the reader through after its wait', async () => {
    const form = await submit();
    await vi.advanceTimersByTimeAsync(QUIET_MS - 1);
    expect(form.dataset.state).toBe('loading');
    expect(posts).toBe(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(reported()).toHaveLength(1);
    expect(posts).toBe(2);
    expect(form.dataset.state).toBe('success');
    expect(dialog()).toBeNull();
  });

  test('a reader with the puzzle open keeps it past that wait, up to a minute, then goes through', async () => {
    const form = await submit();
    tell('interactive');
    await vi.advanceTimersByTimeAsync(QUIET_MS * 2);
    expect(dialog()).not.toBeNull();
    expect(form.dataset.state).toBe('loading');
    expect(OPEN_MS).toBeLessThanOrEqual(60000);
    await vi.advanceTimersByTimeAsync(OPEN_MS - QUIET_MS * 2);
    expect(reported()).toHaveLength(1);
    expect(form.dataset.state).toBe('success');
    expect(dialog()).toBeNull();
  });

  test('stops after two checks in one press and says the check did not pass', async () => {
    fetchSpy.mockImplementation(async (url) => {
      if (url === CAPTCHA + 'report') return new Response(null, { status: 204 });
      posts += 1;
      return new Response(JSON.stringify({ need_captcha: true, captcha_url: CAPTCHA }), { status: 403 });
    });
    const form = await submit();
    tell('passed');
    await vi.advanceTimersByTimeAsync(0);
    tell('passed');
    await vi.advanceTimersByTimeAsync(0);
    expect(posts).toBe(3);
    expect(form.dataset.state).toBe('error');
    expect(form.querySelector<HTMLElement>('[data-copy="error"]')!.textContent).toBe(COPY.en.verifyFailed);
    expect(dialog()).toBeNull();
  });

  test('Escape inside the check, reported by the page, closes it like Escape outside', async () => {
    const form = await submit();
    tell('interactive');
    tell('cancelled');
    await vi.advanceTimersByTimeAsync(0);
    expect(form.dataset.state).toBe('idle');
    expect(posts).toBe(1);
    expect(dialog()).toBeNull();
  });

  test('closing the check returns the form to idle without an error', async () => {
    const form = await submit();
    tell('interactive');
    dialog()!.close(); // what the browser does on Escape
    await vi.advanceTimersByTimeAsync(0);
    expect(form.dataset.state).toBe('idle');
    expect(posts).toBe(1);
    expect(form.querySelector<HTMLElement>('[data-copy="error"]')!.hidden).toBe(true);
  });
});
