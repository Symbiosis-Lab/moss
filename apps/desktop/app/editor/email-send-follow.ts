/**
 * Follows a newsletter the server answered before it finished sending: one
 * status line that says how far it has got, until it is sent or stops. The
 * composer has closed by then; the writer keeps working.
 */

import { showOrUpdateToast, updateToast, removeToastById } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { t, formatNumber } from "@symbiosis-lab/moss-ui/ui/i18n/index";

/** The answer of `commands.emailSendProgress`, as much of it as this reads. */
type ProgressCheck = () => Promise<
  | { status: "ok"; data: { state: string; recipient_count: number; attempts?: number } }
  | { status: "error"; error: unknown }
>;

export interface FollowedSend {
  sendId: string;
  check: ProgressCheck;
  sent: number;
  total: number;
  /** The send finished; `sent` readers have it. */
  onSent: (sent: number) => void;
  /** The mail service kept refusing; `sent` readers have it. */
  onStopped: (sent: number) => void;
  intervalMs?: number;
}

export function followSend(send: FollowedSend): void {
  const id = `email-send-${send.sendId}`;
  const counts = (sent: number) => ({ sent: formatNumber(sent), total: formatNumber(send.total) });
  showOrUpdateToast(t("composer.sendingInBackground", counts(send.sent)), { id, persistent: true });

  const poll = async () => {
    const res = await send.check();
    // A failed check (offline, signed out) says nothing about the send; ask again later.
    if (res.status !== "ok") return schedule();
    const { state, recipient_count: sent, attempts } = res.data;
    if (state === "sent") {
      removeToastById(id);
      send.onSent(sent);
    } else if (state === "failed") {
      updateToast(id, { message: t("composer.sendStopped", counts(sent)), type: "warning", dismissible: true });
      send.onStopped(sent);
    } else {
      const key = (attempts ?? 0) > 0 ? "composer.sendWaiting" : "composer.sendingInBackground";
      updateToast(id, { message: t(key, counts(sent)) });
      schedule();
    }
  };
  const schedule = () => void setTimeout(() => void poll(), send.intervalMs ?? 15_000);
  schedule();
}
