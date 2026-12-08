/**
 * The Subscribers panel's Reply-to field: `[members] reply_to`, saved when it
 * changes; blank sends readers' replies to the login email. It takes `save` by
 * injection, as subscribers-add-form.ts does, because new files do not import
 * bindings.ts.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createPillInput } from '@symbiosis-lab/moss-ui/ui/shared/ui/pill-select';

export interface ReplyToDeps {
  value: string;
  /** The login email, where replies go while the field is blank. */
  placeholder: string;
  save: (value: string) => Promise<{ status: 'ok' } | { status: 'error'; error: string }>;
  onSaved: (value: string) => void;
  onError: (message: string) => void;
}

export function mountReplyTo(row: HTMLElement, deps: ReplyToDeps): void {
  const label = document.createElement('label');
  label.className = 'moss-label';
  label.htmlFor = 'moss-subscribers-reply-to';
  label.textContent = t('subscribers.reply_to');
  const input = createPillInput({ value: deps.value, placeholder: deps.placeholder });
  input.type = 'email';
  input.id = 'moss-subscribers-reply-to';
  input.addEventListener('change', async () => {
    if (!input.reportValidity()) return;
    const value = input.value;
    const result = await deps.save(value);
    if (result.status === 'ok') deps.onSaved(value);
    else deps.onError(t('subscribers.reply_to_failed', { error: result.error }));
  });
  row.append(label, input);
}
