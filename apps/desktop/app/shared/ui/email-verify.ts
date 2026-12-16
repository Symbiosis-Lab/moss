/**
 * Shared email-verification flow: request a magic link, poll until the user
 * clicks it, link the address to the local identity.
 *
 * moss is local-first — verification is never a standing settings row; it
 * appears inline only where an action needs it (first publish to moss
 * hosting, domain purchase). Two layers live here:
 *
 *  - Flow helpers (`requestVerification`, `pollVerification`) — the one
 *    request/poll/link state machine. The first-publish modal keeps its own
 *    wizard markup and consumes these.
 *  - `createEmailVerifyInline` — the compact pill-row widget (input → Verify
 *    → waiting → verified) used inside the settings Deployment tab.
 *
 * Commands are injected (structural Result types, same pattern as
 * `deployment/host-row.ts`) so this module stays off the bindings/tauri
 * importer allowlist — the depcruise baseline is shrink-only.
 *
 * Once verified, the email lives in `.moss/identity/public.json`; both
 * consumers read that shared truth, so nobody is ever asked twice.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { createResendControl, type ResendControl } from '@symbiosis-lab/moss-ui/ui/shared/ui/resend-control';

export type ResultLike<T> =
  | { status: 'ok'; data: T }
  | { status: 'error'; error: string };

export interface EmailVerifyCommands {
  requestEmailVerification(email: string, sessionId: string): Promise<ResultLike<{ new_accounts_limited: boolean }>>;
  checkEmailVerification(sessionId: string): Promise<ResultLike<{ status: string }>>;
  linkEmailToIdentity(email: string): Promise<unknown>;
}

export const EMAIL_REGEX = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

const POLL_INTERVAL_MS = 3000;

export function generateVerifySessionId(): string {
  const array = new Uint8Array(32);
  crypto.getRandomValues(array);
  return Array.from(array, (b) => b.toString(16).padStart(2, '0')).join('');
}

export type RequestVerificationResult =
  | { ok: true; sessionId: string; newAccountsLimited: boolean }
  | { ok: false; error: string };

/**
 * Send the magic-link email for the open folder. The backend picks the key it
 * signs in, so the frontend never names one.
 */
export async function requestVerification(
  commands: EmailVerifyCommands,
  email: string,
): Promise<RequestVerificationResult> {
  const sessionId = generateVerifySessionId();
  try {
    const res = await commands.requestEmailVerification(email, sessionId);
    if (res.status !== 'ok') {
      return { ok: false, error: res.error || t('deployment.email.send_failed') };
    }
    return { ok: true, sessionId, newAccountsLimited: res.data?.new_accounts_limited === true };
  } catch (e) {
    return {
      ok: false,
      error: e instanceof Error ? e.message : t('deployment.email.send_failed'),
    };
  }
}

export interface VerifyPoller {
  stop(): void;
}

/**
 * Poll the session until verified or expired. On `verified`, attempts
 * `linkEmailToIdentity` (non-fatal on failure — the server already holds the
 * link; reconcile repairs local state) before firing `onVerified`.
 *
 * An `expired` error STOPS the poll and fires `onExpired` — polling a dead
 * session forever was a real bug in the Deployment tab's embedded machine.
 * Transient errors keep polling.
 *
 * `bounced` is a READY RECEIVER: seta does not send it yet (`GET /auth/status`
 * returns only pending/verified/404/410 today). It needs no Rust and no bindings change to start working, because
 * `AuthSessionStatus.status` is a plain `String` on the wire and only
 * HTTP-error responses collapse to `"pending"`. A status we recognise as
 * terminal must never leave a timer running, so the poll stops even when no
 * `onBounced` callback was supplied.
 */
export function pollVerification(
  commands: EmailVerifyCommands,
  opts: {
    email: string;
    sessionId: string;
    intervalMs?: number;
    onVerified(email: string): void;
    onExpired(): void;
    onBounced?(): void;
  },
): VerifyPoller {
  let stopped = false;
  const timer = setInterval(() => {
    void (async () => {
      try {
        const r = await commands.checkEmailVerification(opts.sessionId);
        if (stopped) return;
        if (r.status === 'ok' && r.data.status === 'verified') {
          stop();
          try {
            await commands.linkEmailToIdentity(opts.email);
          } catch (e) {
            console.error(`[email-verify] linkEmailToIdentity failed after verification: ${e}`);
          }
          opts.onVerified(opts.email);
        } else if (r.status === 'error' && r.error === 'expired') {
          stop();
          opts.onExpired();
        } else if (
          (r.status === 'ok' && r.data.status === 'bounced') ||
          (r.status === 'error' && r.error === 'bounced')
        ) {
          // Terminal: the address cannot receive mail. Stop first — the poll
          // must die even if nobody is listening.
          stop();
          opts.onBounced?.();
        }
        // pending / transient errors — keep polling
      } catch (e) {
        console.warn(`[email-verify] poll error (continuing): ${e}`);
      }
    })();
  }, opts.intervalMs ?? POLL_INTERVAL_MS);

  function stop(): void {
    if (stopped) return;
    stopped = true;
    clearInterval(timer);
  }

  return { stop };
}

// ── Inline widget ───────────────────────────────────────────────────────────

export interface EmailVerifyInlineOptions {
  commands: EmailVerifyCommands;
  /** Context sentence above the input — say WHY the email is being asked for. */
  prompt?: string;
  prefilledEmail?: string | null;
  /** Fired after linkEmailToIdentity; the flow is done, tear the widget down. */
  onVerified(email: string): void;
  /** When provided, an explicit exit renders next to Verify — the inline
   * gate must never be a one-way door (e.g. abandon a domain purchase). */
  onCancel?(): void;
}

export interface EmailVerifyInline {
  el: HTMLElement;
  focusInput(): void;
  destroy(): void;
}

export function createEmailVerifyInline(opts: EmailVerifyInlineOptions): EmailVerifyInline {
  let destroyed = false;
  let poller: VerifyPoller | null = null;
  let input: HTMLInputElement | null = null;
  let resendControl: ResendControl | null = null;

  const root = document.createElement('div');
  root.className = 'moss-email-verify-inline';
  root.setAttribute('data-slot', 'email-verify');

  // State renders wipe `body`; `feedback` persists across them so its
  // aria-live region stays in the DOM — a live region recreated per render
  // is not reliably announced.
  const body = document.createElement('div');
  root.appendChild(body);
  const feedback = document.createElement('div');
  feedback.className = 'moss-deployment-email-feedback';
  feedback.setAttribute('data-slot', 'email-feedback');
  feedback.setAttribute('role', 'status');
  feedback.setAttribute('aria-live', 'polite');
  root.appendChild(feedback);

  function stopPolling(): void {
    poller?.stop();
    poller = null;
  }

  function destroyResend(): void {
    resendControl?.destroy();
    resendControl = null;
  }

  function renderInput(prefill: string, error?: string): void {
    stopPolling();
    destroyResend();
    body.innerHTML = '';

    if (opts.prompt) {
      const promptEl = document.createElement('div');
      promptEl.className = 'moss-field-caption moss-email-verify-prompt';
      promptEl.textContent = opts.prompt;
      body.appendChild(promptEl);
    }

    const row = document.createElement('div');
    row.className = 'moss-email-verify-row';

    input = document.createElement('input');
    input.className = 'moss-pill-input';
    input.type = 'email';
    input.placeholder = t('deployment.email.placeholder');
    input.value = prefill;
    input.setAttribute('data-slot', 'email-input');
    row.appendChild(input);

    const verifyBtn = document.createElement('button');
    verifyBtn.type = 'button';
    verifyBtn.className = 'moss-pill-btn--primary';
    verifyBtn.setAttribute('data-action', 'verify');
    verifyBtn.textContent = t('deployment.email.verify');
    row.appendChild(verifyBtn);

    if (opts.onCancel) {
      const cancelBtn = document.createElement('button');
      cancelBtn.type = 'button';
      cancelBtn.className = 'moss-link--subtle';
      cancelBtn.setAttribute('data-action', 'cancel-verify-flow');
      cancelBtn.textContent = t('deployment.cancel');
      cancelBtn.addEventListener('click', () => opts.onCancel?.());
      row.appendChild(cancelBtn);
    }
    body.appendChild(row);

    feedback.textContent = error ?? '';

    const showError = (msg: string) => {
      feedback.textContent = msg;
    };

    const handleVerify = () => {
      if (verifyBtn.disabled) return;
      const value = input!.value.trim();
      if (!value || !EMAIL_REGEX.test(value)) {
        showError(t('deployment.email.invalid'));
        return;
      }
      feedback.textContent = '';
      // In-flight guard: a double-click would send two magic-link emails
      // with two session ids. Success replaces this DOM (renderWaiting);
      // only the error path needs to re-enable.
      verifyBtn.disabled = true;
      void startFlow(value, (msg) => {
        verifyBtn.disabled = false;
        showError(msg);
      });
    };

    verifyBtn.addEventListener('click', handleVerify);
    input.addEventListener('keydown', (e) => {
      if (e.isComposing) return;
      if (e.key === 'Enter') {
        e.preventDefault();
        handleVerify();
      }
    });
    input.addEventListener('input', () => {
      feedback.textContent = '';
    });
  }

  async function startFlow(email: string, onError: (msg: string) => void): Promise<void> {
    const res = await requestVerification(opts.commands, email);
    if (destroyed) return;
    if (!res.ok) {
      onError(res.error);
      return;
    }
    renderWaiting(email, res.sessionId, res.newAccountsLimited);
  }

  function startPoll(email: string, sessionId: string): void {
    stopPolling();
    poller = pollVerification(opts.commands, {
      email,
      sessionId,
      onVerified: (verifiedEmail) => {
        if (destroyed) return;
        opts.onVerified(verifiedEmail);
      },
      onExpired: () => {
        if (destroyed) return;
        renderInput(email, t('deployment.email.expired'));
      },
    });
  }

  function renderWaiting(email: string, sessionId: string, newAccountsLimited: boolean): void {
    body.innerHTML = '';
    destroyResend();
    input = null;
    feedback.textContent = '';

    const waiting = document.createElement('div');
    waiting.className = 'moss-pill-waiting';
    // Announce the state change — the persistent feedback region only
    // carries errors, and a silent swap leaves screen-reader users on a
    // vanished input.
    waiting.setAttribute('role', 'status');

    const glyph = document.createElement('span');
    glyph.textContent = '✉';
    waiting.appendChild(glyph);

    const label = document.createElement('span');
    const strong = document.createElement('strong');
    strong.textContent = email;
    // "Check {email}" — split around the placeholder so the address renders
    // bold without innerHTML-ing user input.
    const template = t('deployment.email.check', { email: '\u0000' });
    const [before, after] = template.split('\u0000');
    label.append(before ?? '', strong, after ?? '');
    if (newAccountsLimited) {
      const note = document.createElement('span');
      note.dataset.slot = 'new-accounts-limited';
      note.textContent = ` ${t('deployment.email.new_accounts_limited')}`;
      label.appendChild(note);
    }
    waiting.appendChild(label);

    const dots = document.createElement('span');
    dots.className = 'moss-pill-waiting-dots';
    for (let i = 0; i < 3; i++) {
      const d = document.createElement('span');
      d.className = 'd';
      dots.appendChild(d);
    }
    waiting.appendChild(dots);

    const actions = document.createElement('div');
    actions.className = 'moss-pill-waiting-actions';

    // Shared Resend control: cooldown, tabular countdown, and — the point of
    // the retrofit — an outcome the user can actually see. The bespoke button
    // this replaces was silent on success and on failure alike, and its own
    // in-flight guard is now owned by the control.
    //
    // The cooldown/outcome strings live in the `publish.*` namespace because
    // this widget and the first-publish modal say the identical sentence; a
    // duplicate `deployment.*` key would be a second source for one string.
    resendControl = createResendControl({
      label: () => t('deployment.email.resend'),
      countdownLabel: (s) => t('publish.resend_in', { s }),
      onResend: async () => {
        // Deliberately NOT stopping the poller first: a 429 (seta's 25s
        // per-address cooldown) must leave the original magic link — and the
        // poll watching for it — alive.
        const res = await requestVerification(opts.commands, email);
        if (destroyed) return { ok: false as const, error: '' };
        if (!res.ok) return { ok: false as const, error: res.error };
        // A resend mints a NEW session id; re-target the poll at it.
        startPoll(email, res.sessionId);
        return { ok: true as const };
      },
      onStatus: (notice) => {
        feedback.textContent = notice?.text ?? '';
      },
    });
    // The first send already consumed this address's budget, so the control
    // starts cooling rather than offering a click that would 429.
    resendControl.arm();
    actions.appendChild(resendControl.el);

    const cancel = document.createElement('button');
    cancel.type = 'button';
    cancel.setAttribute('data-action', 'cancel-verify');
    cancel.textContent = t('deployment.cancel');
    cancel.addEventListener('click', () => {
      renderInput(email);
    });
    actions.appendChild(cancel);

    waiting.appendChild(actions);
    body.appendChild(waiting);

    startPoll(email, sessionId);
  }

  renderInput(opts.prefilledEmail ?? '');

  return {
    el: root,
    focusInput() {
      input?.focus();
    },
    destroy() {
      destroyed = true;
      stopPolling();
      destroyResend();
      root.remove();
    },
  };
}
