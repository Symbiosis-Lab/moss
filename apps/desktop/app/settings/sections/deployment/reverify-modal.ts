/**
 * ReverifyConfirmModal: sends this folder's sign-in link from the
 * Deployment tab, to the address the folder was signed in with.
 *
 * Copy rule: no em-dashes. Split into periods or separate sentences.
 */

import { BaseModal } from '@symbiosis-lab/moss-ui/ui/shared/ui/base-modal';
import { commands } from '../../../bindings';
import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { escapeHtml } from './caption';

export interface ReverifyModalOptions {
  /** The address the folder was signed in with; null asks the person for one. */
  email: string | null;
  /**
   * Display URL for the site, e.g. "harbor.mosspub.com" or the primary
   * custom domain. Used in copy only; server resolves its own URL from
   * site_id.
   */
  siteUrl: string;
  /**
   * Called after the server accepts the re-verify request. Receives the
   * session_id so the caller can reuse the existing status-polling
   * infrastructure if desired.
   */
  onSent?: (sessionId: string) => void;
}

type ModalState =
  | { kind: 'confirm' }
  | { kind: 'sending' }
  | { kind: 'sent'; email: string }
  | { kind: 'error'; reason: string };

/**
 * The address a sign-in names: the folder's own domain, else its site on the
 * hosting service (`suffix` is the environment's, e.g. ".mosspub.com"). The
 * server names the same one in its email and confirmation page. Null for a
 * folder with no site.
 */
export function siteAddress(config: { domain?: string | null; site_id?: string | null } | null, suffix: string): string | null {
  const domain = config?.domain?.trim();
  if (domain) return domain;
  return config?.site_id ? `${config.site_id}${suffix}` : null;
}

export class ReverifyConfirmModal extends BaseModal {
  private opts: ReverifyModalOptions;
  private state: ModalState = { kind: 'confirm' };
  private address: string | null;

  constructor(opts: ReverifyModalOptions) {
    super();
    this.opts = opts;
    this.address = opts.email;
    this.container.classList.add('moss-modal--confirm', 'moss-modal--reverify');
  }

  /**
   * The request is in flight exactly when `state.kind === 'sending'` — no
   * separate flag needed, the state machine already encodes it. Without this
   * override, Escape/backdrop could dismiss mid-request and the response
   * that arrives afterward would call `rerender()` against wiped content and
   * fire `onSent` for a modal the user already walked away from.
   */
  protected dismissable(): boolean {
    return this.state.kind !== 'sending';
  }

  renderContent(): HTMLElement {
    const root = document.createElement('div');
    // .moss-stack owns the gaps between title / body / (error slot) / actions —
    // the content classes carry no margins of their own.
    root.className = 'moss-reverify-modal moss-stack';
    root.setAttribute('data-slot', 'reverify-modal');
    this.renderState(root);
    return root;
  }

  private rerender(): void {
    // Replace the content inside the container without tearing down the
    // modal (which would lose focus state and fire close handlers).
    const existing = this.container.querySelector<HTMLElement>('[data-slot="reverify-modal"]');
    if (!existing) return;
    existing.innerHTML = '';
    this.renderState(existing);
    // Each state builds its own title element via innerHTML, so the
    // container's accessible name has to be re-pointed at it every time.
    this.wireAriaLabel();
    // Re-focus a sensible control for the new state.
    const primary = existing.querySelector<HTMLElement>(
      '[data-action="send-reverify"], [data-action="close"]',
    );
    primary?.focus();
  }

  private renderState(root: HTMLElement): void {
    const safeUrl = escapeHtml(this.opts.siteUrl);
    const safeEmail = escapeHtml(this.opts.email ?? '');

    switch (this.state.kind) {
      case 'confirm':
        root.innerHTML = `
          <h2 class="moss-modal-title">${escapeHtml(t('deployment.reverify.confirm_title', { url: this.opts.siteUrl }))}</h2>
          ${this.opts.email ? `<p class="moss-modal-body">
            ${t('deployment.reverify.confirm_body', { url: `<strong>${safeUrl}</strong>`, email: `<strong>${safeEmail}</strong>` })}
          </p>` : `<p class="moss-modal-body">${escapeHtml(t('publish.email_caption'))}</p>
          <input type="email" required class="moss-input" data-field="reverify-email" autocomplete="email" placeholder="you@example.com" aria-label="${escapeHtml(t('publish.email'))}">`}
          <div class="reverify-error-slot" style="visibility:hidden; min-height:18px; font-size:12px; color:var(--moss-color-danger);"></div>
          <div class="moss-modal-actions">
            <button type="button" class="moss-btn moss-btn-secondary" data-action="cancel-reverify">${escapeHtml(t('deployment.cancel'))}</button>
            <button type="button" class="moss-btn moss-btn-primary" data-action="send-reverify">
              ${escapeHtml(t('deployment.reverify.confirm_primary'))}
            </button>
          </div>
        `;
        root
          .querySelector<HTMLButtonElement>('[data-action="cancel-reverify"]')
          ?.addEventListener('click', () => this.close());
        root
          .querySelector<HTMLButtonElement>('[data-action="send-reverify"]')
          ?.addEventListener('click', (ev) => {
            // Guard against double-clicks: disable the button synchronously
            // before the async request fires. sendReverify() is also
            // idempotent on the state-machine level.
            const target = ev.currentTarget as HTMLButtonElement | null;
            if (target) target.disabled = true;
            void this.sendReverify();
          });
        break;

      case 'sending':
        root.innerHTML = `
          <h2 class="moss-modal-title">${escapeHtml(t('deployment.reverify.sending_title'))}</h2>
          <p class="moss-modal-body moss-text--muted">${escapeHtml(t('deployment.reverify.sending_body', { url: this.opts.siteUrl }))}</p>
        `;
        break;

      case 'sent':
        root.innerHTML = `
          <h2 class="moss-modal-title">${escapeHtml(t('deployment.reverify.sent_title'))}</h2>
          <p class="moss-modal-body">
            ${t('deployment.reverify.sent_body', { email: `<strong>${escapeHtml(this.state.email)}</strong>`, url: `<strong>${safeUrl}</strong>` })}
          </p>
          <div class="moss-modal-actions">
            <button type="button" class="moss-btn moss-btn-secondary" data-action="close">${escapeHtml(t('deployment.close'))}</button>
          </div>
        `;
        root
          .querySelector<HTMLButtonElement>('[data-action="close"]')
          ?.addEventListener('click', () => this.close());
        break;

      case 'error':
        root.innerHTML = `
          <h2 class="moss-modal-title">${escapeHtml(t('deployment.reverify.error_title'))}</h2>
          <p class="moss-modal-body">${escapeHtml(this.state.reason)}</p>
          <div class="moss-modal-actions">
            <button type="button" class="moss-btn moss-btn-secondary" data-action="close">${escapeHtml(t('deployment.close'))}</button>
            <button type="button" class="moss-btn moss-btn-primary" data-action="send-reverify">${escapeHtml(t('deployment.reverify.try_again'))}</button>
          </div>
        `;
        root
          .querySelector<HTMLButtonElement>('[data-action="close"]')
          ?.addEventListener('click', () => this.close());
        root
          .querySelector<HTMLButtonElement>('[data-action="send-reverify"]')
          ?.addEventListener('click', (ev) => {
            const target = ev.currentTarget as HTMLButtonElement | null;
            if (target) target.disabled = true;
            void this.sendReverify();
          });
        break;
    }
  }

  private async sendReverify(): Promise<void> {
    // Only confirm/error are legal launchpads. Double-click, stray event
    // handlers, or a slow rerender cannot retrigger while the request is
    // already in flight.
    if (this.state.kind !== 'confirm' && this.state.kind !== 'error') return;
    const asked = this.container.querySelector<HTMLInputElement>('[data-field="reverify-email"]');
    if (asked) {
      const typed = asked.value.trim();
      if (!typed || !asked.checkValidity()) {
        this.showError(t('publish.email_invalid'));
        return;
      }
      this.address = typed;
    }
    const address = this.address ?? '';

    this.state = { kind: 'sending' };
    this.rerender();

    const result = await commands.requestReverify(address);
    // `dismissable()` already refuses Escape/backdrop while sending, but
    // `destroy()` (a host teardown) closes regardless — a response landing
    // after that must not rerender wiped content or hand `onSent` a session
    // id for a modal that no longer exists.
    if (!this.isOpen()) return;
    if (result.status === 'ok') {
      this.state = { kind: 'sent', email: address };
      this.rerender();
      this.opts.onSent?.(result.data);
    } else {
      this.state = { kind: 'error', reason: result.error ?? t('deployment.unknown_error') };
      this.rerender();
    }
  }

  /** Say what is wrong under the confirm form, and let the person send again. */
  private showError(reason: string): void {
    const errSlot = this.container.querySelector<HTMLElement>('.reverify-error-slot');
    if (errSlot) {
      errSlot.textContent = reason;
      errSlot.style.visibility = 'visible';
    }
    const sendBtn = this.container.querySelector<HTMLButtonElement>('[data-action="send-reverify"]');
    if (sendBtn) sendBtn.disabled = false;
  }
}
