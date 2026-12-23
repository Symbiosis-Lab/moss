import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { requestPageBitmap, paintPagePrint, INPAGE_TIMEOUT_MS } from "../page-capture";

function fakeIframe() {
  const win = { postMessage: vi.fn() } as unknown as Window;
  return { iframe: { contentWindow: win } as unknown as HTMLIFrameElement, win, post: win.postMessage as ReturnType<typeof vi.fn> };
}
const reply = (data: object, source: unknown) => window.dispatchEvent(new MessageEvent("message", { data: { type: "moss-capture-response", ...data }, source: source as Window }));

describe("requestPageBitmap", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it("posts a capture request to the guest and takes its answer", async () => {
    const { iframe, win, post } = fakeIframe();
    const result = requestPageBitmap(iframe);
    const { id } = post.mock.calls[0][0];
    expect(post.mock.calls[0][0].type).toBe("moss-capture-request");
    const bitmap = { width: 1600, height: 900 };
    reply({ id, ok: true, width: 1600, height: 900, bitmap }, win);
    expect(await result).toEqual({ ok: true, bitmap, width: 1600, height: 900 });
  });

  it("ignores an answer from another window and one with another id, then times out", async () => {
    const { iframe, post } = fakeIframe();
    const result = requestPageBitmap(iframe);
    const { id } = post.mock.calls[0][0];
    const bitmap = { width: 1600, height: 900 };
    reply({ id, ok: true, width: 1600, height: 900, bitmap }, {}); // a foreign source
    reply({ id: "stale", ok: true, width: 1600, height: 900, bitmap }, iframe.contentWindow); // an old request's id
    await vi.advanceTimersByTimeAsync(INPAGE_TIMEOUT_MS + 1);
    expect(await result).toEqual({ ok: false, error: `no answer in ${INPAGE_TIMEOUT_MS}ms` });
  });

  it("reports a refusal", async () => {
    const { iframe, win, post } = fakeIframe();
    const result = requestPageBitmap(iframe);
    reply({ id: post.mock.calls[0][0].id, ok: false, error: "boom" }, win);
    expect(await result).toEqual({ ok: false, error: "boom" });
  });
});

describe("paintPagePrint", () => {
  afterEach(() => { vi.restoreAllMocks(); });

  it("draws the page from the inside of the border at the iframe's scale, clipped to the frame", () => {
    const calls: unknown[][] = [];
    const ctx = new Proxy({}, { get: (_t, name) => (name === "drawImage" ? (...a: unknown[]) => calls.push(a) : () => {}), set: () => true });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(ctx as never);
    const bitmap = { width: 1600, height: 3000 } as ImageBitmap;
    const canvas = paintPagePrint(bitmap, 802, 502, 1, "#ccc");
    expect([canvas.width, canvas.height]).toEqual([802, 502]);
    // inner box 800 wide: scale 0.5, so a 1600 px page is 800 wide and 1500 tall, placed at the border's inset
    expect(calls[0][0]).toBe(bitmap);
    expect(calls[0].slice(1)).toEqual([1, 1, 800, 1500]);
  });
});
