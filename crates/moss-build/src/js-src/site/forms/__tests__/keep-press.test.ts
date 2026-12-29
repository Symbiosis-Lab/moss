// Which presses are kept when the page moves the button away before release.
// jsdom lays nothing out, so each test says where the button is and what lies
// under the pointer; tests/render-gates/site/press-kept.spec.ts asks real engines.
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { keepPresses } from '../keep-press.js';

const FORMS = 'form[data-moss-form], form.moss-subscribe-form, form[data-moss-check]';
const AT = { clientX: 50, clientY: 20 };
keepPresses(FORMS);

let under: Element | null;
beforeEach(() => {
  vi.useFakeTimers();
  under = document.body;
  document.elementFromPoint = () => under;
});
afterEach(() => {
  vi.runAllTimers();
  vi.useRealTimers();
  document.body.innerHTML = '';
});

function draw(attrs: string) {
  document.body.innerHTML = `<form ${attrs}><input type="email"><button type="submit"><span>Send</span></button><button type="button">Other</button></form><a href="#x">Below</a>`;
  const form = document.querySelector('form')!;
  const sent = vi.fn((e: Event) => e.preventDefault());
  form.addEventListener('submit', sent);
  const [button, other] = document.querySelectorAll('button');
  for (const b of [button, other]) b.getBoundingClientRect = () => new DOMRect(0, 0, 100, 40);
  return { sent, button, other, field: form.querySelector('input')! };
}

const pointer = (type: string, on: EventTarget, at = AT, init: MouseEventInit = {}) =>
  on.dispatchEvent(Object.assign(new MouseEvent(type, { bubbles: true, cancelable: true, ...at, ...init }), { pointerId: 1, isPrimary: true }));

test.each(['data-moss-form', 'class="moss-subscribe-form"', 'data-moss-check'])('a form with %s keeps the press', (attrs) => {
  const { sent, button } = draw(attrs);
  pointer('pointerdown', button.firstElementChild!);
  pointer('pointerup', document.body);
  expect(sent).toHaveBeenCalledTimes(1);
});

test('the address field losing focus to the press does not drop it', () => {
  const { sent, button, field } = draw('data-moss-check');
  field.focus();
  pointer('pointerdown', button);
  field.blur();
  pointer('pointerup', document.body);
  expect(sent).toHaveBeenCalledTimes(1);
});

test('a release still over the button is left to the browser', () => {
  const { sent, button } = draw('data-moss-check');
  under = button.firstElementChild;
  pointer('pointerdown', button);
  pointer('pointerup', button);
  expect(sent).not.toHaveBeenCalled();
});

test('a release outside where the button was sends nothing', () => {
  const { sent, button } = draw('data-moss-check');
  pointer('pointerdown', button);
  pointer('pointerup', document.body, { clientX: 50, clientY: 41 });
  expect(sent).not.toHaveBeenCalled();
});

test.each(['pointercancel', 'contextmenu', 'wheel', 'blur'])('%s calls the press off', (type) => {
  const { sent, button } = draw('data-moss-check');
  pointer('pointerdown', button);
  window.dispatchEvent(new Event(type));
  pointer('pointerup', document.body);
  expect(sent).not.toHaveBeenCalled();
});

test('Escape calls the press off', () => {
  const { sent, button } = draw('data-moss-check');
  pointer('pointerdown', button);
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
  pointer('pointerup', document.body);
  expect(sent).not.toHaveBeenCalled();
});

test('only the main button of the pointer, on a send button of a moss form', () => {
  const plain = draw('id="theirs"');
  pointer('pointerdown', plain.button);
  pointer('pointerup', document.body);
  expect(plain.sent).not.toHaveBeenCalled();

  const { sent, button, other } = draw('data-moss-check');
  pointer('pointerdown', other);
  pointer('pointerup', document.body);
  pointer('pointerdown', button, AT, { button: 2 });
  pointer('pointerup', document.body);
  expect(sent).not.toHaveBeenCalled();
});

test("after a kept press the browser's own click is swallowed once, a keyboard click never", () => {
  const { button } = draw('data-moss-check');
  const followed = vi.fn((e: Event) => e.preventDefault());
  const link = document.querySelector('a')!;
  link.addEventListener('click', followed);
  pointer('pointerdown', button);
  pointer('pointerup', document.body);
  pointer('click', link, AT, { detail: 0 });
  expect(followed).toHaveBeenCalledTimes(1);
  pointer('click', link, AT, { detail: 1 });
  expect(followed).toHaveBeenCalledTimes(1);
  pointer('click', link, AT, { detail: 1 });
  expect(followed).toHaveBeenCalledTimes(2);
});
