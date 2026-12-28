import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", () => ({
  showOrUpdateToast: vi.fn(),
  updateToast: vi.fn(),
  removeToastById: vi.fn(),
  showAck: vi.fn(),
}));
vi.mock("../../../bindings", () => ({ commands: { emailUnfinishedSends: vi.fn(), emailSendProgress: vi.fn() } }));

import { showAck, showOrUpdateToast, removeToastById } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";
import { commands } from "../../../bindings";
import { resumeSends } from "../composer-context";

const messages = () => vi.mocked(showOrUpdateToast).mock.calls.map((c) => c[0]);

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
});
afterEach(() => vi.useRealTimers());

describe("after a restart", () => {
  const unfinished = (...ids: string[]) => vi.mocked(commands.emailUnfinishedSends)
    .mockResolvedValue({ status: "ok", data: ids.map((send_id) => ({ send_id, audience: { type: "all" } })) } as never);
  const server = (answers: Record<string, object>, error = "offline") => vi.mocked(commands.emailSendProgress)
    .mockImplementation(async (_folder, id) => (answers[id] ? { status: "ok", data: answers[id] } : { status: "error", error }) as never);
  const sending = (days_left: number) => ({ state: "sending", recipient_count: 450, audience_size: 3000, attempts: 0, days_left });

  it("takes up the line of a letter with days to go, and hands over when it is sent", async () => {
    unfinished("long");
    server({ long: sending(4) });
    await resumeSends("/a");
    expect(messages()).toEqual([expect.stringMatching(/450 of 3,000 readers.*About 4 days left\.$/)]);
    server({ long: { state: "sent", recipient_count: 3000 } });
    await vi.advanceTimersByTimeAsync(15_000);
    expect(removeToastById).toHaveBeenCalledWith("email-send-long");
    expect(vi.mocked(showAck).mock.calls[0][0]).toContain("3,000");
  });

  it("says nothing for a letter done today or one that stopped", async () => {
    unfinished("small", "stopped");
    server({ small: sending(1), stopped: { ...sending(4), state: "failed" } });
    await resumeSends("/b");
    expect(messages()).toEqual([]);
  });

  it("says a held letter is paused, not how many days are left", async () => {
    unfinished("held");
    server({ held: { ...sending(4), state: "failed", held_reason: "60 of 600 addresses bounced" } });
    await resumeSends("/e");
    expect(messages()).toEqual(["Your newsletter is paused after 450 of 3,000 readers. Write to hi@symbiosis-lab.org to continue it."]);
  });

  it("asks no more about a letter the service has no record of, and still takes up the others", async () => {
    unfinished("lost", "long");
    server({ long: sending(4) }, "send_progress failed: API error: 404 - not_found");
    void resumeSends("/g");
    await vi.advanceTimersByTimeAsync(3_600_000);
    expect(vi.mocked(commands.emailSendProgress).mock.calls.filter(([, id]) => id === "lost")).toHaveLength(1);
    expect(messages()[0]).toContain("450 of 3,000 readers");
  });

  it.each([
    ["offline"],
    ["send_progress failed: API error: 404 - Not found"],
    ["send_progress failed: API error: 404 - Site not found"],
  ])("asks ever more rarely when the answer says nothing about the letter: %s", async (error) => {
    unfinished("long");
    server({}, error);
    void resumeSends(`/f/${error}`);
    await vi.advanceTimersByTimeAsync(3_600_000);
    const asked = vi.mocked(commands.emailSendProgress).mock.calls.length;
    expect(asked).toBeGreaterThan(5);
    expect(asked).toBeLessThan(13);
  });

  it("asks again when the app opened without a network", async () => {
    unfinished("long");
    server({});
    void resumeSends("/d");
    await vi.advanceTimersByTimeAsync(0);
    expect(messages()).toEqual([]);
    server({ long: sending(4) });
    await vi.advanceTimersByTimeAsync(15_000);
    expect(messages()).toHaveLength(1);
  });

  it("asks once for each folder, so a letter sent since then keeps one line", async () => {
    unfinished("long");
    server({ long: sending(4) });
    await resumeSends("/c");
    await resumeSends("/c");
    expect(commands.emailUnfinishedSends).toHaveBeenCalledTimes(1);
  });
});
