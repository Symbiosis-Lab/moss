/**
 * publish-disclosure — the "Didn't get it?" block of the first-publish surface.
 *
 * One concern: what moss offers a user whose magic link has not arrived. That
 * is the two remedies (resend, use another address), the advice above them,
 * and — the part that makes this a unit rather than markup — the schedule on
 * which the offer appears at all.
 *
 * publish-form.ts asks this module *when* rather than owning *how*.
 */

import { t } from '@symbiosis-lab/moss-ui/ui/i18n/index';
import { morphHeight, revealRow } from '@symbiosis-lab/moss-ui/ui/shared/ui/morph';
import {
  createResendControl,
  type ResendControl,
  type ResendNotice,
} from '@symbiosis-lab/moss-ui/ui/shared/ui/resend-control';

// ── Escalation beats ────────────────────────────────────────────────────────
//
// The whole escalation lives inside seta's 5-minute session budget
// (`createAuthSession` sets expiresAt = now + 300s), so both constants are
// placed against that ceiling rather than against a vague notion of "realistic
// delivery":
//
//   20s — longer than a fast provider's delivery, so we never offer help before
//         help is needed; ~7% of the budget spent.
//   75s — a quarter of the budget gone. Delivery has almost certainly either
//         happened or failed, and there are still ~225s of link life left in
//         which to act on the advice. Offering it much later would leave no
//         time to use it.
//
// Neither beat changes an existing element's colour or the seal's state. The
// auto-expand fires at most once per `awaiting` entry and is cancelled by any
// user interaction with the disclosure — a UI that re-opens something you just
// closed is nagging.
const DISCLOSURE_OFFER_MS = 20_000;
const DISCLOSURE_AUTO_EXPAND_MS = 75_000;

export interface PublishDisclosureOptions {
  /** The box whose height is animated — the MODAL container, not the form. */
  morphTarget: HTMLElement;
  onResend(): Promise<{ ok: true } | { ok: false; error: string }>;
  /** Resend outcomes go to the surface's own notice region. */
  onStatus(notice: ResendNotice | null): void;
  /** "Use a different address" — the modal stops the poller. */
  onUseOtherAddress(): void;
}

export interface PublishDisclosure {
  el: HTMLElement;
  /** Reveal the offer (escalation beat 1, or an expired link). */
  show(): void;
  /** Open the advice block (escalation beat 2, or a user click). */
  expand(): void;
  /** Hide the offer, leaving the advice as the user left it. */
  hide(): void;
  /** Hide AND forget the user's choice — a phase that starts the flow over. */
  reset(): void;
  /** Start the beats for one `awaiting` entry. Idempotent: re-arms. */
  startEscalation(): void;
  /** A timer that outlives its phase would expand advice over a moved-on UI. */
  clearEscalation(): void;
  armResend(): void;
  enableResend(): void;
  destroy(): void;
}

export function createPublishDisclosure(
  options: PublishDisclosureOptions,
): PublishDisclosure {
  let userTouched = false;
  let timers: number[] = [];

  const el = document.createElement('div');
  el.className = 'fp-disclosure';
  el.hidden = true;

  const adviceId = `fp-advice-${Math.random().toString(36).slice(2, 8)}`;
  const toggle = document.createElement('button');
  toggle.type = 'button';
  toggle.className = 'moss-link--subtle fp-disclosure-toggle';
  toggle.setAttribute('aria-expanded', 'false');
  toggle.setAttribute('aria-controls', adviceId);
  toggle.textContent = t('publish.awaiting_hint');
  el.appendChild(toggle);

  const advice = document.createElement('div');
  advice.className = 'fp-advice';
  advice.id = adviceId;
  advice.hidden = true;

  const adviceText = document.createElement('p');
  adviceText.className = 'fp-advice-text';
  adviceText.textContent = t('publish.awaiting_advice');
  advice.appendChild(adviceText);

  const adviceActions = document.createElement('div');
  adviceActions.className = 'fp-advice-actions';

  const resend: ResendControl = createResendControl({
    // A real control, not a text link: inside the advice block it is the one
    // action that resolves the situation, and "Use a different address" beside
    // it is the escape hatch. Two subtle links read as one undifferentiated
    // pair; an outlined button next to a link reads as an answer and an
    // alternative. `--small` because it lives in the fine print, not the
    // form's commit row — the CTA below is still the surface's loudest button.
    className: 'moss-btn moss-btn--small moss-btn-secondary moss-resend-btn',
    textAlign: 'center',
    label: () => t('publish.resend'),
    countdownLabel: (s) => t('publish.resend_in', { s }),
    onResend: () => options.onResend(),
    onStatus: (notice) => options.onStatus(notice),
  });
  adviceActions.appendChild(resend.el);

  const otherAddressBtn = document.createElement('button');
  otherAddressBtn.type = 'button';
  otherAddressBtn.className = 'moss-link--subtle fp-other-address';
  otherAddressBtn.textContent = t('publish.use_other_email');
  otherAddressBtn.addEventListener('click', () => options.onUseOtherAddress());
  adviceActions.appendChild(otherAddressBtn);

  advice.appendChild(adviceActions);
  el.appendChild(advice);

  function show(): void {
    if (!el.hidden) return;
    void morphHeight(options.morphTarget, () => {
      el.hidden = false;
      revealRow(el);
    });
  }

  function expand(): void {
    if (!advice.hidden) return;
    void morphHeight(options.morphTarget, () => {
      advice.hidden = false;
      toggle.setAttribute('aria-expanded', 'true');
      revealRow(advice);
    });
  }

  toggle.addEventListener('click', () => {
    userTouched = true;
    if (advice.hidden) {
      expand();
      return;
    }
    // Every other height change on this surface morphs; a collapse that
    // snapped would be the one place the modal jumps.
    void morphHeight(options.morphTarget, () => {
      advice.hidden = true;
      toggle.setAttribute('aria-expanded', 'false');
    });
  });

  function clearEscalation(): void {
    for (const id of timers) clearTimeout(id);
    timers = [];
  }

  return {
    el,
    show,
    expand,
    hide() {
      el.hidden = true;
    },
    reset() {
      el.hidden = true;
      advice.hidden = true;
      toggle.setAttribute('aria-expanded', 'false');
      userTouched = false;
    },
    startEscalation() {
      clearEscalation();
      timers = [
        window.setTimeout(show, DISCLOSURE_OFFER_MS),
        window.setTimeout(() => {
          // At most once, and never against the user's own choice.
          if (userTouched) return;
          show();
          expand();
        }, DISCLOSURE_AUTO_EXPAND_MS),
      ];
    },
    clearEscalation,
    armResend: () => resend.arm(),
    enableResend: () => resend.enable(),
    destroy() {
      clearEscalation();
      resend.destroy();
    },
  };
}
