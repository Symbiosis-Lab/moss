/**
 * Tests for event-ends.ts on a page left open: it turns at the end without a
 * reload, a far end waits past setTimeout's limit, and a tab shown again
 * catches up at once.
 */

import { describe, test, expect, beforeEach, afterEach, vi } from "vitest";

const START = new Date("2030-06-01T12:00").getTime();

const when = () => (document.querySelector("[data-when]") as HTMLElement).dataset.when;

async function openPage(ends: string) {
  document.body.innerHTML = `<span data-when="upcoming" data-ends="${ends}"><a class="moss-event-tickets" href="/t">Tickets</a></span>`;
  vi.resetModules();
  await import("../event-ends");
}

describe("a page left open", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(START);
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  test("turns past at the end", async () => {
    await openPage("2030-06-01T12:05");
    vi.advanceTimersByTime(5 * 60 * 1000 - 1);
    expect(when()).toBe("upcoming");
    vi.advanceTimersByTime(1);
    expect(when()).toBe("past");
    expect(document.querySelector(".moss-event-tickets")).toBeNull();
  });

  test("never asks setTimeout for more than its limit, which it would fire at once", async () => {
    const set = vi.spyOn(globalThis, "setTimeout");
    await openPage("2030-07-01T12:00");
    const delays = set.mock.calls.map((call) => call[1] ?? 0);
    expect(delays).toEqual([2 ** 31 - 1]);
    set.mockRestore();
  });

  test("catches up when its tab is shown again", async () => {
    await openPage("2030-06-01T12:05");
    // The clock moves on while the tab's timers are held back.
    vi.setSystemTime(START + 10 * 60 * 1000);
    expect(when()).toBe("upcoming");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(when()).toBe("past");
  });
});
