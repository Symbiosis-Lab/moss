/**
 * Follows a newsletter the server answered before it finished sending: one
 * status line that says how far it has got, until it is sent or stops. The
 * composer has closed by then; the writer keeps working.
 */

import { showOrUpdateToast, updateToast, removeToastById } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { t, formatNumber } from "@symbiosis-lab/moss-ui/ui/i18n/index";

/** The answer of `commands.emailSendProgress`, as much of it as this reads. */
type ProgressCheck = () => Promise<
  | { status: "ok"; data: { state: string; recipient_count: number; attempts?: number; days_left?: number | null; held_reason?: string | null } }
  | { status: "error"; error: unknown }
>;

export interface FollowedSend {
  sendId: string;
  check: ProgressCheck;
  sent: number;
  total: number;
  /** The server's estimate, today included. */
  daysLeft?: number | null;
  /** The caller found the send held for review. */
  held?: boolean;
  /** The send finished; `sent` readers have it. */
  onSent: (sent: number) => void;
  /** The mail service kept refusing, or the send is now held; `sent` readers have it. */
  onStopped: (sent: number) => void;
  intervalMs?: number;
}

/** A sentence about how long a send takes, from two days up; the server gives the number. */
export function daysText(key: "composer.recapDays" | "composer.daysLeft", days: number | null | undefined): string {
  return days != null && days >= 2 ? t(key, { days: formatNumber(days) }) : "";
}

/** The sends being followed, each with what shows its line again from a newer answer. */
const followed = new Map<string, (now: FollowedSend) => void>();

/** Only shows the line again for a send that is being followed already. */
export function followSend(send: FollowedSend): void {
  const again = followed.get(send.sendId);
  if (again) return again(send);
  const id = `email-send-${send.sendId}`;
  const counts = (sent: number) => ({ sent: formatNumber(sent), total: formatNumber(send.total) });
  const sending = (sent: number, days: number | null | undefined) => {
    const soFar = t("composer.sendingInBackground", counts(sent));
    const left = daysText("composer.daysLeft", days);
    // A full-width stop carries its own space.
    return left ? soFar + (soFar.endsWith("。") ? "" : " ") + left : soFar;
  };
  const paused = (sent: number) => t(send.total === 1 ? "composer.sendHeld_one" : "composer.sendHeld", counts(sent));
  // Both also bring back a line the writer closed.
  const show = (message: string) => showOrUpdateToast(message, { id, persistent: true });
  const warn = (message: string) => {
    show(message);
    updateToast(id, { type: "warning", dismissible: true });
  };
  let held = false;
  const start = (now: FollowedSend) => {
    held = now.held ?? false;
    if (held) warn(paused(now.sent));
    else show(sending(now.sent, now.daysLeft));
  };
  followed.set(send.sendId, start);
  start(send);

  const poll = async () => {
    const res = await send.check().catch(() => null);
    // A failed check (offline, signed out) says nothing about the send; ask again later.
    if (res?.status !== "ok") return schedule();
    const { state, recipient_count: sent, attempts, days_left: days, held_reason: heldReason } = res.data;
    if (state === "sent") {
      followed.delete(send.sendId);
      removeToastById(id);
      send.onSent(sent);
    } else if (heldReason) {
      if (!held) {
        warn(paused(sent));
        send.onStopped(sent);
      }
      held = true;
      schedule();
    } else if (state === "failed") {
      warn(t("composer.sendStopped", counts(sent)));
      followed.delete(send.sendId);
      send.onStopped(sent);
    } else {
      const message = (attempts ?? 0) > 0 ? t("composer.sendWaiting", counts(sent)) : sending(sent, days);
      if (held) show(message);
      else updateToast(id, { message });
      held = false;
      schedule();
    }
  };
  // A review can take days, so a held send is asked about every ten minutes.
  const schedule = () => void setTimeout(() => void poll(), (send.intervalMs ?? 15_000) * (held ? 40 : 1));
  schedule();
}
