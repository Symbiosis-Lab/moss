/**
 * OnionPress onion-name validation — pure functions, split out of
 * onionpress-publish-modal.ts so the modal (DOM + state machine) stays under
 * the per-file line budget. No DOM, no modal state; the modal is the only
 * caller.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';

/** OnionHome name rule, mirrored client-side (contract: 5–40, this charset). */
const ONION_NAME_RE = /^[A-Za-z0-9][A-Za-z0-9._-]*[A-Za-z0-9]$/;
/** Every character this name is allowed to contain, checked independently of position. */
const ONION_NAME_CHARSET_RE = /^[A-Za-z0-9._-]*$/;
/**
 * First offending (out-of-charset) character, for echoing back to the user.
 * `u` flag: without it, `.exec()` on an astral (non-BMP) character such as an
 * emoji matches only its leading surrogate half, echoing mojibake instead of
 * the full character.
 */
const ONION_NAME_BAD_CHAR_RE = /[^A-Za-z0-9._-]/u;

/** Stable, translatable failure codes for {@link validateOnionName}. */
export type OnionNameErrorCode =
  | 'too_short'
  | 'too_long'
  | 'bad_char'
  | 'bad_edge'
  | 'all_digits';

/**
 * Pure client-side name validator — mirrors OnionHome's server rule so an
 * obviously-invalid name never round-trips to check/register. The register
 * command remains authoritative (this only front-runs the network).
 *
 * Returns a stable `code` (untranslated) rather than a pre-translated string,
 * so this stays testable without an i18n context and callers can localize
 * (and interpolate the offending character) at the point they render it.
 */
export function validateOnionName(
  name: string,
): { ok: true } | { ok: false; code: OnionNameErrorCode; char?: string } {
  if (name.length < 5) return { ok: false, code: 'too_short' };
  if (name.length > 40) return { ok: false, code: 'too_long' };
  if (!ONION_NAME_CHARSET_RE.test(name)) {
    return { ok: false, code: 'bad_char', char: ONION_NAME_BAD_CHAR_RE.exec(name)?.[0] };
  }
  if (!ONION_NAME_RE.test(name)) return { ok: false, code: 'bad_edge' };
  if (/^[0-9]+$/.test(name)) return { ok: false, code: 'all_digits' };
  return { ok: true };
}

/** Localize a {@link validateOnionName} failure into the status-line text. */
export function describeOnionNameError(v: { code: OnionNameErrorCode; char?: string }): string {
  switch (v.code) {
    case 'too_short':
      return t('onionpress.name.error.too_short');
    case 'too_long':
      return t('onionpress.name.error.too_long');
    case 'bad_char':
      return t('onionpress.name.error.bad_char', { char: v.char ?? '?' });
    case 'bad_edge':
      return t('onionpress.name.error.bad_edge');
    case 'all_digits':
      return t('onionpress.name.error.all_digits');
  }
}
