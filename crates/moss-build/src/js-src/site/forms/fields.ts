/**
 * Checking and marking a form's fields, for every moss form and any form that
 * opts in with `data-moss-check`: what moss checks before sending and what the
 * service refuses after. A refused press always says why.
 *
 * A field is a `[data-field]` element: a box with its controls and a
 * `.moss-form__error` line, or a control on its own, whose reason then goes in
 * the form's `.moss-form__status` line. A box may carry `data-missing`, its
 * own words for "this is empty". Shared words come from the form's hidden
 * `data-copy` spans, in the page's language.
 */

const EMAIL = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

export const copy = (form: HTMLFormElement, key: string): string =>
  form.querySelector<HTMLElement>(`[data-copy="${key}"]`)?.textContent ?? '';

const isControl = (el: Element): el is HTMLInputElement => el.matches('input, select, textarea');

/** A field's own controls, without its "Other" box. */
export const controls = (field: Element): HTMLInputElement[] =>
  isControl(field)
    ? [field]
    : Array.from(field.querySelectorAll<HTMLInputElement>('input, select, textarea')).filter(
        (c) => c.type !== 'hidden' && !c.closest('.moss-form__other'),
      );

/** Where a field's reason is written: its own line, else the form's status line. */
const errorOf = (field: HTMLElement): HTMLElement | null =>
  isControl(field) ? null : field.querySelector<HTMLElement>(':scope > .moss-form__error');

const statusOf = (form: HTMLFormElement): HTMLElement | null => form.querySelector<HTMLElement>('.moss-form__status');

let named = 0;

/** An id for a line that has none, so a control can point at it with `aria-describedby`. */
const idOf = (line: HTMLElement): string => (line.id ||= `moss-form-status-${++named}`);

const describedBy = (c: Element, drop: string | undefined, add?: string): void => {
  const ids = (c.getAttribute('aria-describedby') ?? '').split(' ').filter((i) => i && i !== drop);
  if (add && !ids.includes(add)) ids.push(add);
  if (ids.length) c.setAttribute('aria-describedby', ids.join(' '));
  else c.removeAttribute('aria-describedby');
};

export function clearField(field: HTMLElement): void {
  const error = errorOf(field);
  if (error) {
    error.hidden = true;
    error.textContent = '';
  }
  const form = field.closest('form');
  const status = form && statusOf(form);
  for (const c of controls(field)) {
    c.removeAttribute('aria-invalid');
    describedBy(c, (error ?? status)?.id);
  }
}

/** Shows the copy `key` beside the field (or in the status line) and ties it to each control. */
export function markField(form: HTMLFormElement, field: HTMLElement, key: string): void {
  const error = errorOf(field);
  if (error) {
    error.textContent = (key === 'required' || key === 'pick_one') && field.dataset.missing ? field.dataset.missing : copy(form, key);
    error.hidden = false;
  }
  const line = error ?? statusOf(form);
  for (const c of controls(field)) {
    c.setAttribute('aria-invalid', 'true');
    if (line) describedBy(c, undefined, idOf(line));
  }
}

/** The "Other" box of a group while its choice is picked, else null. */
export function openOther(field: Element): HTMLInputElement | null {
  const box = field.querySelector<HTMLElement>('.moss-form__other');
  const choice = box?.previousElementSibling?.querySelector<HTMLInputElement>('input');
  return choice?.checked ? box!.querySelector<HTMLInputElement>('input') : null;
}

/** What takes focus for a field: its open Other box, its first control, or a group's first enabled button. */
function focusTarget(field: HTMLElement): HTMLElement | null {
  return openOther(field) ?? controls(field)[0] ?? field.querySelector<HTMLElement>('button:not([disabled])');
}

/**
 * Focuses a field near the top of the window, so the reason under it shows too:
 * lower down, a phone's keyboard covers it. The margin is room for the label;
 * the page's own `scroll-padding-top` adds the header's height. `focus()` alone
 * can stop at the window's edge, and on a long plugin form WebKit can leave the
 * window where it was. At the very end of a page there is no room to scroll
 * that far, so the missing room is added under the page until focus leaves
 * the form; otherwise the keyboard or Safari's address pill covers the reason.
 */
let giveBack: (() => void) | undefined;

export function goTo(field: HTMLElement): void {
  const target = focusTarget(field);
  if (!target) return;
  // A second call while the first one's room is still there must measure the unpadded page.
  giveBack?.();
  target.focus({ preventScroll: true });
  target.style.scrollMarginBlockStart = '4rem';
  target.scrollIntoView();
  const px = (el: Element, prop: 'scrollMarginTop' | 'scrollPaddingTop' | 'paddingBottom') => parseFloat(getComputedStyle(el)[prop]) || 0;
  const short = target.getBoundingClientRect().top - px(target, 'scrollMarginTop') - px(document.documentElement, 'scrollPaddingTop');
  if (short > 1) {
    const body = document.body;
    const before = body.style.paddingBottom;
    body.style.paddingBottom = `${px(body, 'paddingBottom') + short}px`;
    // Given back only when focus moves beside the form: a press on the form's own
    // button blurs the field first (to the button, to nothing, or in WebKit to the
    // nearest focusable ancestor), and giving the room back then moves the button
    // out from under the press, which is lost.
    const form = target.closest('form') ?? target;
    const left = (e: FocusEvent) => {
      const to = e.relatedTarget;
      if (to instanceof Node && !form.contains(to) && !to.contains(form)) undo();
    };
    const undo = () => {
      body.style.paddingBottom = before;
      form.removeEventListener('focusout', left);
      if (giveBack === undo) giveBack = undefined;
    };
    giveBack = undo;
    form.addEventListener('focusout', left);
    target.scrollIntoView();
  }
  target.style.scrollMarginBlockStart = '';
}

/** The copy key of what is wrong with one field, or null. */
function problem(field: HTMLElement): string | null {
  const inputs = controls(field);
  // A group of toggle buttons (a time picker) counts a pressed one as its choice.
  if (field.dataset.required === 'true' && !inputs.some((c) => c.checked) && !field.querySelector('[aria-pressed="true"]')) return 'pick_one';
  const other = openOther(field);
  if (other && !other.value.trim()) return 'required';
  if (field.dataset.required === 'true') return null;
  const first = inputs[0];
  if (!first) return null;
  const value = first.type === 'checkbox' ? (first.checked ? 'on' : '') : first.value.trim();
  if (first.required && !value) return 'required';
  if (first.type === 'email' && value && !EMAIL.test(value)) return 'email';
  return null;
}

/** The words that name a field in the "still to fill in" line. */
function nameOf(field: HTMLElement): string {
  if (isControl(field)) return field.getAttribute('aria-label') ?? field.labels?.[0]?.textContent?.trim() ?? '';
  const label = field.querySelector('legend, .moss-form__label, [data-field-name]');
  const own = label?.cloneNode(true) as HTMLElement | undefined;
  own?.querySelector('.moss-form__optional')?.remove();
  return own?.textContent?.trim() ?? '';
}

/**
 * Checks every field. On a problem it marks each one, lists what is still empty
 * in the status line as links (a field with no line of its own is told there
 * too), focuses the first, and returns false.
 */
export function checkForm(form: HTMLFormElement): boolean {
  const status = statusOf(form);
  const wrong: HTMLElement[] = [];
  const missing: HTMLElement[] = [];
  const told: string[] = [];
  form.querySelectorAll<HTMLElement>('[data-field]').forEach((field) => {
    clearField(field);
    const key = problem(field);
    if (!key) return;
    markField(form, field, key);
    wrong.push(field);
    if (key !== 'email') missing.push(field);
    else if (!errorOf(field)) told.push(copy(form, key));
  });
  if (status) status.replaceChildren();
  if (!wrong.length) return true;
  if (status && missing.length) {
    status.append(copy(form, 'left'), ' ');
    missing.forEach((field, i) => {
      const link = document.createElement('a');
      link.href = `#${focusTarget(field)?.id ?? ''}`;
      link.textContent = nameOf(field);
      link.addEventListener('click', (e) => {
        e.preventDefault();
        goTo(field);
      });
      if (i) status.append(copy(form, 'sep'));
      status.append(link);
    });
  }
  if (status && told.length) status.append(missing.length ? ' ' : '', told.join(' '));
  goTo(wrong[0]);
  return false;
}

/** Live: the browser's own bubble never competes, and a field's error goes as soon as it is put right. */
export function watchForm(form: HTMLFormElement): void {
  form.noValidate = true;
  // A choice that opens a box says so, and says whether it is open.
  form.querySelectorAll<HTMLElement>('.moss-form__other').forEach((box) => {
    const choice = box.previousElementSibling?.querySelector<HTMLInputElement>('input');
    const input = box.querySelector('input');
    if (!choice || !input) return;
    choice.setAttribute('aria-controls', input.id);
    const sync = (): void => choice.setAttribute('aria-expanded', String(choice.checked));
    sync();
    choice.addEventListener('change', sync);
  });
  const recheck = (e: Event): void => {
    const field = (e.target as Element).closest<HTMLElement>('[data-field]');
    const marked = field?.getAttribute('aria-invalid') || field?.querySelector('[aria-invalid]');
    if (field && marked && !problem(field)) clearField(field);
  };
  form.addEventListener('input', recheck);
  form.addEventListener('change', recheck);
}
