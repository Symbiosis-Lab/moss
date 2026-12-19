import { describe, test, expect, vi, afterEach } from "vitest";

const tauriInvoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => tauriInvoke(...args),
  Channel: class {},
}));

import "../desktop-host";
import { engine } from "@symbiosis-lab/moss-ui/ui/engine";

const g = globalThis as { __TAURI__?: unknown; __MOSS_HTTP_TOKEN__?: string; fetch?: unknown };

afterEach(() => {
  delete g.__TAURI__;
  delete g.__MOSS_HTTP_TOKEN__;
  delete g.fetch;
  tauriInvoke.mockReset();
});

describe("the desktop host's engine transport", () => {
  test("in the app, a command runs through engine_invoke with the engine's own argument names", async () => {
    g.__TAURI__ = { core: {} };
    tauriInvoke.mockResolvedValue({ position: "page", auto: {} });
    expect(await engine.pageFacts("/site/a.md")).toEqual({ status: "ok", data: { position: "page", auto: {} } });
    expect(tauriInvoke).toHaveBeenCalledWith("engine_invoke", { cmd: "page_facts", args: { filePath: "/site/a.md" } });
  });

  test("in a browser, a command goes to the carrier route for its tier", async () => {
    g.__MOSS_HTTP_TOKEN__ = "t";
    const fetch = vi.fn(async () => ({ ok: true, status: 200, text: async () => "{}", json: async () => ({}) }) as unknown as Response);
    g.fetch = fetch;
    await engine.moveEntries(["a.md"], "posts");
    expect(fetch).toHaveBeenCalledWith("/__moss/mutate/move_entries", expect.objectContaining({ body: JSON.stringify({ paths: ["a.md"], targetDir: "posts" }) }));
    expect(tauriInvoke).not.toHaveBeenCalled();
  });
});
