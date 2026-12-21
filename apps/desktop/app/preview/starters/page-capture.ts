/**
 * The two halves of an in-page print that touch no app code (so the render gate can bundle them alone): asking a guest's bridge for a
 * bitmap of its page, and placing that bitmap in a print the size of the frame.
 */

/** The longest a request waits for its answer. */
export const INPAGE_TIMEOUT_MS = 1500;

export type PageBitmap = { ok: true; bitmap: ImageBitmap; width: number; height: number } | { ok: false; error: string };

let nextId = 0;

/** Asks the page in `iframe` for a bitmap of itself. Only a response whose source is that iframe's window and whose id is this request's is believed; a timeout or a refusal resolves `{ok:false}`. */
export function requestPageBitmap(iframe: HTMLIFrameElement, timeoutMs = INPAGE_TIMEOUT_MS): Promise<PageBitmap> {
  const target = iframe.contentWindow;
  if (!target) return Promise.resolve({ ok: false, error: "no window" });
  const id = `starter-capture-${++nextId}`;
  return new Promise((resolve) => {
    const finish = (result: PageBitmap) => {
      clearTimeout(timer);
      window.removeEventListener("message", onMessage);
      resolve(result);
    };
    const onMessage = (event: MessageEvent) => {
      const data = event.data;
      if (event.source !== target || data?.type !== "moss-capture-response" || data.id !== id) return;
      if (data.ok === true && data.bitmap && data.width > 0 && data.height > 0) finish({ ok: true, bitmap: data.bitmap, width: data.width, height: data.height });
      else finish({ ok: false, error: typeof data.error === "string" ? data.error : "no bitmap" });
    };
    const timer = setTimeout(() => finish({ ok: false, error: `no answer in ${timeoutMs}ms` }), timeoutMs);
    window.addEventListener("message", onMessage);
    try {
      target.postMessage({ type: "moss-capture-request", id }, "*");
    } catch (e) {
      finish({ ok: false, error: e instanceof Error ? e.message : String(e) });
    }
  });
}

/** The frame as the native snapshot sees it: the border box, the border's colour around an inner box in which the page is drawn from the top left at `innerW / page.width` — the scale style.css gives the live iframe. */
export function paintPagePrint(bitmap: ImageBitmap, frameW: number, frameH: number, border: number, borderColor: string): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(frameW));
  canvas.height = Math.max(1, Math.round(frameH));
  const ctx = canvas.getContext("2d");
  if (!ctx) return canvas;
  const innerW = canvas.width - 2 * border, innerH = canvas.height - 2 * border;
  if (border > 0) {
    ctx.fillStyle = borderColor;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.clearRect(border, border, innerW, innerH);
  }
  const scale = innerW / bitmap.width;
  ctx.save();
  ctx.beginPath();
  ctx.rect(border, border, innerW, innerH);
  ctx.clip();
  ctx.drawImage(bitmap, border, border, bitmap.width * scale, bitmap.height * scale);
  ctx.restore();
  return canvas;
}
