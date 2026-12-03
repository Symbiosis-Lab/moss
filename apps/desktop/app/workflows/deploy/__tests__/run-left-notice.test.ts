import { describe, expect, test, vi } from "vitest";

const showToast = vi.hoisted(() => vi.fn());
vi.mock("@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager", async (real) => ({ ...(await real<object>()), showToast }));

import { noticeLeft } from "../ship-ring";

describe("the notice after a stop", () => {
  test("offers Publish again and goes by itself", () => {
    const again = vi.fn();
    noticeLeft([["substack", "Substack"]], again);
    const options = showToast.mock.calls[0][1];
    expect(options.duration).toBeGreaterThan(0);
    options.actions[0].onClick();
    expect(again).toHaveBeenCalledTimes(1);
  });

  test("says nothing when nothing is left", () => {
    showToast.mockClear();
    noticeLeft([], () => {});
    expect(showToast).not.toHaveBeenCalled();
  });
});
