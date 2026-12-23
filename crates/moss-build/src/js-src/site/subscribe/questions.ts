/** What a subscribe form with questions sends, and shows once it is sent. Its check is every form's (`forms/fields.ts`). */

import { controls, openOther } from '../forms/fields.js';

/** The answers to send, by key: a pick-several group's as a list, an Other box only while its choice is picked. */
export function answersOf(form: HTMLFormElement): Record<string, string | string[]> {
  const out: Record<string, string | string[]> = {};
  form.querySelectorAll<HTMLElement>('[data-field]:not([data-field="email"])').forEach((field) => {
    for (const c of [...controls(field), openOther(field)]) {
      if (!c?.name || ((c.type === 'checkbox' || c.type === 'radio') && !c.checked)) continue;
      const v = c.value.trim();
      if (!v) continue;
      if (c.type === 'checkbox') ((out[c.name] ??= []) as string[]).push(v);
      else out[c.name] = v;
    }
  });
  return out;
}

/** The address the confirmation went to, shown under "Check your email". */
export function showAddress(form: HTMLFormElement, email: string): void {
  const status = form.querySelector<HTMLElement>('.moss-subscribe-status');
  if (!status) return;
  let to = status.querySelector<HTMLElement>('.moss-subscribe-status__to');
  if (!to) {
    to = document.createElement('span');
    to.className = 'moss-subscribe-status__to';
    status.append(to);
  }
  to.textContent = email;
}
