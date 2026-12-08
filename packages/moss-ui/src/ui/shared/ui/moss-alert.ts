/**
 * moss-alert.ts — confirmations and failure messages drawn in the webview,
 * in place of native dialogs.
 *
 * `window.confirm`/`alert` are IPC calls in a webview, and the Tauri dialog
 * plugin that stands in for them cannot be styled, does not open at all on
 * the browser/HTTP carrier (where the fallback would answer "no" to a
 * question the user never saw), and stacks outside moss's own z-index scale.
 * A native OS dialog is a last resort, not the default. Every confirmation
 * and every failure message moss shows the user is a moss alert built on
 * BaseModal/OutcomeModal instead — the same promise-returning shape as a
 * native dialog call, so call sites stay small.
 *
 * Destructive styling follows the same HIG-Alerts adaptation as every other
 * confirm dialog in this contract: red marks a consequence the user didn't
 * choose or one with no undo, not one they clicked their way into. Callers
 * pass `destructive: true` when the action has neither an OS Trash nor a
 * moss "undo" behind it (see each call site for its own reasoning).
 */

import { OutcomeModal } from "./outcome-modal";
import { t } from "../../i18n";

export interface MossConfirmOptions {
  /**
   * Required — HIG Alerts: "Avoid using OK as the default button title
   * unless the alert is purely informational... A specific button title
   * like 'Erase,' 'Convert,' 'Clear,' or 'Delete' helps people understand
   * the action they're taking." A confirm dialog is never purely
   * informational, so there is no generic default to fall back to.
   */
  confirmLabel: string;
  /** Defaults to a generic "Cancel". */
  cancelLabel?: string;
  /** See the file header. */
  destructive?: boolean;
  /** A line under the question, for the one consequence its words cannot carry. */
  body?: string;
}

interface AlertChoice {
  label: string;
  look: "secondary" | "primary" | "danger";
  action: string;
}

/**
 * One shared shape for the confirm, the one-button informational alert and
 * the question with several answers. Apple's guidance for the one-button one
 * is the SAME dialog without a cancel: "if you must display an alert with a
 * single button that's also the default, use a Done button, not a Cancel
 * button" (HIG Alerts).
 */
class AlertModal extends OutcomeModal {
  private picked = -1;

  /** `onPick` gets the choice's place, or -1 for any other close. */
  constructor(
    private readonly message: string,
    private readonly body: string | undefined,
    private readonly choices: AlertChoice[],
    onPick: (index: number) => void,
  ) {
    super(() => onPick(this.picked));
    this.container.classList.add("moss-modal--confirm");
  }

  renderContent(): HTMLElement {
    const root = document.createElement("div");
    root.className = "moss-alert-modal moss-stack";

    // Today's callers pass one sentence, not a title+body pair — this slot
    // carries it as the title (no separate body), the faithful port of what
    // the native dialogs showed rather than a copy rewrite.
    const title = document.createElement("h2");
    title.className = "moss-modal-title";
    title.textContent = this.message;
    root.appendChild(title);
    if (this.body) {
      const body = document.createElement("p");
      body.className = "moss-modal-body moss-text--muted";
      body.textContent = this.body;
      root.appendChild(body);
    }

    const actions = document.createElement("div");
    actions.className = "moss-modal-actions";

    this.choices.forEach(({ label, look, action }, i) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = `moss-btn moss-btn-${look}`;
      button.setAttribute("data-action", action);
      button.textContent = label;
      button.addEventListener("click", () => {
        this.picked = i;
        this.finish(true);
      });
      actions.appendChild(button);
    });

    root.appendChild(actions);
    return root;
  }
}

function show(message: string, body: string | undefined, choices: AlertChoice[]): Promise<number> {
  return new Promise((resolve) => {
    const modal = new AlertModal(message, body, choices, resolve);
    modal.open();
    if (!modal.isOpen()) resolve(-1);
  });
}

/**
 * Ask the user to confirm, returning their answer — the moss-alert
 * replacement for a native confirm dialog.
 *
 * Never throws. `BaseModal`'s per-class singleton guard refuses a second
 * live instance of the SAME modal class rather than stacking one on top of
 * the other; if that happens here (two confirms requested back to back
 * before the first is answered), this resolves `false` rather than leaving
 * the caller's `await` hanging forever — fail to no, as when no dialog can
 * be shown at all.
 */
export async function mossConfirm(message: string, opts: MossConfirmOptions): Promise<boolean> {
  const picked = await show(message, opts.body, [
    { label: opts.cancelLabel ?? t("dialog.cancel"), look: "secondary", action: "cancel" },
    { label: opts.confirmLabel, look: opts.destructive ? "danger" : "primary", action: "confirm" },
  ]);
  return picked === 1;
}

/**
 * Ask a question with one to three answers, the last of them the default.
 * Resolves to the answer's place in `labels`, or -1 when it was dismissed.
 */
export function mossChoose(message: string, labels: string[], body?: string): Promise<number> {
  return show(message, body, labels.map((label, i) => ({ label, look: i === labels.length - 1 ? "primary" : "secondary", action: `choice-${i}` })));
}

/**
 * Tell the user something went wrong — the moss-alert replacement for a
 * native message dialog. One Done button, never styled as
 * destructive (nothing here is a choice).
 */
export async function mossAlert(message: string, opts: { okLabel?: string } = {}): Promise<void> {
  await show(message, undefined, [{ label: opts.okLabel ?? t("dialog.ok"), look: "primary", action: "confirm" }]);
}
