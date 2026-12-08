/**
 * The platform seam is the ONE indirection every command flows through, so its
 * two carriers get pinned here:
 *   - in Tauri, `invoke` is a byte-for-byte passthrough to `@tauri-apps/api/core`
 *     (the guarantee the whole unit suite + e2e rest on);
 *   - in a plain browser, it routes to the HTTP command carrier with the right
 *     path, headers, and success/throw contract.
 */

import { describe, test, expect, vi, beforeEach, afterEach } from "vitest";

// The seam re-exports Channel from core and imports invoke from it; give the
// mock both so module evaluation succeeds.
const tauriInvoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => tauriInvoke(...args),
  Channel: class {},
}));

import { invoke } from "../invoke";

type MutableGlobal = {
  __TAURI__?: unknown;
  __MOSS_HTTP_TOKEN__?: string;
  fetch?: unknown;
};

const g = globalThis as MutableGlobal;

afterEach(() => {
  delete g.__TAURI__;
  delete g.__MOSS_HTTP_TOKEN__;
  vi.restoreAllMocks();
  tauriInvoke.mockReset();
});

describe("invoke — Tauri passthrough", () => {
  beforeEach(() => {
    g.__TAURI__ = { core: {} };
  });

  test("delegates to @tauri-apps/api/core with identical cmd + args", async () => {
    tauriInvoke.mockResolvedValue({ ok: true });
    const out = await invoke("build_folder", { folderPath: "/x" });
    expect(tauriInvoke).toHaveBeenCalledWith("build_folder", { folderPath: "/x" });
    expect(out).toEqual({ ok: true });
  });

  test("propagates the command's rejection unchanged", async () => {
    tauriInvoke.mockRejectedValue("boom");
    await expect(invoke("x")).rejects.toBe("boom");
  });

  test("never touches fetch in Tauri", async () => {
    const fetchSpy = vi.fn();
    g.fetch = fetchSpy;
    tauriInvoke.mockResolvedValue(1);
    await invoke("scan_shortcodes", { text: "hi" });
    expect(fetchSpy).not.toHaveBeenCalled();
  });
});

describe("invoke — browser HTTP carrier", () => {
  function mockFetch(status: number, body: unknown, capture?: (req: { url: string; init: RequestInit }) => void) {
    const fn = vi.fn(async (url: string, init: RequestInit) => {
      capture?.({ url, init });
      const text = typeof body === "string" ? body : JSON.stringify(body);
      return {
        ok: status >= 200 && status < 300,
        status,
        text: async () => text,
        json: async () => (typeof body === "string" ? JSON.parse(text) : body),
      } as Response;
    });
    g.fetch = fn;
    return fn;
  }

  test("a read command → POST /__moss/invoke/<cmd>, no token, JSON body", async () => {
    let req: { url: string; init: RequestInit } | undefined;
    mockFetch(200, { count: 2 }, (r) => (req = r));
    const out = await invoke("scan_shortcodes", { text: "hi" });
    expect(out).toEqual({ count: 2 });
    expect(req?.url).toBe("/__moss/invoke/scan_shortcodes");
    expect(req?.init.method).toBe("POST");
    expect(JSON.parse(req?.init.body as string)).toEqual({ text: "hi" });
    expect((req?.init.headers as Record<string, string>)["X-Moss-Token"]).toBeUndefined();
  });

  test("a mutation → POST /__moss/mutate/<cmd> with the X-Moss-Token header", async () => {
    g.__MOSS_HTTP_TOKEN__ = "secret-token";
    let req: { url: string; init: RequestInit } | undefined;
    mockFetch(200, { path: "/new.md" }, (r) => (req = r));
    const out = await invoke("create_files", { files: [{ dir: "/d", name: "new.md", frontmatter: {} }] });
    expect(out).toEqual({ path: "/new.md" });
    expect(req?.url).toBe("/__moss/mutate/create_files");
    expect((req?.init.headers as Record<string, string>)["X-Moss-Token"]).toBe("secret-token");
  });

  test("an authed read → POST /__moss/read/<cmd> WITH the X-Moss-Token header", async () => {
    // Editor boot reads (`editor_bootstrap`, `list_directory`, …) are token-gated
    // like mutations but on the /read tier, NOT the token-free /invoke tier.
    g.__MOSS_HTTP_TOKEN__ = "secret-token";
    let req: { url: string; init: RequestInit } | undefined;
    mockFetch(200, { schema: {}, project_path: "/d" }, (r) => (req = r));
    const out = await invoke("editor_bootstrap", { sourcePath: "/d/index.md" });
    expect(out).toEqual({ schema: {}, project_path: "/d" });
    expect(req?.url).toBe("/__moss/read/editor_bootstrap");
    expect((req?.init.headers as Record<string, string>)["X-Moss-Token"]).toBe("secret-token");
  });

  test("a 500 throws the command's error string (Tauri reject parity)", async () => {
    mockFetch(500, { error: "vault not found" });
    await expect(invoke("scan_shortcodes", {})).rejects.toBe("vault not found");
  });

  test("a 404 (unmounted command) throws a STRING so bindings route it into Result", async () => {
    // The generated bindings re-throw Error but convert non-Error throws into
    // { status: "error" } — the branch call sites handle. An Error here
    // bypasses every error branch in the app (the silent delete_entry bug).
    mockFetch(404, "");
    await expect(invoke("scan_shortcodes", {})).rejects.toSatisfy(
      (e) => typeof e === "string" && e.includes("scan_shortcodes")
    );
  });

  test("a 400 (bad args) throws an Error carrying the status", async () => {
    mockFetch(400, { error: "missing 'text'" });
    await expect(invoke("scan_shortcodes", {})).rejects.toThrow(/400/);
  });

  test("a token-gated call with no injected token fails before sending anything", async () => {
    let sent = false;
    mockFetch(200, {}, () => (sent = true));
    await expect(invoke("create_files", { files: [] })).rejects.toThrow(/no session token/i);
    expect(sent).toBe(false);
  });

  test("rename undo travels as the engine's own id, both ways", async () => {
    g.__MOSS_HTTP_TOKEN__ = "secret-token";
    const summary = { moved: [], edited_link_count: 1, edited_pages: ["b.md"], skipped_pages: [], undo_id: "u-1" };
    mockFetch(200, summary);
    expect(await invoke("rename_entry_with_refs", { oldPath: "a.md", newPath: "c.md" })).toEqual(summary);

    let req: { url: string; init: RequestInit } | undefined;
    mockFetch(200, { restored_files: [] }, (r) => (req = r));
    await invoke("undo_rename", { undoId: "u-1" });
    expect(req?.url).toBe("/__moss/mutate/undo_rename");
    expect(JSON.parse(req?.init.body as string)).toEqual({ undoId: "u-1" });
  });

  test("a command the engine does not serve throws a string, logs an error and sends nothing", async () => {
    let sent = false;
    mockFetch(200, {}, () => (sent = true));
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    await expect(invoke("reveal_entry", { path: "a.md" })).rejects.toSatisfy(
      (e) => typeof e === "string" && e.includes("reveal_entry"),
    );
    expect(sent).toBe(false);
    expect(error).toHaveBeenCalledWith(expect.stringContaining("reveal_entry"));
  });

  test("a token-gated call the server 401s fails clearly", async () => {
    (globalThis as { __MOSS_HTTP_TOKEN__?: string }).__MOSS_HTTP_TOKEN__ = "stale-token";
    mockFetch(401, "");
    await expect(invoke("create_files", { files: [] })).rejects.toThrow(
      /cannot authenticate/i,
    );
  });
});
