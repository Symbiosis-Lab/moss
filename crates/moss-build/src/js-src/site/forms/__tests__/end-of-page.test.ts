// A refused form at the very end of a page cannot scroll up under the header:
// goTo adds the missing room under the page so the field sits at the top.
import { afterEach, expect, test } from 'vitest';
import { goTo } from '../fields.js';

afterEach(() => {
  document.body.innerHTML = '';
  document.body.removeAttribute('style');
});

function pageEnd(room: number): { field: HTMLElement; input: HTMLInputElement; scrolls: () => number } {
  document.body.innerHTML = `<section tabindex="-1"><form><div data-field="email"><input name="email" type="email"></div><button>Send</button></form></section><a href="#">Away</a>`;
  const field = document.querySelector<HTMLElement>('[data-field]')!;
  const input = field.querySelector('input')!;
  // A window with `room` px under the page's end: the field's top follows the padding added.
  let scrolls = 0;
  const top = (): number => 500 - Math.min(500, room + (parseFloat(document.body.style.paddingBottom) || 0));
  input.getBoundingClientRect = () => ({ top: top() }) as DOMRect;
  input.scrollIntoView = () => void scrolls++;
  return { field, input, scrolls: () => scrolls };
}

/** Focus moves from the field to `to`, as a press or Tab does. */
function moveFocus(input: HTMLInputElement, to: Element | null): void {
  input.dispatchEvent(new FocusEvent('blur', { relatedTarget: to }));
  input.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: to }));
}

test('a field too low to reach the top gets the missing room under the page', () => {
  const { field, input, scrolls } = pageEnd(0);
  input.style.scrollMarginTop = '64px';
  goTo(field);
  expect(parseFloat(document.body.style.paddingBottom)).toBeGreaterThan(0);
  expect(scrolls()).toBe(2);
  moveFocus(input, document.querySelector('a'));
  expect(document.body.style.paddingBottom).toBe('');
});

test('a field that already reaches the top adds nothing', () => {
  const { field } = pageEnd(1000);
  goTo(field);
  expect(document.body.style.paddingBottom).toBe('');
});

test('a second refused Enter after the reader scrolled away does not stack the room or keep it once focus leaves the form', () => {
  const { field, input } = pageEnd(0);
  input.style.scrollMarginTop = '64px';
  goTo(field);
  const once = parseFloat(document.body.style.paddingBottom);
  // The reader scrolled the field back down before pressing Enter again.
  input.getBoundingClientRect = () => ({ top: 300 }) as DOMRect;
  goTo(field);
  expect(parseFloat(document.body.style.paddingBottom)).toBeLessThan(once);
  moveFocus(input, document.querySelector('a'));
  expect(document.body.style.paddingBottom).toBe('');
});

test('a press on the form\'s own button after a refusal keeps the room, so the button stays under the press', () => {
  const { field, input } = pageEnd(0);
  input.style.scrollMarginTop = '64px';
  goTo(field);
  const room = document.body.style.paddingBottom;
  expect(room).not.toBe('');
  // Chromium focuses the pressed button; WebKit the nearest focusable ancestor, or nothing.
  for (const to of [document.querySelector('button'), document.querySelector('section'), null]) {
    moveFocus(input, to);
    expect(document.body.style.paddingBottom).toBe(room);
  }
});
