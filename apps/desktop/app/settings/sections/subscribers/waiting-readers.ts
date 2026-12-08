/**
 * The Subscribers panel's notice of readers an import left waiting: how many,
 * and the two ways to settle them. The addresses never reach this webview;
 * Add and Discard name the list by its id. Commands come by injection, as in
 * reply-to.ts, because new files do not import bindings.ts.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { mossConfirm } from '@symbiosis-lab/moss-ui/ui/shared/ui/moss-alert';

type Result<T> = { status: 'ok'; data: T } | { status: 'error'; error: string };

export interface WaitingReadersDeps {
  pending: () => Promise<Result<{ id: string; readers: number } | null>>;
  add: (id: string) => Promise<Result<number>>;
  discard: (id: string) => Promise<Result<null>>;
  /** After Add: the list now holds the new subscribers. */
  onAdded: () => void;
  onError: (message: string) => void;
}

export async function mountWaitingReaders(slot: HTMLElement, deps: WaitingReadersDeps): Promise<void> {
  slot.hidden = true;
  const pending = await deps.pending();
  if (pending.status === 'error') return deps.onError(pending.error);
  if (!pending.data || pending.data.readers === 0) return;
  const { id, readers } = pending.data;

  const text = document.createElement('p');
  text.textContent = readers === 1 ? t('launcher.import.readers_waiting_one')
    : t('launcher.import.readers_waiting_other', { count: readers });
  const add = button(t('subscribers.waiting_add'), 'moss-btn-primary');
  const discard = button(t('subscribers.waiting_discard'), 'moss-btn-secondary');
  const settle = async (run: () => Promise<Result<unknown>>, done?: () => void) => {
    add.disabled = discard.disabled = true;
    const result = await run();
    if (result.status === 'error') {
      add.disabled = discard.disabled = false;
      return deps.onError(result.error);
    }
    slot.hidden = true;
    slot.replaceChildren();
    done?.();
  };
  add.addEventListener('click', () => void settle(() => deps.add(id), deps.onAdded));
  discard.addEventListener('click', async () => {
    const proceed = await mossConfirm(t('subscribers.waiting_discard_confirm'), {
      confirmLabel: t('subscribers.waiting_discard'), destructive: true,
    });
    if (proceed) await settle(() => deps.discard(id));
  });
  const actions = document.createElement('div');
  actions.className = 'moss-subscribers__waiting-actions';
  actions.append(add, discard);
  slot.replaceChildren(text, actions);
  slot.hidden = false;
}

function button(label: string, variant: string): HTMLButtonElement {
  const el = document.createElement('button');
  el.className = `moss-btn ${variant} moss-btn--small`;
  el.textContent = label;
  return el;
}
