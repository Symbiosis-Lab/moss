import { afterEach, describe, expect, it, vi } from "vitest";
import { coverFitRect, describePrint, PrintCache } from "../prints";

describe("coverFitRect", () => {
  it("covers a destination narrower than the source's aspect by cropping the sides, centered", () => {
    // dest 100x100 (square), source 200x100 (wide) -> scale = max(100/200, 100/100) = 1
    // sWidth = 100/1 = 100, centered: sx = (200-100)/2 = 50
    const r = coverFitRect(100, 100, 200, 100);
    expect(r.sWidth).toBeCloseTo(100, 5);
    expect(r.sHeight).toBeCloseTo(100, 5);
    expect(r.sx).toBeCloseTo(50, 5);
  });

  it("covers a destination taller than the source's aspect by cropping only the bottom (top-aligned)", () => {
    // dest 100x200 (tall), source 100x100 (square) -> scale = max(100/100, 200/100) = 2
    // sHeight = 200/2 = 100 (= full source height; nothing cropped vertically here)
    // Use a source taller than needed instead: dest 100x100, source 100x200.
    const r = coverFitRect(100, 100, 100, 200);
    // scale = max(1, 0.5) = 1; sHeight = 100/1 = 100 out of 200 -> crops the bottom half
    expect(r.sy).toBe(0); // top-aligned: never crops from the top
    expect(r.sHeight).toBeCloseTo(100, 5);
    expect(r.sWidth).toBeCloseTo(100, 5);
  });

  it("is a no-crop identity when source and dest share the aspect", () => {
    const r = coverFitRect(200, 100, 400, 200);
    expect(r.sx).toBeCloseTo(0, 5);
    expect(r.sy).toBe(0);
    expect(r.sWidth).toBeCloseTo(400, 5);
    expect(r.sHeight).toBeCloseTo(200, 5);
  });

  it("degrades gracefully for a zero-sized source or dest", () => {
    expect(() => coverFitRect(0, 0, 100, 100)).not.toThrow();
    expect(() => coverFitRect(100, 100, 0, 0)).not.toThrow();
  });
});

describe("PrintCache", () => {
  const src = () => {
    const c = document.createElement("canvas");
    c.width = 50; c.height = 50;
    return c;
  };
  const K = "800x600|light|desktop";
  /** A capture of guest `i` started now and landed now. */
  const capture = (cache: PrintCache, i: number, key = K) => cache.set(i, key, 100, 80, src(), 50, 50, cache.begin(i));

  it("has no print before anything is captured", () => {
    expect(new PrintCache().fresh(0, K)).toBeNull();
  });

  it("a capture is the guest's fresh print under its key", () => {
    const cache = new PrintCache();
    const canvas = capture(cache, 0);
    expect(cache.fresh(0, K)).toBe(canvas);
  });

  it("misses under a different key — a resize, theme flip or device toggle strands the old print", () => {
    const cache = new PrintCache();
    capture(cache, 0);
    expect(cache.fresh(0, "800x600|dark|desktop")).toBeNull();
    expect(cache.fresh(0, "801x600|light|desktop")).toBeNull();
    expect(cache.fresh(0, "800x600|light|mobile")).toBeNull();
  });

  it("keeps guests apart, including their staleness", () => {
    const cache = new PrintCache();
    const a = capture(cache, 0);
    const b = capture(cache, 1);
    cache.invalidate(0);
    expect(cache.fresh(0, K)).toBeNull();
    expect(cache.fresh(1, K)).toBe(b);
    expect(a).not.toBe(b);
  });

  it("a navigation or scroll after a capture makes the print stale", () => {
    const cache = new PrintCache();
    capture(cache, 0);
    cache.invalidate(0);
    expect(cache.fresh(0, K)).toBeNull();
  });

  it("a capture that started before the change lands stale; only one that started after clears it", () => {
    const cache = new PrintCache();
    const startedBefore = cache.begin(0);
    cache.invalidate(0); // the guest scrolled while the snapshot was in flight
    cache.set(0, K, 100, 80, src(), 50, 50, startedBefore);
    expect(cache.fresh(0, K)).toBeNull();

    const after = capture(cache, 0);
    expect(cache.fresh(0, K)).toBe(after);
  });

  it("mints a new canvas on every set, so a replaced print is a different object", () => {
    const cache = new PrintCache();
    const first = capture(cache, 0);
    const second = capture(cache, 0);
    expect(second).not.toBe(first);
    expect(cache.fresh(0, K)).toBe(second);
  });
});

describe("describePrint", () => {
  /** jsdom has no 2D context: stand one in whose pixel read does `readPixel`. */
  const printOf = (src: CanvasImageSource, readPixel: () => unknown) => {
    const ctx = { clearRect: () => {}, drawImage: () => {}, getImageData: readPixel };
    const spy = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(ctx as unknown as CanvasRenderingContext2D);
    const canvas = new PrintCache().set(0, "k", 40, 30, src, 10, 10, 0);
    return { canvas, spy };
  };
  afterEach(() => vi.restoreAllMocks());

  it("names the source kind and size of a print, and says whether its canvas is readable", () => {
    const { canvas } = printOf(document.createElement("img"), () => ({}));
    expect(describePrint(canvas)).toBe("poster image 40x30 (clean)");
  });

  it("flags a tainted canvas by the error reading it throws, which is what makes texImage2D throw", () => {
    const { canvas } = printOf(document.createElement("canvas"), () => { throw new DOMException("The operation is insecure.", "SecurityError"); });
    expect(describePrint(canvas)).toBe("canvas 40x30 (SecurityError)");
  });
});
