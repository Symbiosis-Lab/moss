import { inflateSync } from 'node:zlib';

/** RGB rows of a PNG screenshot (8-bit, non-interlaced, as Playwright writes it). */
export function pngRows(png: Buffer): { w: number; h: number; px: (x: number, y: number) => number[] } {
  const w = png.readUInt32BE(16), h = png.readUInt32BE(20), bpp = png[25] === 6 ? 4 : 3;
  const parts: Buffer[] = [];
  for (let at = 8; at < png.length; ) {
    const len = png.readUInt32BE(at), type = png.toString('latin1', at + 4, at + 8);
    if (type === 'IDAT') parts.push(png.subarray(at + 8, at + 8 + len));
    at += len + 12;
  }
  const raw = inflateSync(Buffer.concat(parts)), stride = w * bpp, out = Buffer.alloc(stride * h);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)], row = y * stride, src = y * (stride + 1) + 1;
    for (let i = 0; i < stride; i++) {
      const a = i >= bpp ? out[row + i - bpp] : 0, b = y ? out[row - stride + i] : 0, c = i >= bpp && y ? out[row - stride + i - bpp] : 0;
      const p = Math.abs(a + b - c - a) <= Math.abs(a + b - c - b) && Math.abs(a + b - c - a) <= Math.abs(a + b - c - c) ? a : Math.abs(a + b - c - b) <= Math.abs(a + b - c - c) ? b : c;
      out[row + i] = (raw[src + i] + (f === 0 ? 0 : f === 1 ? a : f === 2 ? b : f === 3 ? (a + b) >> 1 : p)) & 255;
    }
  }
  return { w, h, px: (x, y) => [out[y * stride + x * bpp], out[y * stride + x * bpp + 1], out[y * stride + x * bpp + 2]] };
}

/** The longest vertical run of non-background pixels in each column of a screenshot: x -> [top, bottom] rows. */
export function longestRuns(png: Buffer): ({ top: number; bottom: number } | null)[] {
  const { w, h, px } = pngRows(png);
  const counts = new Map<string, number>();
  for (let y = 0; y < h; y += 2) for (let x = 0; x < w; x += 2) counts.set(px(x, y).join(), (counts.get(px(x, y).join()) ?? 0) + 1);
  const bg = [...counts.entries()].sort((a, b) => b[1] - a[1])[0][0].split(',').map(Number);
  const ink = (x: number, y: number) => px(x, y).reduce((d, c, i) => d + Math.abs(c - bg[i]), 0) > 12;
  const runs: ({ top: number; bottom: number } | null)[] = [];
  for (let x = 0; x < w; x++) {
    let best: { top: number; bottom: number } | null = null;
    for (let y = 0; y < h; ) {
      if (!ink(x, y)) { y++; continue; }
      const top = y;
      while (y < h && ink(x, y)) y++;
      if (!best || y - top > best.bottom - best.top) best = { top, bottom: y };
    }
    runs.push(best);
  }
  return runs;
}
