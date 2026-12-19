/**
 * The Domain row's line about confirming the buyer's email with the registrar.
 *
 * seta maps the registrar's state; this file only words it. A state the buyer
 * cannot act on, a missing view, or no known email says nothing.
 */

import { t, formatDate } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import type { EmailState } from './caption';

/** `YYYY-MM-DD` as the reader's locale writes a day, or null when it is not one. */
function day(iso: string | null | undefined): string | null {
  const m = iso?.match(/^(\d{4})-(\d{2})-(\d{2})$/);
  if (!m) return null;
  const at = new Date(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])));
  return formatDate(at, { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' });
}

/** The account email the registrar wrote to, when the app knows it. */
function knownEmail(s: EmailState): string | null {
  if (s.kind === 'verified') return s.email;
  if (s.kind === 'reconcile_failed') return s.email;
  return null;
}

/** The line, and the "Send again" label when the press is still to come. */
export function verificationLine(
  v: { state: string; ends_on?: string | null } | null,
  emailState: EmailState,
  sent: boolean,
): { text: string; resend: string | null } | null {
  const email = knownEmail(emailState);
  if (!v || !email || (v.state !== 'confirm' && v.state !== 'paused')) return null;
  // A 429 reads the same as a send: a mail went out minutes before.
  if (sent) return { text: t('domain.verification.sent', { email }), resend: null };
  const date = day(v.ends_on);
  const text =
    v.state === 'paused'
      ? t('domain.verification.paused', { email })
      : date
        ? t('domain.verification.confirm_by', { date, email })
        : t('domain.verification.confirm', { email });
  return { text, resend: t('domain.verification.send_again') };
}
