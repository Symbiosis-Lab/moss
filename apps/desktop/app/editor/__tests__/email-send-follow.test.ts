import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", () => ({
  showOrUpdateToast: vi.fn(),
  updateToast: vi.fn(),
  removeToastById: vi.fn(),
}));

import { showOrUpdateToast, updateToast, removeToastById } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { setLocale } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { followSend } from "../email-send-follow";

let sendId = "";
let tests = 0;
const progress = vi.fn();
const answer = (state: "sending" | "sent" | "failed", recipient_count: number, attempts = 0) =>
  ({ status: "ok", data: { send_id: sendId, state, recipient_count, audience_size: 2000, attempts } }) as const;
const lines: string[] = [];
const messages = () => lines;

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  lines.length = 0;
  sendId = `s${++tests}`;
  vi.mocked(showOrUpdateToast).mockImplementation((message) => void lines.push(message));
  vi.mocked(updateToast).mockImplementation((_id, { message }) => void (message && lines.push(message)));
  progress.mockReset();
});
afterEach(() => vi.useRealTimers());

function follow(answered: { sent?: number; held?: boolean } = {}) {
  const onSent = vi.fn();
  const onStopped = vi.fn();
  followSend({ sendId, check: progress, sent: 100, total: 2000, onSent, onStopped, intervalMs: 1000, ...answered });
  return { onSent, onStopped };
}

describe("followSend", () => {
  it("says how many days are left, from two up, and nothing when the server gives none", async () => {
    const left = (days_left?: number | null) => ({ ...answer("sending", 600), data: { ...answer("sending", 600).data, days_left } });
    progress.mockResolvedValueOnce(left(4)).mockResolvedValueOnce(left(1)).mockResolvedValueOnce(left(null)).mockResolvedValueOnce(left());
    followSend({ sendId, check: progress, sent: 100, total: 2000, daysLeft: 5, onSent: vi.fn(), onStopped: vi.fn(), intervalMs: 1000 });
    for (let i = 0; i < 4; i++) await vi.advanceTimersByTimeAsync(1000);
    const [first, second, ...rest] = messages();
    expect(first).toMatch(/About 5 days left\.$/);
    expect(second).toMatch(/About 4 days left\.$/);
    expect(rest).toHaveLength(3);
    for (const message of rest) expect(message).not.toMatch(/days? left/);
  });

  it.each([[0], [1], [null], [undefined]])("says nothing about days when a send starts with %s left", (daysLeft) => {
    followSend({ sendId, check: progress, sent: 0, total: 99, daysLeft, onSent: vi.fn(), onStopped: vi.fn() });
    expect(messages()[0]).toMatch(/in the background\.$/);
  });

  it("puts no space between the two sentences in Chinese", () => {
    setLocale("zh-hans");
    try {
      followSend({ sendId, check: progress, sent: 100, total: 2000, daysLeft: 5, onSent: vi.fn(), onStopped: vi.fn() });
      expect(messages()[0]).toMatch(/。大约还需 5 天。$/);
    } finally {
      setLocale("en");
    }
  });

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
    expect(removeToastById).toHaveBeenCalledWith(`email-send-${sendId}`);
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

  const held = (sent: number) => ({ status: "ok", data: { ...answer("failed", sent).data, held_reason: "60 of 600 addresses bounced" } }) as const;

  it("says a held letter is paused and whom to write to, never to send it again", async () => {
    progress.mockResolvedValue(held(600));
    const { onStopped } = follow();
    await vi.advanceTimersByTimeAsync(100_000);
    expect(messages()[1]).toBe("Your newsletter is paused after 600 of 2,000 readers. Write to hi@symbiosis-lab.org to continue it.");
    expect(messages().join()).not.toMatch(/Send the post again/);
    expect(onStopped).toHaveBeenCalledTimes(1);
    expect(onStopped).toHaveBeenCalledWith(600);
    // A review can take days: 1 s, then every 40 s.
    expect(progress).toHaveBeenCalledTimes(3);
  });

  it("follows a letter once, however often it is asked to", async () => {
    progress.mockResolvedValue(answer("sent", 2000));
    const [first, second] = [follow(), follow()];
    await vi.advanceTimersByTimeAsync(1000);
    expect([first.onSent, second.onSent].map((f) => f.mock.calls.length)).toEqual([1, 0]);
    lines.length = 0;
    follow();
    expect(messages()).toHaveLength(1);
  });

  it("shows the line again when a held letter is sent again", async () => {
    progress.mockResolvedValue(held(600));
    follow();
    await vi.advanceTimersByTimeAsync(1000);
    lines.length = 0;
    const { onStopped } = follow({ sent: 600, held: true });
    expect(messages()).toEqual([expect.stringMatching(/is paused after 600 of 2,000/)]);
    expect(onStopped).not.toHaveBeenCalled();
  });

  it("shows progress when a letter sent again was released since the last look", async () => {
    progress.mockResolvedValue(held(600));
    follow();
    await vi.advanceTimersByTimeAsync(1000);
    lines.length = 0;
    follow({ sent: 700 });
    expect(messages()).toEqual([expect.stringMatching(/700 of 2,000 readers so far/)]);
  });

  it("keeps following when a status check throws", async () => {
    progress.mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(answer("sent", 2000));
    const { onSent } = follow();
    await vi.advanceTimersByTimeAsync(2000);
    expect(onSent).toHaveBeenCalledWith(2000);
  });

  it("goes on with a held letter that was released", async () => {
    progress.mockResolvedValueOnce(held(600)).mockResolvedValueOnce(answer("sending", 700)).mockResolvedValueOnce(answer("sent", 2000));
    const { onSent } = follow();
    await vi.advanceTimersByTimeAsync(42_000);
    // Shown anew: the writer may have closed the pause line.
    expect(showOrUpdateToast).toHaveBeenLastCalledWith(expect.stringMatching(/700 of 2,000/), { id: `email-send-${sendId}`, persistent: true });
    expect(onSent).toHaveBeenCalledWith(2000);
  });

  it.each([
    ["en", "Your newsletter is paused after 0 of 1 reader. Write to hi@symbiosis-lab.org to continue it."],
    ["de", "Dein Newsletter ist nach 0 von 1 Leser:in pausiert. Schreib an hi@symbiosis-lab.org, damit er weitergeht."],
    ["zh-hans", "邮件发给 1 位读者中的 0 位后暂停了。请写信到 hi@symbiosis-lab.org 继续发送。"],
    ["zh-hant", "郵件發給 1 位讀者中的 0 位後暫停了。請寫信到 hi@symbiosis-lab.org 繼續發送。"],
  ] as const)("names a single reader in %s", async (locale, text) => {
    setLocale(locale);
    progress.mockResolvedValue(held(0));
    followSend({ sendId, check: progress, sent: 0, total: 1, onSent: vi.fn(), onStopped: vi.fn(), intervalMs: 1000 });
    await vi.advanceTimersByTimeAsync(1000);
    setLocale("en");
    expect(messages()[1]).toBe(text);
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
