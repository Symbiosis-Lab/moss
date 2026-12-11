import { afterEach, describe, expect, test, vi } from "vitest";

const [showToast, removeToastById] = vi.hoisted(() => [vi.fn(), vi.fn()]);
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", async (real) => ({ ...(await real<object>()), showToast, removeToastById }));

import { noticeLeft } from "../ship-ring";

describe("the notice after a stop", () => {
  afterEach(() => { vi.useRealTimers(); });

  test("stays while the sheet is open, goes by itself after it, and offers Publish again", () => {
    vi.useFakeTimers();
    const again = vi.fn();
    let open = true;
    noticeLeft([["substack", "Substack"]], again, () => open);
    // The toast manager is mocked, so only this shows it would not drop the notice itself at its own timeout.
    expect(showToast.mock.lastCall![1]).toMatchObject({ persistent: true });
    expect(showToast.mock.lastCall![1]).not.toHaveProperty("duration");
    vi.advanceTimersByTime(60_000);
    expect(removeToastById).not.toHaveBeenCalled();
    open = false;
    vi.advanceTimersByTime(7000);
    expect(removeToastById).toHaveBeenCalledTimes(1);

    noticeLeft([["substack", "Substack"]], again, () => open);
    showToast.mock.lastCall![1].actions[0].onClick();
    expect(again).toHaveBeenCalledTimes(1);
  });

  test("says nothing when nothing is left", () => {
    showToast.mockClear();
    noticeLeft([], () => {}, () => false);
    expect(showToast).not.toHaveBeenCalled();
  });
});
