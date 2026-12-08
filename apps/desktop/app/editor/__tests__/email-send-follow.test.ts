import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", () => ({
  showOrUpdateToast: vi.fn(),
  updateToast: vi.fn(),
  removeToastById: vi.fn(),
}));

import { showOrUpdateToast, updateToast, removeToastById } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { followSend } from "../email-send-follow";

const progress = vi.fn();
const answer = (state: "sending" | "sent" | "failed", recipient_count: number, attempts = 0) =>
  ({ status: "ok", data: { send_id: "s1", state, recipient_count, audience_size: 2000, attempts } }) as const;
const messages = () => [
  ...vi.mocked(showOrUpdateToast).mock.calls.map((c) => c[0]),
  ...vi.mocked(updateToast).mock.calls.map((c) => c[1].message),
];

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  progress.mockReset();
});
afterEach(() => vi.useRealTimers());

function follow() {
  const onSent = vi.fn();
  const onStopped = vi.fn();
  followSend({ sendId: "s1", check: progress, sent: 100, total: 2000, onSent, onStopped, intervalMs: 1000 });
  return { onSent, onStopped };
}

describe("followSend", () => {
  it("says how far a send has got until it is sent, then hands over", async () => {
    progress
      .mockResolvedValueOnce(answer("sending", 600))
      .mockResolvedValueOnce(answer("sent", 2000));
    const { onSent, onStopped } = follow();

    await vi.advanceTimersByTimeAsync(1000);
    await vi.advanceTimersByTimeAsync(1000);

    expect(messages()).toEqual([
      expect.stringContaining("100 of 2,000"),
      expect.stringContaining("600 of 2,000"),
    ]);
    expect(removeToastById).toHaveBeenCalledWith("email-send-s1");
    expect(onSent).toHaveBeenCalledWith(2000);
    expect(onStopped).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(5000);
    expect(progress).toHaveBeenCalledTimes(2);
  });

  it("says a send is waiting while the mail service refuses, and when it stopped", async () => {
    progress
      .mockResolvedValueOnce(answer("sending", 100, 2))
      .mockResolvedValueOnce(answer("failed", 100, 8));
    const { onSent, onStopped } = follow();

    await vi.advanceTimersByTimeAsync(2000);

    expect(messages().slice(1)).toEqual([
      expect.stringMatching(/paused.*100 of 2,000/),
      expect.stringMatching(/stopped after 100 of 2,000/),
    ]);
    expect(onStopped).toHaveBeenCalledWith(100);
    expect(onSent).not.toHaveBeenCalled();
  });

  it("keeps asking after a check that failed", async () => {
    progress
      .mockResolvedValueOnce({ status: "error", error: "offline" })
      .mockResolvedValueOnce(answer("sent", 2000));
    const { onSent } = follow();

    await vi.advanceTimersByTimeAsync(2000);
    expect(onSent).toHaveBeenCalledWith(2000);
  });
});
