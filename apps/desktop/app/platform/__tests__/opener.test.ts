/**
 * The desktop's opener hands a URL to the OS in the app and opens a tab in the
 * browser carrier. The http(s) gate in front of it is `utils/open-external.ts`'s.
 */
import { describe, test, expect, vi, afterEach } from "vitest";

const tauriOpenUrl = vi.fn(async (_url: string) => {});
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: (url: string) => tauriOpenUrl(url),
}));

import { openUrl } from "../opener";

const g = globalThis as { __TAURI__?: unknown };

afterEach(() => {
  delete g.__TAURI__;
  tauriOpenUrl.mockClear();
  vi.restoreAllMocks();
});

describe("openUrl", () => {
  test("hands the URL to the OS handler in the app", async () => {
    g.__TAURI__ = { core: {} };
    const openSpy = vi.spyOn(window, "open");
    await openUrl("https://mosspub.com/pricing");
    expect(tauriOpenUrl).toHaveBeenCalledWith("https://mosspub.com/pricing");
    expect(openSpy).not.toHaveBeenCalled();
  });

  test("opens a tab in the browser carrier", async () => {
    const openSpy = vi.spyOn(window, "open").mockReturnValue({} as Window);
    await openUrl("http://localhost:1234/");
    expect(openSpy).toHaveBeenCalledWith("http://localhost:1234/", "_blank", "noopener,noreferrer");
    expect(tauriOpenUrl).not.toHaveBeenCalled();
  });

  test("rejects when the browser blocked the tab", async () => {
    vi.spyOn(window, "open").mockReturnValue(null);
    await expect(openUrl("https://example.com")).rejects.toThrow("blocked");
  });
});
