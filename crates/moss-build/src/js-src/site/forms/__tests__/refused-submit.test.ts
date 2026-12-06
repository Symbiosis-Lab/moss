// Every kind of moss form, pressed with nothing filled in: the press is refused
// and says why, beside the field and in the announced status line, with focus
// on the first field to fix, and nothing is sent.
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

const COPY = `<div hidden><span data-copy="required">Fill this in.</span><span data-copy="format">Check this value.</span><span data-copy="email">Enter an email address like name@example.com.</span><span data-copy="pick_one">Select at least one.</span><span data-copy="left">Still to fill in:</span><span data-copy="sep">, </span></div>`;
const BUTTON = `<span class="moss-btn-slot"><button type="submit" class="moss-btn"><span class="moss-btn__label">Send</span></button></span>`;

let fetchSpy: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}; // jsdom has none
  vi.resetModules();
  document.documentElement.lang = 'en';
  document.body.removeAttribute('data-moss-preview');
  fetchSpy = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response('{}', { status: 200 }));
});
afterEach(() => {
  fetchSpy.mockRestore();
  document.body.innerHTML = '';
});

/** What a person can see and hear after the press. */
function refusal(form: HTMLFormElement) {
  const status = form.querySelector<HTMLElement>('.moss-form__status')!;
  const reasons = Array.from(form.querySelectorAll<HTMLElement>('.moss-form__error')).filter((e) => !e.hidden && e.textContent);
  const focused = document.activeElement as HTMLElement;
  return {
    announced: status.getAttribute('aria-live') !== null && (status.textContent ?? '').trim(),
    reasons: reasons.map((e) => e.textContent),
    focusedInvalid: focused?.getAttribute('aria-invalid') === 'true' ? (focused as HTMLInputElement).name : null,
    describedBy: (focused?.getAttribute('aria-describedby') ?? '').split(' ').filter((id) => id && document.getElementById(id)?.textContent),
  };
}

test('a request form names each empty field beside it and in the status line', async () => {
  document.body.innerHTML = `<div class="moss-form" data-state="idle"><form method="post" action="https://forms.example/f/ask" data-moss-form="ask" data-next="/thanks/">
    <div class="moss-form__field" data-field="your_name"><label class="moss-form__label" for="ask-your_name">Your name</label><input class="moss-input" id="ask-your_name" name="your_name" required><p class="moss-form__error" id="ask-your_name-error" hidden></p></div>
    <div class="moss-form__field" data-field="phone"><label class="moss-form__label" for="ask-phone">Phone</label><input class="moss-input" type="tel" id="ask-phone" name="phone" required><p class="moss-form__error" id="ask-phone-error" hidden></p></div>
    ${BUTTON}<p class="moss-form__status" id="ask-status" aria-live="polite"></p>${COPY}</form></div>`;
  await import('../forms.js');
  const form = document.querySelector('form')!;
  form.requestSubmit();
  const r = refusal(form);
  expect(r.reasons).toEqual(['Fill this in.', 'Fill this in.']);
  expect(r.announced).toBe('Still to fill in: Your name, Phone');
  expect(r.focusedInvalid).toBe('your_name');
  expect(r.describedBy).toEqual(['ask-your_name-error']);
  expect(fetchSpy).not.toHaveBeenCalled();
});

test('a subscribe form with questions does the same', async () => {
  document.body.innerHTML = `<div class="moss-subscribe moss-form" data-state="idle"><form class="moss-subscribe-form" data-position="stacked" data-moss-hosted="true" method="post" action="https://api.example.com/api/sites/s/subscribe">
    <div class="moss-form__field" data-field="email"><label class="moss-form__label" for="q-email">Email</label><input class="moss-input" type="email" id="q-email" name="email" required><p class="moss-form__error" id="q-email-error" hidden></p></div>
    ${BUTTON}<p class="moss-form__status" id="q-status" aria-live="polite"></p>
    <div class="moss-subscribe-status" aria-live="polite"><span data-copy="check-email" hidden></span><span data-copy="error" hidden></span></div>${COPY}</form></div>`;
  await import('../forms.js');
  const form = document.querySelector('form')!;
  form.requestSubmit();
  const r = refusal(form);
  expect(r.reasons).toEqual(['Fill this in.']);
  expect(r.announced).toBe('Still to fill in: Email');
  expect(r.focusedInvalid).toBe('email');
  expect(fetchSpy).not.toHaveBeenCalled();
});

test('the one-line subscribe form says it under the row, and a malformed address is told how to fix it', async () => {
  document.body.innerHTML = `<div class="moss-subscribe" data-state="idle"><form class="moss-subscribe-form" data-position="inline" data-moss-hosted="true" method="post" action="https://api.example.com/api/sites/s/subscribe">
    <input type="email" name="email" class="moss-input" aria-label="Email address" required data-field="email">
    ${BUTTON}<div class="moss-form__status" aria-live="polite"></div>
    <div class="moss-subscribe-status" aria-live="polite"><span data-copy="check-email" hidden></span><span data-copy="error" hidden></span></div>${COPY}</form></div>`;
  await import('../forms.js');
  const form = document.querySelector('form')!;
  form.requestSubmit();
  let r = refusal(form);
  expect(r.announced).toBe('Still to fill in: Email address');
  expect(r.focusedInvalid).toBe('email');
  expect(r.describedBy).toEqual([form.querySelector('.moss-form__status')!.id]);
  form.querySelector('input')!.value = 'not-an-address';
  form.requestSubmit();
  r = refusal(form);
  expect(r.announced).toBe('Enter an email address like name@example.com.');
  expect(fetchSpy).not.toHaveBeenCalled();
});

test('the comment form names what is missing in its status line', async () => {
  document.body.innerHTML = `<section id="moss-comments"><div id="default-form-slot"><form class="comment-form" data-state="idle" id="moss-comment-form" data-server-url="https://comments.example" data-site-name="s" data-page-key="/p/" data-page-title="P">
    <textarea id="moss-comment-text" name="content" required placeholder="Add a comment" aria-label="Add a comment" data-field="content"></textarea>
    <input type="text" name="name" class="comment-field" placeholder="Name" aria-label="Name" required data-field="name">
    <input type="email" name="email" class="comment-field" placeholder="Email" aria-label="Email" required data-field="email">
    <input type="text" name="link" class="comment-field" placeholder="Website">
    <div class="moss-btn-slot"><button type="submit" class="moss-btn">Reply</button></div>
    <div class="comment-form-status moss-form__status" id="moss-comment-status" aria-live="assertive"></div>${COPY}</form></div><ol class="comment-list"></ol></section>`;
  await import('../../comments/artalk');
  const form = document.querySelector('form')!;
  form.requestSubmit();
  const r = refusal(form);
  expect(r.announced).toBe('Still to fill in: Add a comment, Name, Email');
  expect(r.focusedInvalid).toBe('content');
  expect(r.describedBy).toEqual(['moss-comment-status']);
  await Promise.resolve();
  expect(fetchSpy).not.toHaveBeenCalledWith(expect.stringContaining('/api/v2/comments'), expect.objectContaining({ method: 'POST' }));
});

/** A form a plugin draws itself, with a time picker of toggle buttons and its own words for it. */
function pluginForm(): string {
  return `<form class="form" data-moss-check>
    <div data-field="start" data-required="true" data-missing="Choose a time"><span data-field-name>Time</span><button type="button" aria-pressed="false">10:00</button><span class="err moss-form__error" id="err-start" hidden></span></div>
    <label class="field" data-field="mobile" for="f-mobile"><span class="lab moss-form__label">Mobile</span><input id="f-mobile" name="mobile" type="tel" required><span class="err moss-form__error" id="err-mobile" hidden></span></label>
    <button type="submit">Pay $600</button><p class="moss-form__status" aria-live="polite"></p>${COPY}</form>`;
}

test('a plugin form that asks to be checked is refused before its own handler runs, with its own words', async () => {
  document.body.innerHTML = pluginForm();
  await import('../forms.js');
  const form = document.querySelector('form')!;
  const own = vi.fn((e: Event) => e.preventDefault());
  form.addEventListener('submit', own);
  form.requestSubmit();
  const r = refusal(form);
  expect(own).not.toHaveBeenCalled();
  expect(r.reasons).toEqual(['Choose a time', 'Fill this in.']);
  expect(r.announced).toBe('Still to fill in: Time, Mobile');
  expect(document.activeElement?.textContent).toBe('10:00');

  form.querySelector('[aria-pressed]')!.setAttribute('aria-pressed', 'true');
  form.querySelector<HTMLInputElement>('#f-mobile')!.value = '+1 555 0100';
  form.requestSubmit();
  expect(own).toHaveBeenCalledTimes(1);
});

test('a plugin form drawn after the page loaded gets the same answer, not the browser bubble', async () => {
  await import('../forms.js');
  document.body.innerHTML = pluginForm();
  const form = document.querySelector('form')!;
  const own = vi.fn((e: Event) => e.preventDefault());
  form.addEventListener('submit', own);
  form.requestSubmit();
  expect(own).not.toHaveBeenCalled();
  expect(refusal(form).announced).toBe('Still to fill in: Time, Mobile');
  expect(form.noValidate).toBe(true);
});
