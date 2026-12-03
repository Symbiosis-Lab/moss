/**
 * Harness for the resend-control width-reservation render gate.
 *
 * Mounts the SHIPPED `createResendControl()` with the first-publish surface's
 * real options (`publish-disclosure.ts`'s className/textAlign, and the real
 * `t()` strings) rather than hand-written markup, so a regression in the
 * measurement logic itself — not just a copy of its output — fails here.
 *
 * `window.__resend.mount(locale)` (re)creates the control under a given
 * locale, so the spec can exercise the CJK countdown string (a different
 * shape than the Latin one the width was first guessed for) without a
 * second harness. Each mount schedules its own fresh
 * `requestAnimationFrame` measurement, exactly as a real caller creating a
 * fresh control does.
 */

import { createResendControl, type ResendControl } from '@symbiosis-lab/moss-ui/ui/shared/ui/resend-control';
import { t, setLocale } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { AppLocale } from '@symbiosis-lab/moss-ui/ui/i18n/ui-strings';

function mount(locale: AppLocale): void {
  setLocale(locale);
  document.body.innerHTML = '';
  const control: ResendControl = createResendControl({
    // Mirrors publish-disclosure.ts's real caller — the one with the bug
    // report's reflow (a bare text link has more slack before it overflows).
    className: 'moss-btn moss-btn--small moss-btn-secondary moss-resend-btn',
    textAlign: 'center',
    label: () => t('publish.resend'),
    countdownLabel: (s) => t('publish.resend_in', { s }),
    onResend: async () => ({ ok: true as const }),
    onStatus: () => {},
  });
  document.body.appendChild(control.el);
  window.__resend.control = control;
}

window.__resend = { mount, control: undefined as unknown as ResendControl };

declare global {
  interface Window {
    __resend: {
      mount(locale: AppLocale): void;
      control: ResendControl;
    };
  }
}

mount('en');
